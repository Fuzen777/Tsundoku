import { useEffect, useId, useRef, useState } from "react"
import { Loader2, Pause, Play, RotateCcw, Scissors, Volume2, VolumeX } from "lucide-react"
import { clipPreviewAssetUrl, previewThumbnailUrl } from "../api"
import type { ClipPreviewMedia } from "../bindings/ClipPreviewMedia"
import {
  clampClipDraft,
  defaultClipDraft,
  formatClockInput,
  normalizeClipRange,
  parseClockInput,
  resolveClipPreviewMode,
  resolveStoryboardFrame,
  type ClipDraft,
} from "../clipTrimmer"
import { formatDuration } from "../format"
import { strings } from "../strings"
import { Button } from "./Button"
import { Checkbox, TextInput } from "./Field"
import { IconButton } from "./IconButton"
import { classes } from "./styles"

interface ClipTrimmerProps {
  duration: number
  value: ClipDraft
  onChange: (next: ClipDraft) => void
  clipPreview?: ClipPreviewMedia | null
  thumbnailUrl?: string | null
  loadingPreview?: boolean
  disabled?: boolean
  defaultExpanded?: boolean
  alwaysExpanded?: boolean
  onExpandedChange?: (expanded: boolean) => void
  className?: string
}

/**
 * Shared video clip / time-range trimmer (`TSUN-131`, enhanced in `TSUN-153`) used by `PreviewCard` and
 * `QualityPickerModal`: hybrid visual preview (`clippreview://` `<video>` stream → storyboard sprite frames → static
 * thumbnail), Play/Pause + scrubbing playhead + **Set Start Here** / **Set End Here**, dual-handle RangeSlider,
 * editable `HH:MM:SS` start/end inputs, live length readout, and **Exact Cut (Re-encode)**.
 */
