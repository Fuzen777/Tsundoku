import type { AudioFormat } from "./bindings/AudioFormat"
import type { FolderRule } from "./bindings/FolderRule"
import type { PendingLink } from "./bindings/PendingLink"
import type { Preset } from "./bindings/Preset"
import type { QualitySelection } from "./bindings/QualitySelection"
import type { RuleCondition } from "./bindings/RuleCondition"
import type { VideoContainer } from "./bindings/VideoContainer"
import type { VideoFormats } from "./bindings/VideoFormats"
import type { VideoInfo } from "./bindings/VideoInfo"
import type { VideoOption } from "./bindings/VideoOption"
import { formatBytes, joinDetails } from "./format"
import { strings } from "./strings"

/** Built-in ID of the Ask Every Time preset (`presets::ASK_PRESET_ID`). */
export const ASK_PRESET_ID = "ask-every-time"

const DEFAULT_FILE_NAME = "%(title).150B [%(id)s].%(ext)s"

/** Editable UI state inside `QualityPickerModal`. */
export interface QualityDraft {
  tab: "video" | "audio"
  videoOptionId: string | null
  preferredCodec: string | null
  audioOptionId: string | null
  audioConvert: AudioFormat
  embedSubtitles: boolean
  subtitleLanguages: string
  useRawStreams: boolean
  rawVideoId: string
  rawAudioId: string
  advancedContainer: VideoContainer
}

/** One resolution + fps bucket aggregating codec/container variants in the compact picker (`TSUN-153`). */
export interface VideoResolutionGroup {
  key: string
  label: string
  height: number | null
  fps: number | null
  best: boolean
  options: VideoOption[]
}

export function isAskPreset(preset: Pick<Preset, "output"> | null | undefined): boolean {
  return preset?.output.kind === "ask"
}

export function canDeletePreset(preset: Pick<Preset, "id" | "output">, defaultId: string): boolean {
  return preset.id !== defaultId && preset.id !== ASK_PRESET_ID && !isAskPreset(preset)
}

export function isVideoEligibleForQuality(video: VideoInfo | null | undefined): boolean {
  return Boolean(video && video.post === null && video.files === null && video.direct == null)
}

export function canChoosePendingQuality(link: PendingLink): boolean {
  return (
    link.state === "ready" &&
    !link.preview?.inQueue &&
    !link.startWhenRead &&
    isVideoEligibleForQuality(link.preview?.video)
  )
}

function toVideoContainer(value: string): VideoContainer {
  if (value === "mp4" || value === "mkv") return value
  return "original"
}

/** Builds initial selection state in `QualityPickerModal` from `formats` and optional `basePreset`. */
export function defaultModalState(formats: VideoFormats, basePreset: Preset | null): QualityDraft {
  const defaultTab: "video" | "audio" =
    formats.videoOptions.length === 0 && formats.audioOptions.length > 0
      ? "audio"
      : basePreset?.output.kind === "audio" && formats.audioOptions.length > 0
        ? "audio"
        : "video"

  let pickedVideo = formats.videoOptions[0] ?? null
  if (basePreset?.output.kind === "video") {
    const maxHeight = basePreset.output.maxHeight
    const preferredContainer = basePreset.output.container
    const matching = formats.videoOptions.find(
      (opt) =>
        (maxHeight === null || (opt.height ?? 0) <= maxHeight) &&
        (preferredContainer === "original" || opt.container === preferredContainer),
    )
    const fallbackHeight = formats.videoOptions.find((opt) => maxHeight === null || (opt.height ?? 0) <= maxHeight)
    pickedVideo = matching ?? fallbackHeight ?? pickedVideo
  }

  const pickedAudio = formats.audioOptions[0] ?? null
  const audioConvert: AudioFormat = basePreset?.output.kind === "audio" ? basePreset.output.format : "original"
  const rawVideoId = pickedVideo?.videoFormatId ?? formats.videoStreams[0]?.formatId ?? ""
  const rawAudioId = pickedVideo?.audioFormatId ?? pickedAudio?.formatId ?? formats.audioStreams[0]?.formatId ?? ""
  const advancedContainer: VideoContainer =
    basePreset?.output.kind === "video"
      ? basePreset.output.container
      : pickedVideo
        ? toVideoContainer(pickedVideo.container)
        : "mkv"

  return {
    tab: defaultTab,
    videoOptionId: pickedVideo?.id ?? null,
    preferredCodec: pickedVideo?.videoCodec ?? null,
    audioOptionId: pickedAudio?.id ?? null,
    audioConvert,
    embedSubtitles: basePreset ? basePreset.embedSubtitles : false,
    subtitleLanguages: basePreset?.subtitleLanguages.trim() || "en.*",
    useRawStreams: formats.videoOptions.length === 0 && formats.audioOptions.length === 0 && formats.videoStreams.length > 0,
    rawVideoId,
    rawAudioId,
    advancedContainer,
  }
}

