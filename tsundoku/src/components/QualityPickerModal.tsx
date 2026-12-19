import { useEffect, useId, useRef, useState } from "react"
import { createPortal } from "react-dom"
import { useQueryClient } from "@tanstack/react-query"
import { BookmarkPlus, Check, FolderTree, Loader2, RefreshCw, X } from "lucide-react"
import { cancelVideoFormats, createCustomPreset, fetchVideoFormats, queryKeys } from "../api"
import type { AudioFormat } from "../bindings/AudioFormat"
import type { CookieSource } from "../bindings/CookieSource"
import type { Preset } from "../bindings/Preset"
import type { PresetsOverview } from "../bindings/PresetsOverview"
import type { QualitySelection } from "../bindings/QualitySelection"
import type { VideoContainer } from "../bindings/VideoContainer"
import type { VideoFormats } from "../bindings/VideoFormats"
import type { VideoInfo } from "../bindings/VideoInfo"
import { describeDownloadError, describePresetError, describePreviewError, type ErrorDescription } from "../errors"
import { formatBytes, formatDuration, joinDetails } from "../format"
import { clampClipDraft, defaultClipDraft, normalizeClipRange, totalDurationSeconds, type ClipDraft } from "../clipTrimmer"
import { useAppActions } from "../navigation"
import { usePresets } from "../queries"
import {
  buildPresetFromQuality,
  buildQualitySelection,
  buildRuleDraftFromQuality,
  defaultModalState,
  findMatchingPreset,
  subtitleLanguageList,
  suggestedPresetName,
  toggleSubtitleLanguage,
  type QualityDraft,
} from "../qualityPicker"
import { strings } from "../strings"
import { useOfferToast } from "../undo"
import { AUDIO_FORMATS, VIDEO_CONTAINERS } from "../views/presets/presetLabels"
import { Button } from "./Button"
import { Checkbox, Field, SelectInput, TextInput } from "./Field"
import { ClipTrimmer } from "./ClipTrimmer"
import { IconButton } from "./IconButton"
import { ExpandToggle } from "./LinkButton"
import { SegmentedControl } from "./SegmentedControl"
import { StatusMessage } from "./StatusMessage"
import { classes } from "./styles"
import { Thumbnail } from "./Thumbnail"

const text = strings.qualityPicker

interface QualityPickerModalProps {
  video: VideoInfo
  basePreset: Preset | null
  password?: string | null
  cookieSource?: CookieSource | null
  ruleId?: string | null
  isOverwrite?: boolean
  initialClip?: ClipDraft | null
  batchProgress?: { current: number; total: number } | null
  onSkip?: () => void
  onConfirm: (selection: QualitySelection) => Promise<void>
  onConfirmFallback?: () => Promise<void>
  onClose: () => void
}

type LoadState =
  | { kind: "loading" }
  | { kind: "error"; error: ErrorDescription }
  | { kind: "ready"; formats: VideoFormats }

/**
 * Interactive quality picker modal opened by `Choose Quality…` or when starting a video whose preset is
 * `Ask Every Time` (`TSUN-113`). Defaults to clean human-readable Video + Audio options and an Audio Only tab,
 * with raw yt-dlp stream IDs behind an expandable Advanced section and 1-click Save as Preset / Create Rule footer shortcuts.
 */
