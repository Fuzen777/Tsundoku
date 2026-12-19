import { useId, useState } from "react"
import { RotateCcw, Scissors } from "lucide-react"
import {
  clampClipDraft,
  defaultClipDraft,
  formatClockInput,
  normalizeClipRange,
  parseClockInput,
  type ClipDraft,
} from "../clipTrimmer"
import { formatDuration } from "../format"
import { strings } from "../strings"
import { Button } from "./Button"
import { Checkbox, TextInput } from "./Field"
import { classes } from "./styles"

interface ClipTrimmerProps {
  duration: number
  value: ClipDraft
  onChange: (next: ClipDraft) => void
  disabled?: boolean
  defaultExpanded?: boolean
  className?: string
}

/**
 * Shared collapsed-by-default video clip / time-range trimmer (`TSUN-131`) used by `PreviewCard` and
 * `QualityPickerModal`: dual-handle RangeSlider, editable `HH:MM:SS` start/end inputs, live length readout, and
 * opt-in **Exact Cut (Re-encode)** checkbox.
 */
export function ClipTrimmer({
  duration,
  value,
  onChange,
  disabled = false,
  defaultExpanded = false,
  className,
}: ClipTrimmerProps) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const [startText, setStartText] = useState<string | null>(null)
  const [endText, setEndText] = useState<string | null>(null)
  const startId = useId()
  const endId = useId()
  const text = strings.clip

  const max = Math.max(2, Math.round(duration))
  const clamped = clampClipDraft(value, max)
  const activeRange = normalizeClipRange(clamped, max)
  const trimmed = activeRange !== null
  const clipLength = clamped.endSeconds - clamped.startSeconds
  const startPercent = (clamped.startSeconds / max) * 100
  const endPercent = (clamped.endSeconds / max) * 100

  function commitStart(raw: string) {
    setStartText(null)
    const parsed = parseClockInput(raw)
    if (parsed === null) return
    const nextStart = Math.min(Math.max(parsed, 0), clamped.endSeconds - 1)
    onChange(clampClipDraft({ ...clamped, startSeconds: nextStart }, max))
  }

  function commitEnd(raw: string) {
    setEndText(null)
    const parsed = parseClockInput(raw)
    if (parsed === null) return
    const nextEnd = Math.min(Math.max(parsed, clamped.startSeconds + 1), max)
    onChange(clampClipDraft({ ...clamped, endSeconds: nextEnd }, max))
  }

  function reset() {
    setStartText(null)
    setEndText(null)
    onChange(defaultClipDraft(max))
  }

  const startRangeZ = clamped.startSeconds > max * 0.9 ? "z-20" : "z-10"
  const endRangeZ = clamped.startSeconds > max * 0.9 ? "z-10" : "z-20"

  return (
    <div className={classes("flex flex-col gap-2", className)}>
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          aria-expanded={expanded}
          disabled={disabled}
          onClick={() => setExpanded((open) => !open)}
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

      {expanded && (
        <div className="flex flex-col gap-3 rounded-md border border-line bg-bg-subtle p-3">
          <div className="relative flex h-6 items-center">
            <div className="h-1.5 w-full rounded-full bg-line" aria-hidden />
            <div
              className="pointer-events-none absolute h-1.5 rounded-full bg-accent"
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
              }}
              className={classes("clip-range-input absolute inset-0 w-full", endRangeZ)}
            />
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-3">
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
      )}
    </div>
  )
}