/** Groups flat `VideoOption[]` rows by `(height, high-fps)` while preserving order (`TSUN-153`). */
export function groupVideoOptions(options: readonly VideoOption[]): VideoResolutionGroup[] {
  const groups: VideoResolutionGroup[] = []
  const byKey = new Map<string, VideoResolutionGroup>()
  for (const option of options) {
    const fpsBucket = option.fps !== null && option.fps >= 48 ? option.fps : null
    const key = `${option.height ?? "unknown"}-${fpsBucket ?? "std"}`
    let group = byKey.get(key)
    if (!group) {
      const label = option.height
        ? strings.qualityPicker.resolutionFps(option.height, fpsBucket)
        : strings.qualityPicker.unknownQuality
      group = {
        key,
        label,
        height: option.height,
        fps: fpsBucket,
        best: false,
        options: [],
      }
      byKey.set(key, group)
      groups.push(group)
    }
    if (option.recommended) group.best = true
    group.options.push(option)
  }
  return groups
}

/** Returns the resolution group containing `videoOptionId`, or the first group when unset. */
export function findActiveResolutionGroup(
  groups: readonly VideoResolutionGroup[],
  videoOptionId: string | null,
): VideoResolutionGroup | null {
  if (groups.length === 0) return null
  if (videoOptionId !== null) {
    const found = groups.find((group) => group.options.some((opt) => opt.id === videoOptionId))
    if (found) return found
  }
  return groups[0]
}

/** Picks the option matching `preferredCodec` (case-insensitive) inside `group`, else its first option. */
export function pickOptionForResolution(group: VideoResolutionGroup, preferredCodec: string | null): VideoOption {
  if (preferredCodec) {
    const wanted = preferredCodec.trim().toLowerCase()
    const match = group.options.find((opt) => opt.videoCodec?.trim().toLowerCase() === wanted)
    if (match) return match
  }
  return group.options[0]
}

/** Compact live summary pill displayed in the `QualityPickerModal` footer beside Download (`TSUN-153`). */
export function formatQualityFooterSummary(
  formats: VideoFormats,
  draft: QualityDraft,
  selection: QualitySelection | null,
): string | null {
  if (!selection) return null
  if (draft.useRawStreams) {
    return `${selection.summary} · -f ${selection.formatSelector}`
  }
  if (draft.tab === "audio") {
    const option =
      formats.audioOptions.find((candidate) => candidate.id === draft.audioOptionId) ?? formats.audioOptions[0]
    if (!option) return selection.summary
    const base = [option.codec ?? option.ext.toUpperCase(), option.abrKbps ? `${option.abrKbps} kbps` : null]
      .filter(Boolean)
      .join(" ")
    const converted =
      draft.audioConvert === "original" ? base : `${base} → ${strings.presets.fields.audioFormats[draft.audioConvert]}`
    return joinDetails([
      converted,
      option.estimatedBytes !== null ? strings.qualityPicker.sizeEstimate(formatBytes(option.estimatedBytes)) : null,
    ])
  }
  const option =
    formats.videoOptions.find((candidate) => candidate.id === draft.videoOptionId) ?? formats.videoOptions[0]
  if (!option) return selection.summary
  const res = option.height
    ? strings.qualityPicker.resolutionFps(option.height, option.fps)
    : strings.qualityPicker.unknownQuality
  return joinDetails([
    res,
    option.videoCodec,
    option.container.toUpperCase(),
    option.estimatedBytes !== null ? strings.qualityPicker.sizeEstimate(formatBytes(option.estimatedBytes)) : null,
  ])
}