export function ClipTrimmer({
  duration,
  value,
  onChange,
  clipPreview = null,
  thumbnailUrl = null,
  loadingPreview = false,
  disabled = false,
  defaultExpanded = false,
  alwaysExpanded = false,
  onExpandedChange,
  className,
}: ClipTrimmerProps) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const [startText, setStartText] = useState<string | null>(null)
  const [endText, setEndText] = useState<string | null>(null)
  const [playhead, setPlayhead] = useState(0)
  const [playing, setPlaying] = useState(false)
  const [muted, setMuted] = useState(false)
  const [streamFailure, setStreamFailure] = useState<{ token: string; failed: boolean } | null>(null)
  const [storyboardFailure, setStoryboardFailure] = useState<{ token: string; failed: boolean } | null>(null)

  const videoRef = useRef<HTMLVideoElement | null>(null)
  const startId = useId()
  const endId = useId()
  const text = strings.clip

  const isExpanded = alwaysExpanded || expanded
  const max = Math.max(2, Math.round(duration))
  const clamped = clampClipDraft(value, max)
  const activeRange = normalizeClipRange(clamped, max)
  const trimmed = activeRange !== null
  const clipLength = clamped.endSeconds - clamped.startSeconds
  const startPercent = (clamped.startSeconds / max) * 100
  const endPercent = (clamped.endSeconds / max) * 100
  const safePlayhead = Math.min(Math.max(playhead, 0), max)
  const playheadPercent = (safePlayhead / max) * 100

  const stream = clipPreview?.stream ?? null
  const storyboard = clipPreview?.storyboard ?? null
  const storyboardFrame = storyboard ? resolveStoryboardFrame(storyboard, safePlayhead) : null
  const streamFailed = Boolean(stream && streamFailure?.token === stream.token && streamFailure.failed)
  const storyboardFailed = Boolean(
    storyboardFrame && storyboardFailure?.token === storyboardFrame.token && storyboardFailure.failed,
  )
  const previewMode = resolveClipPreviewMode(clipPreview, streamFailed, storyboardFailed, thumbnailUrl)

  const latestBounds = useRef({ start: clamped.startSeconds, end: clamped.endSeconds })
  useEffect(() => {
    latestBounds.current = { start: clamped.startSeconds, end: clamped.endSeconds }
  }, [clamped.startSeconds, clamped.endSeconds])

  // Immediately stop and release remote <video> buffers when collapsing or unmounting.
  useEffect(() => {
    const node = videoRef.current
    if (!isExpanded || previewMode !== "video") {
      if (node) {
        node.pause()
        node.removeAttribute("src")
        node.load()
      }
      return
    }
    return () => {
      node?.pause()
      if (node) {
        node.removeAttribute("src")
        node.load()
      }
    }
  }, [isExpanded, previewMode, stream?.token])

  // Simulated playhead timer for storyboard / static-thumbnail preview modes.
  useEffect(() => {
    if (!playing || !isExpanded || previewMode === "video") return
    const stepSeconds = Math.max(0.5, max / 200)
    const timer = window.setInterval(() => {
      setPlayhead((current) => {
        const next = current + stepSeconds
        if (next >= latestBounds.current.end) {
          setPlaying(false)
          return latestBounds.current.end
        }
        return next
      })
    }, 250)
    return () => window.clearInterval(timer)
  }, [playing, isExpanded, previewMode, max])

  function seekTo(seconds: number) {
    const next = Math.min(Math.max(seconds, 0), max)
    setPlayhead(next)
    if (previewMode === "video" && videoRef.current && Number.isFinite(videoRef.current.duration)) {
      videoRef.current.currentTime = Math.min(next, videoRef.current.duration)
    }
  }

  function toggleExpanded() {
    const next = !expanded
    if (!next) {
      setPlaying(false)
      videoRef.current?.pause()
    }
    setExpanded(next)
    onExpandedChange?.(next)
  }

  function togglePlayback() {
    if (previewMode === "video" && videoRef.current) {
      const node = videoRef.current
      if (playing) {
        node.pause()
        setPlaying(false)
      } else {
        if (safePlayhead >= clamped.endSeconds - 0.1 || safePlayhead < clamped.startSeconds) {
          const target = clamped.startSeconds
          node.currentTime = target
          setPlayhead(target)
        }
        void node
          .play()
          .then(() => setPlaying(true))
          .catch(() => {
            setPlaying(false)
            if (stream) setStreamFailure({ token: stream.token, failed: true })
          })
      }
      return
    }
    if (playing) {
      setPlaying(false)
    } else {
      if (safePlayhead >= clamped.endSeconds || safePlayhead < clamped.startSeconds) {
        setPlayhead(clamped.startSeconds)
      }
      setPlaying(true)
    }
  }

  function setStartHere() {
    const target = Math.min(Math.max(Math.round(safePlayhead), 0), clamped.endSeconds - 1)
    setStartText(null)
    onChange(clampClipDraft({ ...clamped, startSeconds: target }, max))
  }

  function setEndHere() {
    const target = Math.max(Math.min(Math.round(safePlayhead), max), clamped.startSeconds + 1)
    setEndText(null)
    onChange(clampClipDraft({ ...clamped, endSeconds: target }, max))
  }

  function commitStart(raw: string) {
    setStartText(null)
    const parsed = parseClockInput(raw)
    if (parsed === null) return
    const nextStart = Math.min(Math.max(parsed, 0), clamped.endSeconds - 1)
    onChange(clampClipDraft({ ...clamped, startSeconds: nextStart }, max))
    seekTo(nextStart)
  }

  function commitEnd(raw: string) {
    setEndText(null)
    const parsed = parseClockInput(raw)
    if (parsed === null) return
    const nextEnd = Math.min(Math.max(parsed, clamped.startSeconds + 1), max)
    onChange(clampClipDraft({ ...clamped, endSeconds: nextEnd }, max))
    seekTo(nextEnd)
  }

  function reset() {
    setPlaying(false)
    videoRef.current?.pause()
    setStartText(null)
    setEndText(null)
    onChange(defaultClipDraft(max))
    seekTo(0)
  }

  const startRangeZ = clamped.startSeconds > max * 0.9 ? "z-20" : "z-10"
  const endRangeZ = clamped.startSeconds > max * 0.9 ? "z-10" : "z-20"
  const showVisualFrame = previewMode !== "none" || loadingPreview

  const transportBar = previewMode !== "none" && (
    <div
      className={classes(
        "flex flex-wrap items-center justify-between gap-1",
        alwaysExpanded ? "border-t border-line bg-bg px-2 py-1.5" : "gap-2",
      )}
    >
      <div className="flex items-center gap-1">
        <Button
          type="button"
          size="sm"
          variant="secondary"
          disabled={disabled}
          onClick={togglePlayback}
        >
          {playing ? <Pause size={12} aria-hidden /> : <Play size={12} aria-hidden />}
          {playing ? text.pause : text.play}
        </Button>
        {previewMode === "video" && stream?.hasAudio && (
          <IconButton
            label={muted ? text.unmute : text.mute}
            icon={muted ? VolumeX : Volume2}
            disabled={disabled}
            onClick={() => setMuted((was) => !was)}
          />
        )}
        <span className="pl-0.5 font-mono text-xs text-fg tabular-nums">
          {formatDuration(Math.round(safePlayhead))}
        </span>
      </div>
      <div className="flex items-center gap-1">
        <button
          type="button"
          disabled={disabled}
          onClick={setStartHere}
          className="rounded px-1.5 py-1 text-xs font-medium text-fg-secondary transition-colors hover:bg-input hover:text-fg focus-visible:outline-2 focus-visible:outline-accent disabled:opacity-50"
        >
          {text.setStartHere}
        </button>
        <button
          type="button"
          disabled={disabled}
          onClick={setEndHere}
          className="rounded px-1.5 py-1 text-xs font-medium text-fg-secondary transition-colors hover:bg-input hover:text-fg focus-visible:outline-2 focus-visible:outline-accent disabled:opacity-50"
        >
          {text.setEndHere}
        </button>
      </div>
    </div>
  )

  const visualFrame = showVisualFrame && (
    <div
      className={classes(
        "flex flex-col overflow-hidden rounded-md border border-line bg-surface",
        !alwaysExpanded && "sm:w-64 sm:shrink-0",
      )}
    >
      <div className="relative aspect-video w-full overflow-hidden bg-surface">
        {previewMode === "video" && stream && (
          <video
            ref={videoRef}
            src={clipPreviewAssetUrl(stream.token)}
            preload="metadata"
            playsInline
            muted={muted || !stream.hasAudio}
            className="h-full w-full object-contain"
            onLoadedMetadata={(event) => {
              if (safePlayhead > 0 && Number.isFinite(event.currentTarget.duration)) {
                event.currentTarget.currentTime = Math.min(safePlayhead, event.currentTarget.duration)
              }
            }}
            onTimeUpdate={(event) => {
              const current = event.currentTarget.currentTime
              if (current >= latestBounds.current.end) {
                event.currentTarget.pause()
                setPlaying(false)
                setPlayhead(latestBounds.current.end)
              } else {
                setPlayhead(current)
              }
            }}
            onPause={() => setPlaying(false)}
            onEnded={() => setPlaying(false)}
            onError={() => {
              setPlaying(false)
              setStreamFailure({ token: stream.token, failed: true })
            }}
          />
        )}

        {previewMode === "storyboard" && storyboardFrame && (
          <>
            <div
              role="img"
              aria-label={text.storyboardBadge}
              className="h-full w-full bg-no-repeat"
              style={{
                backgroundImage: `url("${clipPreviewAssetUrl(storyboardFrame.token)}")`,
                backgroundSize: `${storyboardFrame.columns * 100}% ${storyboardFrame.rows * 100}%`,
                backgroundPosition: `${storyboardFrame.colPercent}% ${storyboardFrame.rowPercent}%`,
              }}
            />
            <img
              src={clipPreviewAssetUrl(storyboardFrame.token)}
              alt=""
              aria-hidden
              className="hidden"
              onError={() => setStoryboardFailure({ token: storyboardFrame.token, failed: true })}
            />
          </>
        )}

        {previewMode === "thumbnail" && thumbnailUrl && (
          <img
            src={previewThumbnailUrl(thumbnailUrl)}
            alt=""
            className="h-full w-full object-cover"
          />
        )}

        {previewMode === "none" && loadingPreview && (
          <div className="flex h-full w-full items-center justify-center gap-2 text-xs text-fg-secondary">
            <Loader2 size={14} className="motion-safe:animate-spin text-accent" aria-hidden />
            <span>{text.loadingPreview}</span>
          </div>
        )}

        {/* Subtle top-left mode badge */}
        {previewMode !== "none" && (
          <div className="pointer-events-none absolute top-2 left-2 flex items-center gap-1.5">
            {previewMode === "video" && stream && !stream.hasAudio && (
              <span className="rounded bg-tooltip px-1.5 py-0.5 text-[11px] font-medium text-on-tooltip">
                {text.videoOnlyBadge}
              </span>
            )}
            {previewMode === "storyboard" && (
              <span className="rounded bg-tooltip px-1.5 py-0.5 text-[11px] font-medium text-on-tooltip">
                {text.storyboardBadge}
              </span>
            )}
            {previewMode === "thumbnail" && (
              <span className="rounded bg-tooltip px-1.5 py-0.5 text-[11px] font-medium text-on-tooltip">
                {text.staticThumbnailBadge}
              </span>
            )}
          </div>
        )}

        {/* Overlaid timeline bar showing active range + playhead */}
        {previewMode !== "none" && (
          <div className="pointer-events-none absolute inset-x-3 bottom-2.5 h-1 rounded-full bg-line-strong">
            <div
              className="absolute top-0 h-1 rounded-full bg-accent-fill"
              style={{
                left: `${startPercent}%`,
                width: `${Math.max(0.5, endPercent - startPercent)}%`,
              }}
            />
            <div
              className="absolute -top-1.5 h-4 w-0.5 -translate-x-1/2 rounded-full bg-fg shadow"
              style={{ left: `${playheadPercent}%` }}
            />
          </div>
        )}
      </div>

      {alwaysExpanded && transportBar}
    </div>
  )

  const controls = (
    <div className="flex min-w-0 flex-1 flex-col gap-2.5">
      {!alwaysExpanded && transportBar}
      {/* Playhead Scrubber */}
      {previewMode !== "none" && (
        <input
          type="range"
          aria-label={text.playheadAria}
          min={0}
          max={max}
          step={0.5}
          disabled={disabled}
          value={safePlayhead}
          onChange={(event) => {
            if (playing) {
              setPlaying(false)
              videoRef.current?.pause()
            }
            seekTo(Number(event.target.value))
          }}
          className="h-1.5 w-full cursor-pointer accent-accent"
        />
      )}

      {/* Dual-Handle Range Slider */}
      <div className="relative flex h-6 items-center">
        <div className="h-1.5 w-full rounded-full bg-line" aria-hidden />
        <div
          className="pointer-events-none absolute h-1.5 rounded-full bg-accent-fill"
          style={{
            left: `${startPercent}%`,
            width: `${Math.max(0, endPercent - startPercent)}%`,
          }}
          aria-hidden
        />
        <input
          type="range"
          aria-label={text.startAria}
          min={0}
          max={max}
          step={1}
          disabled={disabled}
          value={clamped.startSeconds}
          onChange={(event) => {
            const raw = Number(event.target.value)
            const nextStart = Math.min(raw, clamped.endSeconds - 1)
            setStartText(null)
            onChange(clampClipDraft({ ...clamped, startSeconds: nextStart }, max))
            seekTo(nextStart)
          }}
          className={classes("clip-range-input absolute inset-0 w-full", startRangeZ)}
        />
        <input
          type="range"
          aria-label={text.endAria}
          min={0}
          max={max}
          step={1}
          disabled={disabled}
          value={clamped.endSeconds}
          onChange={(event) => {
            const raw = Number(event.target.value)
            const nextEnd = Math.max(raw, clamped.startSeconds + 1)
            setEndText(null)
            onChange(clampClipDraft({ ...clamped, endSeconds: nextEnd }, max))
            seekTo(nextEnd)
          }}
          className={classes("clip-range-input absolute inset-0 w-full", endRangeZ)}
        />
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2.5">
          <div className="flex items-center gap-1.5">
            <label htmlFor={startId} className="text-xs font-medium text-fg-secondary">
              {text.start}
            </label>
            <TextInput
              id={startId}
              value={startText ?? formatClockInput(clamped.startSeconds)}
              disabled={disabled}
              onChange={(event) => setStartText(event.target.value)}
              onBlur={() => {
                if (startText !== null) commitStart(startText)
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault()
                  commitStart(event.currentTarget.value)
                } else if (event.key === "Escape" && startText !== null) {
                  event.stopPropagation()
                  setStartText(null)
                }
              }}
              className="w-24 font-mono text-xs tabular-nums"
            />
          </div>
          <div className="flex items-center gap-1.5">
            <label htmlFor={endId} className="text-xs font-medium text-fg-secondary">
              {text.end}
            </label>
            <TextInput
              id={endId}
              value={endText ?? formatClockInput(clamped.endSeconds)}
              disabled={disabled}
              onChange={(event) => setEndText(event.target.value)}
              onBlur={() => {
                if (endText !== null) commitEnd(endText)
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault()
                  commitEnd(event.currentTarget.value)
                } else if (event.key === "Escape" && endText !== null) {
                  event.stopPropagation()
                  setEndText(null)
                }
              }}
              className="w-24 font-mono text-xs tabular-nums"
            />
          </div>
        </div>
        <p className="text-xs text-fg-secondary tabular-nums">
          {trimmed ? text.clipLength(formatDuration(clipLength)) : text.fullVideo(formatDuration(max))}
        </p>
      </div>

      <div className="flex flex-col gap-0.5">
        <Checkbox
          label={text.exactCut}
          checked={trimmed && clamped.exactCut}
          disabled={disabled || !trimmed}
          onChange={(exactCut) => onChange({ ...clamped, exactCut })}
        />
        <p className="pl-6 text-xs text-fg-muted">{text.exactCutHint}</p>
      </div>
    </div>
  )

  const body = (
    <div
      className={classes(
        "flex gap-3",
        alwaysExpanded
          ? "flex-col"
          : "flex-col rounded-md border border-line bg-bg-subtle p-3 sm:flex-row sm:items-start",
      )}
    >
      {visualFrame}
      {controls}
    </div>
  )

  if (alwaysExpanded) {
    return (
      <div className={classes("flex flex-col gap-2.5 rounded-md border border-line bg-card p-3.5", className)}>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5">
            <Scissors size={14} className="shrink-0 text-accent" aria-hidden />
            <h3 className="text-xs font-semibold text-fg">{text.toggle}</h3>
            {activeRange && (
              <span className="rounded-full border border-accent/40 bg-accent/10 px-2 py-0.5 text-[11px] font-medium text-fg tabular-nums">
                {text.summary(formatDuration(activeRange.startSeconds), formatDuration(activeRange.endSeconds))}
                {clamped.exactCut ? ` · ${text.exactSuffix}` : ""}
              </span>
            )}
          </div>
          <Button
            type="button"
            size="sm"
            variant="ghost"
            disabled={disabled || (!trimmed && !clamped.exactCut)}
            onClick={reset}
          >
            <RotateCcw size={12} aria-hidden />
            {text.reset}
          </Button>
        </div>
        {body}
      </div>
    )
  }

  return (
    <div className={classes("flex flex-col gap-2", className)}>
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          aria-expanded={expanded}
          disabled={disabled}
          onClick={toggleExpanded}
          className={classes(
            "inline-flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-xs font-medium transition-colors",
            "focus-visible:outline-2 focus-visible:outline-accent disabled:opacity-50",
            trimmed
              ? "border-accent bg-accent/15 text-fg hover:bg-accent/20"
              : "border-line bg-input text-fg-secondary hover:bg-input-hover hover:text-fg",
          )}
        >
          <Scissors size={13} aria-hidden />
          {text.toggle}
        </button>
        {activeRange && (
          <span className="rounded-full border border-accent/40 bg-accent/10 px-2 py-0.5 text-xs font-medium text-fg tabular-nums">
            {text.summary(formatDuration(activeRange.startSeconds), formatDuration(activeRange.endSeconds))}
            {clamped.exactCut ? ` · ${text.exactSuffix}` : ""}
          </span>
        )}
        {(trimmed || clamped.exactCut) && (
          <Button type="button" size="sm" variant="ghost" disabled={disabled} onClick={reset}>
            <RotateCcw size={12} aria-hidden />
            {text.reset}
          </Button>
        )}
      </div>

      {expanded && body}
    </div>
  )
}
