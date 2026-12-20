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
  findActiveAudioLanguageGroup,
  findActiveResolutionGroup,
  findMatchingPreset,
  formatQualityFooterSummary,
  groupAudioOptionsByLanguage,
  groupVideoOptions,
  pickAudioOptionForLanguage,
  pickOptionForResolution,
  resolveVideoOptionWithAudioLanguage,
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
 * Two-column interactive quality picker modal (`TSUN-113`, redesigned in `TSUN-153`):
 * - **Left column**: `Video + Audio` / `Audio Only` segmented control, compact **Resolution** pills + **Codec & Format**
 *   cards (preserving preferred codec across resolution switches), or concise audio radio options.
 * - **Right column**: always-visible **Trim Clip** (with live stream / storyboard preview), **Embed Subtitles** (Video)
 *   or **Convert To** (Audio), and expandable **Advanced Format Selector**.
 * - **Footer**: `Save as Preset…` & `Create Rule…` on the left; live summary pill + `Cancel` + `Download` on the right.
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
  const audioTrackId = useId()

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
  const footerSummary = formats && draft ? formatQualityFooterSummary(formats, draft, selection) : null
  const resolutionGroups = formats ? groupVideoOptions(formats.videoOptions) : []
  const activeGroup = findActiveResolutionGroup(resolutionGroups, draft?.videoOptionId ?? null)
  const activeVideoOption = formats
    ? (formats.videoOptions.find((candidate) => candidate.id === draft?.videoOptionId) ?? formats.videoOptions[0] ?? null)
    : null
  const audioLanguageGroups = formats ? groupAudioOptionsByLanguage(formats.audioOptions) : []
  const hasMultiLanguageAudio = audioLanguageGroups.length >= 2
  const activeAudioGroup = findActiveAudioLanguageGroup(audioLanguageGroups, draft?.audioLanguage ?? null)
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

  const leftCountText =
    draft && formats
      ? draft.tab === "audio"
        ? hasMultiLanguageAudio && activeAudioGroup
          ? text.audioFormatsForLanguage(activeAudioGroup.options.length, audioLanguageGroups.length)
          : text.audioOptionsCount(formats.audioOptions.length)
        : text.resolutionsSummary(resolutionGroups.length, formats.videoOptions.length)
      : null

  function handleAudioLanguageChange(nextKey: string) {
    if (!draft || !formats) return
    const nextGroup = findActiveAudioLanguageGroup(audioLanguageGroups, nextKey)
    if (!nextGroup) return
    const currentAudio = formats.audioOptions.find((candidate) => candidate.id === draft.audioOptionId) ?? null
    const nextAudio = pickAudioOptionForLanguage(
      nextGroup,
      draft.preferredAudioCodec ?? currentAudio?.codec ?? null,
      currentAudio?.abrKbps ?? null,
    )
    const activeVideo =
      formats.videoOptions.find((candidate) => candidate.id === draft.videoOptionId) ?? formats.videoOptions[0] ?? null
    const resolvedVideo = activeVideo ? resolveVideoOptionWithAudioLanguage(activeVideo, nextGroup.key, formats) : null
    updateDraft({
      audioLanguage: nextGroup.key,
      audioOptionId: nextAudio.id,
      rawAudioId: draft.useRawStreams ? draft.rawAudioId : (resolvedVideo?.audioFormatId ?? nextAudio.formatId),
    })
  }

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
        className="flex max-h-[90vh] w-full max-w-4xl flex-col overflow-hidden rounded-xl border border-line-strong bg-bg shadow-lg"
      >
        {/* Header */}
        <header className="flex items-center justify-between gap-3 border-b border-line px-5 py-3.5">
          <div className="flex min-w-0 items-center gap-2">
            <h2 id={titleId} className="text-base font-semibold text-fg">
              {text.title}
            </h2>
            {batchProgress && batchProgress.total > 1 && (
              <span className="rounded-full border border-line bg-surface px-2 py-0.5 text-xs text-fg-secondary tabular-nums">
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
        </header>

        {/* Video strip */}
        <div className="flex items-center gap-3 border-b border-line bg-surface px-5 py-3">
          <Thumbnail url={video.thumbnailUrl} className="w-24 shrink-0" />
          <div className="min-w-0 flex-1">
            <p className="line-clamp-2 font-medium text-fg">{video.title}</p>
            {metaLine && <p className="truncate text-xs text-fg-secondary">{metaLine}</p>}
          </div>
        </div>

        {/* Body */}
        {loadState.kind === "loading" ? (
          <div className="flex items-center justify-center gap-2.5 px-5 py-16 text-fg-secondary" role="status">
            <Loader2 size={16} className="animate-spin text-accent" aria-hidden />
            <span>{text.loading}</span>
          </div>
        ) : loadState.kind === "error" ? (
          <div className="flex flex-col gap-3 p-5">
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
        ) : !hasAnyOptions || !draft || !formats ? (
          <div className="p-5">
            <div className="flex flex-col items-start gap-2 rounded-md border border-line bg-card p-4">
              <p className="font-medium text-fg">{text.noFormatsTitle}</p>
              <p className="text-sm text-fg-secondary">{text.noFormatsBody}</p>
            </div>
          </div>
        ) : (
          <div className="grid min-h-0 flex-1 grid-cols-1 divide-y divide-line overflow-y-auto lg:grid-cols-[minmax(0,1.08fr)_minmax(0,0.92fr)] lg:divide-x lg:divide-y-0 lg:overflow-hidden">
            {/* Left column: Quality selector */}
            <div className="flex min-w-0 flex-col gap-4 p-5 lg:overflow-y-auto">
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
                {!draft.useRawStreams && leftCountText && (
                  <span className="text-xs text-fg-muted tabular-nums">{leftCountText}</span>
                )}
              </div>

              {draft.useRawStreams && (
                <div className="rounded-md border border-line bg-card px-3 py-2.5 text-xs text-fg-secondary">
                  {text.advancedRawActive}
                </div>
              )}

              {!draft.useRawStreams && draft.tab === "video" && (
                <>
                  {resolutionGroups.length === 0 ? (
                    <p className="text-xs text-fg-muted">{text.noFormatsTitle}</p>
                  ) : (
                    <div className="flex flex-col gap-4">
                      {/* Resolution pills */}
                      <div className="flex flex-col gap-2">
                        <p className="text-xs font-medium text-fg-secondary">{text.resolutionLabel}</p>
                        <div
                          className="grid grid-cols-3 gap-2 sm:grid-cols-4"
                          role="radiogroup"
                          aria-label={text.resolutionLabel}
                        >
                          {resolutionGroups.map((group) => {
                            const active = activeGroup?.key === group.key
                            return (
                              <button
                                key={group.key}
                                type="button"
                                role="radio"
                                aria-checked={active}
                                disabled={submitting}
                                onClick={() => {
                                  const picked = pickOptionForResolution(group, draft.preferredCodec)
                                  updateDraft({ videoOptionId: picked.id })
                                }}
                                className={classes(
                                  "flex items-center justify-center gap-1 rounded-md border px-2.5 py-2 text-xs font-semibold tabular-nums transition-colors focus-visible:outline-2 focus-visible:outline-accent",
                                  active
                                    ? "border-accent-fill bg-accent-fill text-on-accent"
                                    : "border-line bg-card text-fg hover:border-accent hover:bg-input",
                                )}
                              >
                                <span className="truncate">{group.label}</span>
                                {group.best && <span aria-hidden>{text.bestStar}</span>}
                              </button>
                            )
                          })}
                        </div>
                      </div>

                      {/* Codec & Format cards for selected resolution */}
                      {activeGroup && (
                        <div className="flex flex-col gap-2 border-t border-line pt-3">
                          <p className="text-xs font-medium text-fg-secondary">
                            {text.codecFormatFor(activeGroup.label)}
                          </p>
                          <div
                            className="flex flex-col gap-1.5"
                            role="radiogroup"
                            aria-label={text.codecFormatFor(activeGroup.label)}
                          >
                            {activeGroup.options.map((rawOption) => {
                              const option = resolveVideoOptionWithAudioLanguage(rawOption, draft.audioLanguage, formats)
                              const active = (draft.videoOptionId ?? activeGroup.options[0]?.id) === rawOption.id
                              const codecs = [option.videoCodec, option.audioCodec].filter(Boolean).join(" + ")
                              return (
                                <button
                                  key={rawOption.id}
                                  type="button"
                                  role="radio"
                                  aria-checked={active}
                                  disabled={submitting}
                                  onClick={() =>
                                    updateDraft({
                                      videoOptionId: rawOption.id,
                                      preferredCodec: rawOption.videoCodec ?? draft.preferredCodec,
                                      rawVideoId: draft.useRawStreams ? draft.rawVideoId : option.videoFormatId,
                                      rawAudioId: draft.useRawStreams
                                        ? draft.rawAudioId
                                        : (option.audioFormatId ?? draft.rawAudioId),
                                    })
                                  }
                                  className={classes(
                                    "flex items-center justify-between gap-3 rounded-md border px-3 py-2.5 text-left transition-colors focus-visible:outline-2 focus-visible:outline-accent",
                                    active
                                      ? "border-accent bg-accent/10"
                                      : "border-line bg-card hover:bg-input",
                                  )}
                                >
                                  <span className="flex min-w-0 items-center gap-2.5">
                                    <span
                                      className={classes(
                                        "flex size-4 shrink-0 items-center justify-center rounded-full border",
                                        active
                                          ? "border-accent-fill bg-accent-fill text-on-accent"
                                          : "border-line-strong bg-surface",
                                      )}
                                      aria-hidden
                                    >
                                      {active && <Check size={10} strokeWidth={3} />}
                                    </span>
                                    <span className="truncate font-medium text-fg">
                                      {codecs || option.container.toUpperCase()}
                                    </span>
                                    <span className="shrink-0 rounded border border-line bg-surface px-1.5 py-0.5 text-[11px] font-medium text-fg-secondary">
                                      {option.container.toUpperCase()}
                                    </span>
                                    {option.recommended && (
                                      <span className="shrink-0 rounded-full border border-line bg-surface px-1.5 py-0.5 text-[11px] font-medium text-fg-secondary">
                                        {text.bestBadge}
                                      </span>
                                    )}
                                  </span>
                                  {option.estimatedBytes !== null && (
                                    <span className="shrink-0 text-xs font-medium text-fg tabular-nums">
                                      {text.sizeEstimate(formatBytes(option.estimatedBytes))}
                                    </span>
                                  )}
                                </button>
                              )
                            })}
                          </div>
                        </div>
                      )}

                      {hasMultiLanguageAudio && activeAudioGroup && activeVideoOption?.audioFormatId !== null && (
                        <div className="border-t border-line pt-3">
                          <Field label={text.audioTrack} htmlFor={audioTrackId}>
                            <SelectInput
                              id={audioTrackId}
                              className="w-full"
                              value={activeAudioGroup.key}
                              disabled={submitting}
                              onChange={(event) => handleAudioLanguageChange(event.target.value)}
                            >
                              {audioLanguageGroups.map((group) => (
                                <option key={group.key} value={group.key}>
                                  {group.label}
                                </option>
                              ))}
                            </SelectInput>
                          </Field>
                        </div>
                      )}
                    </div>
                  )}
                </>
              )}

              {!draft.useRawStreams && draft.tab === "audio" && (
                <div className="flex flex-col gap-3">
                  {hasMultiLanguageAudio && activeAudioGroup && (
                    <Field label={text.audioTrack} htmlFor={audioTrackId}>
                      <SelectInput
                        id={audioTrackId}
                        className="w-full"
                        value={activeAudioGroup.key}
                        disabled={submitting}
                        onChange={(event) => handleAudioLanguageChange(event.target.value)}
                      >
                        {audioLanguageGroups.map((group) => (
                          <option key={group.key} value={group.key}>
                            {group.label}
                          </option>
                        ))}
                      </SelectInput>
                    </Field>
                  )}
                  <div className="flex flex-col gap-1.5" role="radiogroup" aria-label={text.tabs.audio}>
                    {(activeAudioGroup?.options ?? []).length === 0 ? (
                      <p className="text-xs text-fg-muted">{text.noFormatsTitle}</p>
                    ) : (
                      (activeAudioGroup?.options ?? []).map((option, index) => {
                        const active = draft.audioOptionId === option.id
                        const label = text.audioLabel(option.codec, option.abrKbps, option.ext)
                        const meta =
                          option.estimatedBytes !== null
                            ? text.sizeEstimate(formatBytes(option.estimatedBytes))
                            : null
                        const isBest = option.recommended || index === 0
                        return (
                          <button
                            key={option.id}
                            type="button"
                            role="radio"
                            aria-checked={active}
                            disabled={submitting}
                            onClick={() =>
                              updateDraft({
                                audioOptionId: option.id,
                                preferredAudioCodec: option.codec ?? draft.preferredAudioCodec,
                                rawAudioId: draft.useRawStreams ? draft.rawAudioId : option.formatId,
                              })
                            }
                            className={classes(
                              "flex items-center justify-between gap-3 rounded-md border px-3 py-2.5 text-left transition-colors focus-visible:outline-2 focus-visible:outline-accent",
                              active
                                ? "border-accent bg-accent/10"
                                : "border-line bg-card hover:bg-input",
                            )}
                          >
                            <span className="flex min-w-0 items-center gap-2.5">
                              <span
                                className={classes(
                                  "flex size-4 shrink-0 items-center justify-center rounded-full border",
                                  active
                                    ? "border-accent-fill bg-accent-fill text-on-accent"
                                    : "border-line-strong bg-surface",
                                )}
                                aria-hidden
                              >
                                {active && <Check size={10} strokeWidth={3} />}
                              </span>
                              <span className="truncate font-medium text-fg tabular-nums">{label}</span>
                              {isBest && (
                                <span className="shrink-0 rounded-full border border-line bg-surface px-1.5 py-0.5 text-[11px] font-medium text-fg-secondary">
                                  {text.bestBadge}
                                </span>
                              )}
                            </span>
                            {meta && <span className="shrink-0 text-xs text-fg-secondary tabular-nums">{meta}</span>}
                          </button>
                        )
                      })
                    )}
                  </div>
                </div>
              )}
            </div>

            {/* Right column: Always-visible Trim Clip, Subtitles / Convert To, and Advanced */}
            <div className="flex min-w-0 flex-col gap-3.5 bg-surface p-5 lg:overflow-y-auto">
              {trimDuration !== null && (
                <ClipTrimmer
                  duration={trimDuration}
                  value={clipDraft}
                  clipPreview={formats.clipPreview ?? null}
                  thumbnailUrl={video.thumbnailUrl}
                  disabled={submitting}
                  alwaysExpanded
                  onChange={setClipDraft}
                />
              )}

              {(draft.tab === "video" || draft.useRawStreams) && (
                <div className="flex flex-col gap-2.5 rounded-md border border-line bg-card p-3.5">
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
                                    ? "border-accent-fill bg-accent-fill font-medium text-on-accent"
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

              {!draft.useRawStreams && draft.tab === "audio" && (
                <div className="flex flex-col gap-2.5 rounded-md border border-line bg-card p-3.5">
                  <h3 className="text-xs font-semibold text-fg">{text.convertTo}</h3>
                  <div className="flex flex-wrap gap-1.5" role="radiogroup" aria-label={text.convertTo}>
                    {AUDIO_FORMATS.map((value) => {
                      const active = draft.audioConvert === value
                      return (
                        <button
                          key={value}
                          type="button"
                          role="radio"
                          aria-checked={active}
                          disabled={submitting}
                          onClick={() => updateDraft({ audioConvert: value as AudioFormat })}
                          className={classes(
                            "rounded-md border px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-accent",
                            active
                              ? "border-accent-fill bg-accent-fill text-on-accent"
                              : "border-line bg-surface text-fg hover:border-accent",
                          )}
                        >
                          {strings.presets.fields.audioFormats[value]}
                        </button>
                      )
                    })}
                  </div>
                </div>
              )}

              {/* Advanced Format Selector */}
              <div className="flex flex-col gap-2 rounded-md border border-line bg-card p-3">
                <button
                  type="button"
                  aria-expanded={advancedOpen}
                  onClick={() => setAdvancedOpen((was) => !was)}
                  className="flex w-full items-center justify-between gap-2 text-xs font-medium text-fg focus-visible:outline-2 focus-visible:outline-accent"
                >
                  <span>{text.advancedTitle}</span>
                  <span className="text-fg-muted">{advancedOpen ? text.advancedHide : text.advancedShow}</span>
                </button>
                {advancedOpen && (
                  <div className="flex flex-col gap-3 border-t border-line pt-2.5">
                    {selection && (
                      <div className="flex flex-col gap-1">
                        <p className="text-xs text-fg-muted">{text.formatExpressionHint}</p>
                        <pre className="overflow-x-auto rounded border border-line bg-input px-2.5 py-1.5 font-mono text-xs text-fg select-all">
                          {`-f ${selection.formatSelector}`}
                        </pre>
                      </div>
                    )}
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
                  </div>
                )}
              </div>
            </div>
          </div>
        )}

        {savingPresetOpen && selection && (
          <div className="border-t border-line bg-surface px-5 py-3">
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

        {actionError && (
          <div className="border-t border-line px-5 py-2.5">
            <StatusMessage tone="danger" {...actionError} />
          </div>
        )}

        <footer className="flex flex-wrap items-center justify-between gap-2.5 border-t border-line bg-bg px-5 py-3">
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
          <div className="flex flex-wrap items-center gap-2">
            {footerSummary && (
              <span className="rounded-full border border-line bg-surface px-2.5 py-1 text-xs font-medium text-fg tabular-nums">
                {footerSummary}
              </span>
            )}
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
        </footer>
      </div>
    </div>,
    document.body,
  )
}