/** Converts current modal state into a backend `QualitySelection`, or `null` if no stream is selectable. */
export function buildQualitySelection(formats: VideoFormats, draft: QualityDraft): QualitySelection | null {
  const subtitleLanguages = draft.subtitleLanguages.trim() || "en.*"

  if (draft.useRawStreams) {
    const videoId = draft.rawVideoId.trim()
    const audioId = draft.rawAudioId.trim()
    if (!videoId && !audioId) return null

    if (!videoId) {
      return {
        mode: "advanced",
        formatSelector: audioId,
        container: null,
        audioFormat: draft.audioConvert,
        height: null,
        summary: streamSummaryAudio(formats, audioId, draft.audioConvert),
        embedSubtitles: false,
        subtitleLanguages,
        exactCut: false,
      }
    }

    const videoStream = formats.videoStreams.find((s) => s.formatId === videoId) ?? null
    const selector = audioId ? `${videoId}+${audioId}` : videoId
    const res = videoStream?.height
      ? strings.qualityPicker.resolutionFps(videoStream.height, videoStream.fps ? Math.round(videoStream.fps) : null)
      : strings.qualityPicker.customQuality
    const containerLabel = strings.presets.fields.containers[draft.advancedContainer]
    return {
      mode: "advanced",
      formatSelector: selector,
      container: draft.advancedContainer,
      audioFormat: null,
      height: videoStream?.height ?? null,
      summary: `${res} ${containerLabel}`,
      embedSubtitles: draft.embedSubtitles,
      subtitleLanguages,
      exactCut: false,
    }
  }

  if (draft.tab === "audio") {
    const option =
      formats.audioOptions.find((candidate) => candidate.id === draft.audioOptionId) ?? formats.audioOptions[0]
    if (!option) return null
    const convertLabel =
      draft.audioConvert === "original"
        ? (option.codec ?? option.ext.toUpperCase())
        : strings.presets.fields.audioFormats[draft.audioConvert]
    return {
      mode: "audio",
      formatSelector: option.formatSelector,
      container: null,
      audioFormat: draft.audioConvert,
      height: null,
      summary: strings.presets.summary.audio(convertLabel),
      embedSubtitles: false,
      subtitleLanguages,
      exactCut: false,
    }
  }

  const option =
    formats.videoOptions.find((candidate) => candidate.id === draft.videoOptionId) ?? formats.videoOptions[0]
  if (!option) return null
  const container = toVideoContainer(option.container)
  const res = option.height
    ? strings.qualityPicker.resolutionFps(option.height, option.fps)
    : strings.qualityPicker.unknownQuality
  const containerLabel = strings.presets.fields.containers[container]
  return {
    mode: "video",
    formatSelector: option.formatSelector,
    container,
    audioFormat: null,
    height: option.height,
    summary: `${res} ${containerLabel}`,
    embedSubtitles: draft.embedSubtitles,
    subtitleLanguages,
    exactCut: false,
  }
}

function streamSummaryAudio(formats: VideoFormats, audioId: string, format: AudioFormat): string {
  if (format !== "original") {
    return strings.presets.summary.audio(strings.presets.fields.audioFormats[format])
  }
  const stream = formats.audioStreams.find((s) => s.formatId === audioId)
  return strings.presets.summary.audio(stream?.acodec ?? stream?.ext.toUpperCase() ?? strings.presets.fields.audioFormats.original)
}

/** Suggests a clean default preset name when clicking Save as Preset… or auto-creating one for Create Rule…. */
export function suggestedPresetName(selection: QualitySelection): string {
  if (selection.mode === "audio" || (selection.container === null && selection.audioFormat !== null)) {
    const formatLabel = strings.presets.fields.audioFormats[selection.audioFormat ?? "original"]
    return `${strings.presets.fields.audio} ${formatLabel}`
  }
  const containerLabel = strings.presets.fields.containers[selection.container ?? "mkv"]
  if (selection.height !== null) return `${selection.height}p ${containerLabel}`
  return `${strings.presets.fields.best} ${containerLabel}`
}