export function QualityPickerModal({
  video,
  basePreset,
  password = null,
  cookieSource = null,
  ruleId = null,
  isOverwrite = false,
  initialClip = null,
  batchProgress = null,
  onSkip,
  onConfirm,
  onConfirmFallback,
  onClose,
}: QualityPickerModalProps) {
  const queryClient = useQueryClient()
  const { data: presetsOverview } = usePresets()
  const { createRule, showPreset } = useAppActions()
  const offerToast = useOfferToast()

  const titleId = useId()
  const nameInputId = useId()
  const subtitleInputId = useId()
  const videoStreamId = useId()
  const audioStreamId = useId()

  const [refreshTick, setRefreshTick] = useState(0)
  const [refreshing, setRefreshing] = useState(false)
  const [loadState, setLoadState] = useState<LoadState>({ kind: "loading" })
  const [draft, setDraft] = useState<QualityDraft | null>(null)
  const [advancedOpen, setAdvancedOpen] = useState(false)
  const [savingPresetOpen, setSavingPresetOpen] = useState(false)
  const [presetNameDraft, setPresetNameDraft] = useState("")
  const [savedPresetId, setSavedPresetId] = useState<string | null>(null)
  const [creatingShortcut, setCreatingShortcut] = useState<"preset" | "rule" | null>(null)
  const [submitting, setSubmitting] = useState(false)
  const [actionError, setActionError] = useState<ErrorDescription | null>(null)
  const trimDuration = totalDurationSeconds(video)
  const [clipDraft, setClipDraft] = useState<ClipDraft>(() => {
    if (trimDuration === null) return defaultClipDraft(2)
    return initialClip ? clampClipDraft(initialClip, trimDuration) : defaultClipDraft(trimDuration)
  })

  const latestBasePreset = useRef(basePreset)
  const nameInputRef = useRef<HTMLInputElement>(null)

  useEffect(() => {
    latestBasePreset.current = basePreset
  }, [basePreset])

  useEffect(() => {
    let active = true
    const isRefresh = refreshTick > 0
    void fetchVideoFormats({
      video,
      password,
      cookieSource,
      ruleId,
      refresh: isRefresh,
    })
      .then((formats) => {
        if (!active) return
        setLoadState({ kind: "ready", formats })
        setDraft(defaultModalState(formats, latestBasePreset.current))
        if (formats.videoOptions.length === 0 && formats.audioOptions.length === 0 && formats.videoStreams.length > 0) {
          setAdvancedOpen(true)
        }
        setRefreshing(false)
      })
      .catch((caught: unknown) => {
        if (!active) return
        setLoadState({ kind: "error", error: describePreviewError(caught) })
        setRefreshing(false)
      })

    return () => {
      active = false
      void cancelVideoFormats()
    }
  }, [video, password, cookieSource, ruleId, refreshTick])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || submitting || creatingShortcut !== null) return
      event.preventDefault()
      if (savingPresetOpen) setSavingPresetOpen(false)
      else onClose()
    }
    document.addEventListener("keydown", onKeyDown)
    return () => document.removeEventListener("keydown", onKeyDown)
  }, [onClose, savingPresetOpen, submitting, creatingShortcut])

  useEffect(() => {
    if (!savingPresetOpen) return
    nameInputRef.current?.focus()
    nameInputRef.current?.select()
  }, [savingPresetOpen])

  const formats = loadState.kind === "ready" ? loadState.formats : null
  const selection = formats && draft ? buildQualitySelection(formats, draft) : null
  const hasAnyOptions =
    formats !== null &&
    (formats.videoOptions.length > 0 ||
      formats.audioOptions.length > 0 ||
      formats.videoStreams.length > 0 ||
      formats.audioStreams.length > 0)

  const recordCreatedPreset = (created: Preset) => {
    queryClient.setQueryData<PresetsOverview>(queryKeys.presets, (current) =>
      current ? { ...current, presets: [...current.presets, created] } : current,
    )
    void queryClient.invalidateQueries({ queryKey: queryKeys.presets })
    void queryClient.invalidateQueries({ queryKey: queryKeys.rulePreset })
  }

  function triggerRefresh() {
    setActionError(null)
    setRefreshing(true)
    setLoadState({ kind: "loading" })
    setRefreshTick((n) => n + 1)
  }

  function updateDraft(changes: Partial<QualityDraft>) {
    setSavedPresetId(null)
    setActionError(null)
    setDraft((current) => (current ? { ...current, ...changes } : current))
  }

  async function saveAsPreset() {
    if (!selection || creatingShortcut !== null || submitting) return
    setActionError(null)
    setCreatingShortcut("preset")
    try {
      const presetDraft = buildPresetFromQuality(presetNameDraft, selection, basePreset)
      const created = await createCustomPreset(presetDraft)
      recordCreatedPreset(created)
      setSavedPresetId(created.id)
      setSavingPresetOpen(false)
      offerToast({
        message: text.presetSaved(created.name),
        action: {
          label: text.openPresets,
          run: () => showPreset(created.id),
        },
      })
    } catch (caught) {
      setActionError(describePresetError(caught))
    } finally {
      setCreatingShortcut(null)
    }
  }

  async function handleCreateRule() {
    if (!selection || creatingShortcut !== null || submitting) return
    setActionError(null)
    setCreatingShortcut("rule")
    try {
      const existing = presetsOverview?.presets ?? []
      let targetPresetId =
        savedPresetId && existing.some((preset) => preset.id === savedPresetId) ? savedPresetId : null
      if (!targetPresetId) {
        targetPresetId = findMatchingPreset(existing, selection)?.id ?? null
      }
      if (!targetPresetId) {
        const autoName = suggestedPresetName(selection)
        const created = await createCustomPreset(buildPresetFromQuality(autoName, selection, basePreset))
        recordCreatedPreset(created)
        targetPresetId = created.id
        offerToast({
          message: text.ruleCreatedPreset(created.name),
          action: {
            label: text.openPresets,
            run: () => showPreset(created.id),
          },
        })
      }
      const ruleDraft = buildRuleDraftFromQuality(video, targetPresetId)
      onClose()
      createRule(ruleDraft)
    } catch (caught) {
      setActionError(describePresetError(caught))
      setCreatingShortcut(null)
    }
  }

  async function confirmDownload() {
    if (!selection || submitting) return
    setActionError(null)
    setSubmitting(true)
    try {
      const activeClip = trimDuration !== null ? normalizeClipRange(clipDraft, trimDuration) : null
      const selectionWithClip: QualitySelection = {
        ...selection,
        clipRange: activeClip ?? undefined,
        exactCut: activeClip !== null && clipDraft.exactCut,
      }
      await onConfirm(selectionWithClip)
    } catch (caught) {
      setActionError(describeDownloadError(caught))
      setSubmitting(false)
    }
  }

  async function confirmFallbackDownload() {
    if (!onConfirmFallback || submitting) return
    setActionError(null)
    setSubmitting(true)
    try {
      await onConfirmFallback()
    } catch (caught) {
      setActionError(describeDownloadError(caught))
      setSubmitting(false)
    }
  }

  const subtitleChips = formats?.subtitles ?? []
  const selectedLangs = subtitleLanguageList(draft?.subtitleLanguages ?? "")
  const metaLine = joinDetails([
    video.siteName,
    video.uploader,
    video.durationSeconds !== null ? formatDuration(video.durationSeconds) : null,
  ])

  return createPortal(
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-scrim p-4 backdrop-blur-xs"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !submitting && creatingShortcut === null) onClose()
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        className="flex max-h-[88vh] w-full max-w-2xl flex-col gap-4 overflow-hidden rounded-md border border-line-strong bg-bg p-5 shadow-lg"
      >
        <div className="flex items-start justify-between gap-3">
          <div className="flex min-w-0 items-center gap-2">
            <h2 id={titleId} className="text-base font-semibold text-fg">
              {text.title}
            </h2>
            {batchProgress && batchProgress.total > 1 && (
              <span className="rounded-full border border-line bg-bg-subtle px-2 py-0.5 text-xs text-fg-secondary tabular-nums">
                {text.batchProgress(batchProgress.current, batchProgress.total)}
              </span>
            )}
          </div>
          <div className="flex shrink-0 items-center gap-1">
            <IconButton
              label={text.refresh}
              icon={RefreshCw}
              iconClassName={refreshing ? "animate-spin" : undefined}
              disabled={loadState.kind === "loading" || submitting}
              onClick={triggerRefresh}
            />
            <IconButton label={strings.preview.close} icon={X} disabled={submitting} onClick={onClose} />
          </div>
        </div>

        <div className="flex items-center gap-3 rounded-md border border-line bg-bg-subtle p-2.5">
          <Thumbnail url={video.thumbnailUrl} className="w-24" />
          <div className="min-w-0 flex-1">
            <p className="line-clamp-2 font-medium text-fg">{video.title}</p>
            {metaLine && <p className="truncate text-xs text-fg-secondary">{metaLine}</p>}
          </div>
        </div>

        <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto pr-1">
          {loadState.kind === "loading" ? (
            <div className="flex items-center justify-center gap-2.5 py-12 text-fg-secondary" role="status">
              <Loader2 size={16} className="animate-spin text-accent" aria-hidden />
              <span>{text.loading}</span>
            </div>
          ) : loadState.kind === "error" ? (
            <div className="flex flex-col gap-3 py-4">
              <StatusMessage tone="danger" {...loadState.error} />
              <div className="flex flex-wrap gap-2">
                <Button size="sm" variant="secondary" onClick={triggerRefresh}>
                  {strings.pending.tryAgain}
                </Button>
                {onConfirmFallback && (
                  <Button size="sm" variant="primary" loading={submitting} onClick={() => void confirmFallbackDownload()}>
                    {text.downloadDefault}
                  </Button>
                )}
              </div>
            </div>
          ) : !hasAnyOptions || !draft ? (
            <div className="flex flex-col items-start gap-2 rounded-md border border-line bg-bg-subtle p-4">
              <p className="font-medium text-fg">{text.noFormatsTitle}</p>
              <p className="text-sm text-fg-secondary">{text.noFormatsBody}</p>
            </div>
          ) : (
            <>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <SegmentedControl<"video" | "audio">
                  label={text.title}
                  options={[
                    { value: "video", label: text.tabs.video },
                    { value: "audio", label: text.tabs.audio },
                  ]}
                  value={draft.tab}
                  disabled={draft.useRawStreams || submitting}
                  onChange={(tab) => updateDraft({ tab })}
                />
              </div>

              {!draft.useRawStreams && draft.tab === "video" && (
                <div className="flex flex-col gap-1.5" role="radiogroup" aria-label={text.tabs.video}>
                  {formats.videoOptions.length === 0 ? (
                    <p className="text-xs text-fg-muted">{text.noFormatsTitle}</p>
                  ) : (
                    formats.videoOptions.map((option) => {
                      const active = draft.videoOptionId === option.id
                      const title = option.height
                        ? text.resolutionFps(option.height, option.fps)
                        : text.unknownQuality
                      const codecs = [option.videoCodec, option.audioCodec].filter(Boolean).join(" + ")
                      const meta = joinDetails([
                        codecs || null,
                        option.container.toUpperCase(),
                        option.estimatedBytes !== null ? text.sizeEstimate(formatBytes(option.estimatedBytes)) : null,
                      ])
                      return (
                        <button
                          key={option.id}
                          type="button"
                          role="radio"
                          aria-checked={active}
                          disabled={submitting}
                          onClick={() => updateDraft({ videoOptionId: option.id })}
                          className={classes(
                            "flex items-center justify-between gap-3 rounded-md border px-3 py-2.5 text-left transition-colors focus-visible:outline-2 focus-visible:outline-accent",
                            active
                              ? "border-accent bg-accent/10"
                              : "border-line bg-bg-subtle hover:bg-input",
                          )}
                        >
                          <span className="flex min-w-0 items-center gap-2.5">
                            <span
                              className={classes(
                                "flex size-4 shrink-0 items-center justify-center rounded-full border",
                                active ? "border-accent bg-accent text-white" : "border-line-strong bg-surface",
                              )}
                              aria-hidden
                            >
                              {active && <Check size={10} strokeWidth={3} />}
                            </span>
                            <span className="font-medium text-fg tabular-nums">{title}</span>
                            {option.recommended && (
                              <span className="rounded-full border border-line bg-surface px-1.5 py-0.5 text-[11px] font-medium text-fg-secondary">
                                {text.bestBadge}
                              </span>
                            )}
                          </span>
                          <span className="truncate text-xs text-fg-secondary tabular-nums">{meta}</span>
                        </button>
                      )
                    })
                  )}
                </div>
              )}

              {!draft.useRawStreams && draft.tab === "audio" && (
                <div className="flex flex-col gap-3">
                  <div className="flex flex-col gap-1.5" role="radiogroup" aria-label={text.tabs.audio}>
                    {formats.audioOptions.length === 0 ? (
                      <p className="text-xs text-fg-muted">{text.noFormatsTitle}</p>
                    ) : (
                      formats.audioOptions.map((option) => {
                        const active = draft.audioOptionId === option.id
                        const label = text.audioLabel(option.codec, option.abrKbps, option.ext)
                        const meta = joinDetails([
                          option.language,
                          option.estimatedBytes !== null
                            ? text.sizeEstimate(formatBytes(option.estimatedBytes))
                            : null,
                        ])
                        return (
                          <button
                            key={option.id}
                            type="button"
                            role="radio"
                            aria-checked={active}
                            disabled={submitting}
                            onClick={() => updateDraft({ audioOptionId: option.id })}
                            className={classes(
                              "flex items-center justify-between gap-3 rounded-md border px-3 py-2.5 text-left transition-colors focus-visible:outline-2 focus-visible:outline-accent",
                              active
                                ? "border-accent bg-accent/10"
                                : "border-line bg-bg-subtle hover:bg-input",
                            )}
                          >
                            <span className="flex min-w-0 items-center gap-2.5">
                              <span
                                className={classes(
                                  "flex size-4 shrink-0 items-center justify-center rounded-full border",
                                  active ? "border-accent bg-accent text-white" : "border-line-strong bg-surface",
                                )}
                                aria-hidden
                              >
                                {active && <Check size={10} strokeWidth={3} />}
                              </span>
                              <span className="font-medium text-fg tabular-nums">{label}</span>
                              {option.recommended && (
                                <span className="rounded-full border border-line bg-surface px-1.5 py-0.5 text-[11px] font-medium text-fg-secondary">
                                  {text.bestBadge}
                                </span>
                              )}
                            </span>
                            {meta && <span className="truncate text-xs text-fg-secondary tabular-nums">{meta}</span>}
                          </button>
                        )
                      })
                    )}
                  </div>
                  <Field label={text.audioConvert}>
                    <SegmentedControl<AudioFormat>
                      label={text.audioConvert}
                      options={AUDIO_FORMATS.map((value) => ({
                        value,
                        label: strings.presets.fields.audioFormats[value],
                      }))}
                      value={draft.audioConvert}
                      disabled={submitting}
                      onChange={(audioConvert) => updateDraft({ audioConvert })}
                    />
                  </Field>
                </div>
              )}

              {(draft.tab === "video" || draft.useRawStreams) && (
                <div className="flex flex-col gap-2 rounded-md border border-line bg-bg-subtle p-3">
                  <Checkbox
                    label={text.subtitles}
                    checked={draft.embedSubtitles}
                    disabled={submitting || (draft.useRawStreams && draft.rawVideoId.trim() === "")}
                    onChange={(embedSubtitles) => updateDraft({ embedSubtitles })}
                  />
                  {draft.embedSubtitles && !(draft.useRawStreams && draft.rawVideoId.trim() === "") && (
                    <div className="flex flex-col gap-2 pl-6">
                      {subtitleChips.length > 0 ? (
                        <div className="flex flex-wrap gap-1.5">
                          {subtitleChips.map((track) => {
                            const selected = selectedLangs.includes(track.code)
                            return (
                              <button
                                key={track.code}
                                type="button"
                                aria-pressed={selected}
                                disabled={submitting}
                                data-tooltip={track.name ?? track.code}
                                onClick={() =>
                                  updateDraft({
                                    subtitleLanguages: toggleSubtitleLanguage(draft.subtitleLanguages, track.code),
                                  })
                                }
                                className={classes(
                                  "rounded-full border px-2 py-0.5 text-xs transition-colors focus-visible:outline-2 focus-visible:outline-accent",
                                  selected
                                    ? "border-accent bg-accent/15 font-medium text-fg"
                                    : "border-line bg-surface text-fg-secondary hover:bg-input",
                                )}
                              >
                                {track.automatic ? text.autoCaption(track.code) : track.code}
                              </button>
                            )
                          })}
                        </div>
                      ) : (
                        <p className="text-xs text-fg-muted">{text.noSubtitlesListed}</p>
                      )}
                      <Field label={text.subtitleLanguages} hint={text.subtitleLanguagesHint} htmlFor={subtitleInputId}>
                        <TextInput
                          id={subtitleInputId}
                          className="font-mono"
                          value={draft.subtitleLanguages}
                          disabled={submitting}
                          onChange={(event) => updateDraft({ subtitleLanguages: event.target.value })}
                        />
                      </Field>
                    </div>
                  )}
                </div>
              )}

              {trimDuration !== null && (
                <ClipTrimmer
                  duration={trimDuration}
                  value={clipDraft}
                  disabled={submitting}
                  defaultExpanded={initialClip !== null && normalizeClipRange(initialClip, trimDuration) !== null}
                  onChange={setClipDraft}
                />
              )}

              <div className="flex flex-col gap-2 border-t border-line pt-2">
                <div className="flex items-center justify-between gap-2">
                  <ExpandToggle
                    expanded={advancedOpen}
                    label={text.advancedToggle}
                    onToggle={() => setAdvancedOpen((was) => !was)}
                  />
                  <span className="text-xs text-fg-muted">{text.advancedHint}</span>
                </div>
                {advancedOpen && (
                  <div className="flex flex-col gap-3 rounded-md border border-line bg-bg-subtle p-3">
                    <Checkbox
                      label={text.useRawStreams}
                      checked={draft.useRawStreams}
                      disabled={submitting}
                      onChange={(useRawStreams) => updateDraft({ useRawStreams })}
                    />
                    <div className="flex flex-col gap-2.5">
                      <Field label={text.videoStream} htmlFor={videoStreamId}>
                        <SelectInput
                          id={videoStreamId}
                          className="w-full truncate"
                          value={draft.rawVideoId}
                          disabled={submitting || !draft.useRawStreams}
                          onChange={(event) => updateDraft({ rawVideoId: event.target.value })}
                        >
                          <option value="">{text.noVideoStream}</option>
                          {formats.videoStreams.map((stream) => (
                            <option key={stream.formatId} value={stream.formatId}>
                              {text.streamVideoOption(
                                stream.formatId,
                                stream.height,
                                stream.fps,
                                stream.vcodec,
                                stream.ext,
                                stream.hasAudio,
                              )}
                            </option>
                          ))}
                        </SelectInput>
                      </Field>
                      <Field label={text.audioStream} htmlFor={audioStreamId}>
                        <SelectInput
                          id={audioStreamId}
                          className="w-full truncate"
                          value={draft.rawAudioId}
                          disabled={submitting || !draft.useRawStreams}
                          onChange={(event) => updateDraft({ rawAudioId: event.target.value })}
                        >
                          <option value="">{text.noAudioStream}</option>
                          {formats.audioStreams.map((stream) => (
                            <option key={stream.formatId} value={stream.formatId}>
                              {text.streamAudioOption(
                                stream.formatId,
                                stream.acodec,
                                stream.abrKbps ?? stream.tbrKbps,
                                stream.ext,
                                stream.language,
                                stream.formatNote,
                              )}
                            </option>
                          ))}
                        </SelectInput>
                      </Field>
                    </div>
                    {draft.useRawStreams && draft.rawVideoId.trim() !== "" && (
                      <Field label={text.container}>
                        <SegmentedControl<VideoContainer>
                          label={text.container}
                          options={VIDEO_CONTAINERS.map((value) => ({
                            value,
                            label: strings.presets.fields.containers[value],
                          }))}
                          value={draft.advancedContainer}
                          disabled={submitting}
                          onChange={(advancedContainer) => updateDraft({ advancedContainer })}
                        />
                      </Field>
                    )}
                    {selection && (
                      <Field label={text.formatExpression}>
                        <pre className="rounded border border-line bg-input px-2.5 py-1.5 font-mono text-xs text-fg-secondary select-all">
                          {`-f ${selection.formatSelector}`}
                        </pre>
                      </Field>
                    )}
                  </div>
                )}
              </div>
            </>
          )}
        </div>

        {savingPresetOpen && selection && (
          <div className="flex flex-col gap-2 rounded-md border border-line bg-bg-subtle p-3">
            <Field label={text.savePresetName} htmlFor={nameInputId}>
              <div className="flex flex-wrap items-center gap-2">
                <TextInput
                  id={nameInputId}
                  ref={nameInputRef}
                  className="min-w-44 flex-1"
                  value={presetNameDraft}
                  disabled={creatingShortcut !== null}
                  onChange={(event) => setPresetNameDraft(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      event.preventDefault()
                      void saveAsPreset()
                    }
                  }}
                />
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={creatingShortcut !== null}
                  onClick={() => setSavingPresetOpen(false)}
                >
                  {strings.dialogs.cancel}
                </Button>
                <Button
                  size="sm"
                  variant="primary"
                  loading={creatingShortcut === "preset"}
                  disabled={!presetNameDraft.trim() || creatingShortcut !== null}
                  onClick={() => void saveAsPreset()}
                >
                  {text.savePresetAction}
                </Button>
              </div>
            </Field>
          </div>
        )}

        {actionError && <StatusMessage tone="danger" {...actionError} />}

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-line pt-3">
          <div className="flex flex-wrap items-center gap-1.5">
            {selection && (
              <>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={submitting || creatingShortcut !== null}
                  onClick={() => {
                    setPresetNameDraft(suggestedPresetName(selection))
                    setSavingPresetOpen((open) => !open)
                  }}
                >
                  <BookmarkPlus size={14} aria-hidden />
                  {text.saveAsPreset}
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  loading={creatingShortcut === "rule"}
                  disabled={submitting || creatingShortcut !== null}
                  onClick={() => void handleCreateRule()}
                >
                  <FolderTree size={14} aria-hidden />
                  {text.createRule}
                </Button>
              </>
            )}
          </div>
          <div className="flex items-center gap-2">
            {onSkip && (
              <Button size="sm" variant="ghost" disabled={submitting} onClick={onSkip}>
                {text.skip}
              </Button>
            )}
            <Button variant="ghost" disabled={submitting} onClick={onClose}>
              {strings.dialogs.cancel}
            </Button>
            {selection ? (
              <Button variant="primary" loading={submitting} onClick={() => void confirmDownload()}>
                {isOverwrite ? text.downloadAgain : text.download}
              </Button>
            ) : (
              loadState.kind === "ready" &&
              !hasAnyOptions &&
              onConfirmFallback && (
                <Button variant="primary" loading={submitting} onClick={() => void confirmFallbackDownload()}>
                  {text.downloadDefault}
                </Button>
              )
            )}
          </div>
        </div>
      </div>
    </div>,
    document.body,
  )
}