/** Builds a reusable `Preset` draft (with `formatSelector` cleared so it works on other videos) from `selection`. */
export function buildPresetFromQuality(
  name: string,
  selection: QualitySelection,
  basePreset: Preset | null,
): Preset {
  const isAudio = selection.mode === "audio" || (selection.container === null && selection.audioFormat !== null)
  const output: Preset["output"] = isAudio
    ? { kind: "audio", format: selection.audioFormat ?? "original" }
    : {
        kind: "video",
        maxHeight: selection.height,
        container: selection.container ?? "mkv",
      }
  return {
    id: "",
    name: name.trim() || suggestedPresetName(selection),
    output,
    fileName: basePreset?.fileName || DEFAULT_FILE_NAME,
    folder: basePreset?.folder ?? null,
    embedMetadata: basePreset?.embedMetadata ?? true,
    embedThumbnail: basePreset?.embedThumbnail ?? true,
    embedChapters: isAudio ? false : (basePreset?.embedChapters ?? true),
    embedSubtitles: isAudio ? false : selection.embedSubtitles,
    subtitleLanguages: selection.subtitleLanguages.trim() || basePreset?.subtitleLanguages || "en.*",
    sponsorBlock: basePreset?.sponsorBlock ?? "off",
    extraArguments: basePreset?.extraArguments ?? "",
  }
}

/** Finds an existing non-Ask preset whose output format and subtitle embedding already match `selection`. */
export function findMatchingPreset(presets: readonly Preset[], selection: QualitySelection): Preset | null {
  const isAudio = selection.mode === "audio" || (selection.container === null && selection.audioFormat !== null)
  const targetLangs = selection.subtitleLanguages.trim() || "en.*"
  return (
    presets.find((preset) => {
      if (preset.output.kind === "ask") return false
      if (isAudio) {
        return preset.output.kind === "audio" && preset.output.format === (selection.audioFormat ?? "original")
      }
      if (preset.output.kind !== "video") return false
      const targetContainer = selection.container ?? "mkv"
      if (preset.output.maxHeight !== selection.height || preset.output.container !== targetContainer) return false
      if (preset.embedSubtitles !== selection.embedSubtitles) return false
      return !selection.embedSubtitles || (preset.subtitleLanguages.trim() || "en.*") === targetLangs
    }) ?? null
  )
}

/** Builds a pre-filled automatic `FolderRule` draft targeting `video`'s site (and uploader when present) + `presetId`. */
export function buildRuleDraftFromQuality(video: VideoInfo, presetId: string | null): FolderRule {
  const conditions: RuleCondition[] = [
    {
      field: "site",
      operator: "is",
      value: video.siteName,
      caseSensitive: false,
      join: "all",
    },
  ]
  const uploader = video.uploader?.trim()
  if (uploader) {
    conditions.push({
      field: "uploader",
      operator: "is",
      value: uploader,
      caseSensitive: false,
      join: "all",
    })
  }
  return {
    id: "",
    name: uploader
      ? strings.qualityPicker.ruleFromUploader(video.siteName, uploader)
      : strings.qualityPicker.ruleFromSite(video.siteName),
    enabled: true,
    manual: false,
    conditions,
    folder: "",
    presetId,
    downloadRightAway: null,
    unpack: null,
    seed: undefined,
    torrentFolder: undefined,
    fileName: "",
    missingValues: "standIn",
    cookiesFrom: undefined,
    folderOverrides: undefined,
  }
}

export function subtitleLanguageList(value: string): string[] {
  return value
    .split(",")
    .map((part) => part.trim())
    .filter((part) => part.length > 0)
}

/** Adds or removes a language code in a comma-separated `--sub-langs` string. */
export function toggleSubtitleLanguage(current: string, code: string): string {
  const list = subtitleLanguageList(current)
  const index = list.findIndex((item) => item === code)
  const next = index >= 0 ? list.filter((_, i) => i !== index) : [...list, code]
  return next.length > 0 ? next.join(",") : "en.*"
}

/** Splits Pending links into those needing on-the-fly quality picking (ready videos with `Ask Every Time`) and the rest. */
export function partitionAskPendingLinks<T extends PendingLink>(
  links: readonly T[],
  presetForLink: (link: T) => Preset | null,
): { direct: T[]; ask: T[] } {
  const direct: T[] = []
  const ask: T[] = []
  for (const link of links) {
    const video = link.preview?.video
    if (link.state === "ready" && isVideoEligibleForQuality(video) && isAskPreset(presetForLink(link))) {
      ask.push(link)
    } else {
      direct.push(link)
    }
  }
  return { direct, ask }
}

/** Filters items from Feeds or ListingPicker whose resolved preset is `Ask Every Time`. */
export function askItemsNeedingQuality<T extends { video: VideoInfo }>(
  items: readonly T[],
  presetForItem: (item: T) => Preset | null,
): T[] {
  return items.filter((item) => isVideoEligibleForQuality(item.video) && isAskPreset(presetForItem(item)))
}
