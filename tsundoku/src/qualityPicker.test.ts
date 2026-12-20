import { describe, expect, it } from "vitest"
import type { PendingLink } from "./bindings/PendingLink"
import type { Preset } from "./bindings/Preset"
import type { VideoFormats } from "./bindings/VideoFormats"
import type { VideoInfo } from "./bindings/VideoInfo"
import { describePresetError } from "./errors"
import {
  ASK_PRESET_ID,
  buildPresetFromQuality,
  buildQualitySelection,
  buildRuleDraftFromQuality,
  canChoosePendingQuality,
  canDeletePreset,
  defaultModalState,
  findActiveAudioLanguageGroup,
  findActiveResolutionGroup,
  findMatchingPreset,
  formatQualityFooterSummary,
  groupAudioOptionsByLanguage,
  groupVideoOptions,
  isAskPreset,
  isVideoEligibleForQuality,
  partitionAskPendingLinks,
  pickAudioOptionForLanguage,
  pickOptionForResolution,
  resolveVideoOptionWithAudioLanguage,
  suggestedPresetName,
  toggleSubtitleLanguage,
} from "./qualityPicker"
import { strings } from "./strings"

function makePreset(id: string, name: string, output: Preset["output"]): Preset {
  return {
    id,
    name,
    output,
    fileName: "%(title).150B [%(id)s].%(ext)s",
    folder: null,
    embedMetadata: true,
    embedThumbnail: true,
    embedChapters: output.kind !== "audio",
    embedSubtitles: false,
    subtitleLanguages: "en.*",
    sponsorBlock: "off",
    extraArguments: "",
  }
}

const sampleVideo: VideoInfo = {
  site: "youtube",
  siteName: "youtube.com",
  videoId: "abc123",
  url: "https://www.youtube.com/watch?v=abc123",
  title: "Sample Video",
  uploader: "SampleCreator",
  durationSeconds: 120,
  uploadDate: "2026-01-01",
  thumbnailUrl: null,
  bestHeight: 2160,
  post: null,
  files: null,
}

const sampleFormats: VideoFormats = {
  videoOptions: [
    {
      id: "401+251",
      videoFormatId: "401",
      audioFormatId: "251",
      formatSelector: "401+251",
      height: 2160,
      width: 3840,
      fps: 60,
      videoCodec: "AV1",
      audioCodec: "Opus",
      container: "mkv",
      estimatedBytes: 200_000_000,
      recommended: true,
    },
    {
      id: "137+140",
      videoFormatId: "137",
      audioFormatId: "140",
      formatSelector: "137+140",
      height: 1080,
      width: 1920,
      fps: 30,
      videoCodec: "H.264",
      audioCodec: "AAC",
      container: "mp4",
      estimatedBytes: 80_000_000,
      recommended: false,
    },
  ],
  audioOptions: [
    {
      id: "251",
      formatId: "251",
      formatSelector: "251",
      codec: "Opus",
      ext: "webm",
      abrKbps: 160,
      language: "en",
      isOriginal: true,
      estimatedBytes: 4_000_000,
      recommended: true,
    },
  ],
  videoStreams: [
    {
      formatId: "401",
      ext: "mp4",
      width: 3840,
      height: 2160,
      fps: 60,
      vcodec: "AV1",
      acodec: null,
      hasVideo: true,
      hasAudio: false,
      tbrKbps: 12000,
      vbrKbps: 12000,
      abrKbps: null,
      filesize: 196_000_000,
      formatNote: null,
      language: null,
      isOriginalAudio: false,
    },
    {
      formatId: "137",
      ext: "mp4",
      width: 1920,
      height: 1080,
      fps: 30,
      vcodec: "H.264",
      acodec: null,
      hasVideo: true,
      hasAudio: false,
      tbrKbps: 4000,
      vbrKbps: 4000,
      abrKbps: null,
      filesize: 76_000_000,
      formatNote: null,
      language: null,
      isOriginalAudio: false,
    },
  ],
  audioStreams: [
    {
      formatId: "251",
      ext: "webm",
      width: null,
      height: null,
      fps: null,
      vcodec: null,
      acodec: "Opus",
      hasVideo: false,
      hasAudio: true,
      tbrKbps: 160,
      vbrKbps: null,
      abrKbps: 160,
      filesize: 4_000_000,
      formatNote: null,
      language: "en",
      isOriginalAudio: true,
    },
    {
      formatId: "140-drc",
      ext: "m4a",
      width: null,
      height: null,
      fps: null,
      vcodec: null,
      acodec: "AAC",
      hasVideo: false,
      hasAudio: true,
      tbrKbps: 128,
      vbrKbps: null,
      abrKbps: 128,
      filesize: 3_200_000,
      formatNote: "DRC",
      language: "en",
      isOriginalAudio: true,
    },
  ],
  subtitles: [
    { code: "en", name: "English", automatic: false },
    { code: "ja", name: "Japanese", automatic: false },
  ],
  cached: true,
}

describe("qualityPicker helpers", () => {
  it("detects Ask preset and eligible video items", () => {
    const ask = makePreset(ASK_PRESET_ID, "Ask Every Time", { kind: "ask" })
    const best = makePreset("best-video", "Best Video", { kind: "video", maxHeight: null, container: "mkv" })
    expect(isAskPreset(ask)).toBe(true)
    expect(isAskPreset(best)).toBe(false)
    expect(canDeletePreset(ask, "best-video")).toBe(false)
    expect(canDeletePreset(ask, ASK_PRESET_ID)).toBe(false)
    expect(canDeletePreset(best, "best-video")).toBe(false)
    expect(canDeletePreset(best, ASK_PRESET_ID)).toBe(true)
    expect(describePresetError({ kind: "askCannotBeDeleted" })).toEqual({
      message: strings.presets.errors.askCannotBeDeleted,
    })
    expect(isVideoEligibleForQuality(sampleVideo)).toBe(true)
    expect(isVideoEligibleForQuality({ ...sampleVideo, post: { images: 2, videos: 0, others: 0 } })).toBe(false)
    expect(isVideoEligibleForQuality({ ...sampleVideo, files: { count: 1, bytes: 100 } })).toBe(false)
    expect(
      isVideoEligibleForQuality({
        ...sampleVideo,
        direct: { fromBrowser: true, sizeUnknown: false, remoteZipInspectable: false, remoteZipInspected: false },
      }),
    ).toBe(false)
  })

  it("initializes modal state from base preset and builds selections across modes", () => {
    const mp4Preset = makePreset("1080p-mp4", "1080p MP4", { kind: "video", maxHeight: 1080, container: "mp4" })
    const draft = defaultModalState(sampleFormats, mp4Preset)
    expect(draft.tab).toBe("video")
    expect(draft.videoOptionId).toBe("137+140")

    // Even when the base preset is audio-only, Download Options stays on Video + Audio when video options exist,
    // while still remembering the audio conversion format if the user switches to Audio Only.
    const mp3Preset = makePreset("audio-mp3", "Audio MP3", { kind: "audio", format: "mp3" })
    const fromAudioPreset = defaultModalState(sampleFormats, mp3Preset)
    expect(fromAudioPreset.tab).toBe("video")
    expect(fromAudioPreset.audioConvert).toBe("mp3")

    // When a media item has no video options, it defaults to Audio Only.
    const audioOnlyDraft = defaultModalState({ ...sampleFormats, videoOptions: [] }, mp4Preset)
    expect(audioOnlyDraft.tab).toBe("audio")

    const videoSel = buildQualitySelection(sampleFormats, draft)
    expect(videoSel).toMatchObject({
      mode: "video",
      formatSelector: "137+140",
      container: "mp4",
      height: 1080,
      summary: "1080p MP4",
      embedSubtitles: false,
    })

    const audioSel = buildQualitySelection(sampleFormats, {
      ...draft,
      tab: "audio",
      audioConvert: "mp3",
    })
    expect(audioSel).toMatchObject({
      mode: "audio",
      formatSelector: "251",
      container: null,
      audioFormat: "mp3",
      height: null,
    })

    const rawMixSel = buildQualitySelection(sampleFormats, {
      ...draft,
      useRawStreams: true,
      rawVideoId: "137",
      rawAudioId: "140-drc",
      advancedContainer: "mkv",
      embedSubtitles: true,
      subtitleLanguages: "en,ja",
    })
    expect(rawMixSel).toMatchObject({
      mode: "advanced",
      formatSelector: "137+140-drc",
      container: "mkv",
      height: 1080,
      embedSubtitles: true,
      subtitleLanguages: "en,ja",
    })

    const rawAudioOnly = buildQualitySelection(sampleFormats, {
      ...draft,
      useRawStreams: true,
      rawVideoId: "",
      rawAudioId: "140-drc",
      audioConvert: "flac",
    })
    expect(rawAudioOnly).toMatchObject({
      mode: "advanced",
      formatSelector: "140-drc",
      container: null,
      audioFormat: "flac",
      embedSubtitles: false,
    })
  })

  it("builds reusable presets, finds matching presets, and drafts site+uploader rules", () => {
    const mp4Preset = makePreset("1080p-mp4", "1080p MP4", { kind: "video", maxHeight: 1080, container: "mp4" })
    const askPreset = makePreset(ASK_PRESET_ID, "Ask Every Time", { kind: "ask" })
    const sel = buildQualitySelection(sampleFormats, defaultModalState(sampleFormats, mp4Preset))!

    expect(suggestedPresetName(sel)).toBe("1080p MP4")
    expect(findMatchingPreset([askPreset, mp4Preset], sel)?.id).toBe("1080p-mp4")

    const customBuilt = buildPresetFromQuality("  My 1080p  ", { ...sel, embedSubtitles: true }, askPreset)
    expect(customBuilt).toMatchObject({
      name: "My 1080p",
      output: { kind: "video", maxHeight: 1080, container: "mp4" },
      embedSubtitles: true,
      embedChapters: true,
    })
    expect(customBuilt.formatSelector).toBeUndefined()

    const withUploader = buildRuleDraftFromQuality(sampleVideo, "1080p-mp4")
    expect(withUploader.presetId).toBe("1080p-mp4")
    expect(withUploader.conditions).toHaveLength(2)
    expect(withUploader.conditions[0]).toMatchObject({ field: "site", operator: "is", value: "youtube.com" })
    expect(withUploader.conditions[1]).toMatchObject({ field: "uploader", operator: "is", value: "SampleCreator" })

    const siteOnly = buildRuleDraftFromQuality({ ...sampleVideo, uploader: null }, "1080p-mp4")
    expect(siteOnly.conditions).toHaveLength(1)
  })

  it("toggles subtitle language chips cleanly and partitions Pending ask links", () => {
    expect(toggleSubtitleLanguage("en.*,ja", "ja")).toBe("en.*")
    expect(toggleSubtitleLanguage("en.*", "ja")).toBe("en.*,ja")
    expect(toggleSubtitleLanguage("ja", "ja")).toBe("en.*")

    const askPreset = makePreset(ASK_PRESET_ID, "Ask Every Time", { kind: "ask" })
    const bestPreset = makePreset("best-video", "Best Video", { kind: "video", maxHeight: null, container: "mkv" })
    const mkPending = (id: number, overrides: Partial<PendingLink> = {}): PendingLink => ({
      id,
      link: `https://example.com/${id}`,
      state: "ready",
      startWhenRead: false,
      addedAt: 0,
      caught: false,
      fromFile: false,
      fromPage: false,
      ruleId: null,
      presetId: null,
      folder: null,
      packageId: null,
      creatorPicture: null,
      cookieSource: null,
      removedBefore: false,
      error: null,
      hold: null,
      listing: null,
      creator: null,
      savedListing: null,
      mirrors: [],
      preview: {
        video: { ...sampleVideo, videoId: `v${id}` },
        lastDownload: null,
        inQueue: false,
        missingJsRuntime: false,
        mirrors: [],
      },
      ...overrides,
    })

    const videoAsk = mkPending(1, { presetId: ASK_PRESET_ID })
    const videoNormal = mkPending(2, { presetId: "best-video" })
    const postAsk = mkPending(3, {
      presetId: ASK_PRESET_ID,
      preview: {
        video: { ...sampleVideo, videoId: "v3", post: { images: 2, videos: 0, others: 0 } },
        lastDownload: null,
        inQueue: false,
        missingJsRuntime: false,
        mirrors: [],
      },
    })

    expect(canChoosePendingQuality(videoAsk)).toBe(true)
    expect(canChoosePendingQuality(postAsk)).toBe(false)

    const split = partitionAskPendingLinks([videoAsk, videoNormal, postAsk], (link) =>
      link.presetId === ASK_PRESET_ID ? askPreset : bestPreset,
    )
    expect(split.ask.map((l) => l.id)).toEqual([1])
    expect(split.direct.map((l) => l.id)).toEqual([2, 3])
  })

  it("groups options by resolution+fps, preserves preferred codec across switches, and formats footer summary", () => {
    const richFormats: VideoFormats = {
      ...sampleFormats,
      videoOptions: [
        {
          id: "401+140",
          videoFormatId: "401",
          audioFormatId: "140",
          formatSelector: "401+140",
          height: 2160,
          width: 3840,
          fps: 60,
          videoCodec: "AV1",
          audioCodec: "AAC",
          container: "mp4",
          estimatedBytes: 500_000_000,
          recommended: true,
        },
        {
          id: "313+251",
          videoFormatId: "313",
          audioFormatId: "251",
          formatSelector: "313+251",
          height: 2160,
          width: 3840,
          fps: 60,
          videoCodec: "VP9",
          audioCodec: "Opus",
          container: "mkv",
          estimatedBytes: 1_000_000_000,
          recommended: false,
        },
        {
          id: "248+251",
          videoFormatId: "248",
          audioFormatId: "251",
          formatSelector: "248+251",
          height: 1080,
          width: 1920,
          fps: 30,
          videoCodec: "VP9",
          audioCodec: "Opus",
          container: "mkv",
          estimatedBytes: 200_000_000,
          recommended: false,
        },
        {
          id: "137+140",
          videoFormatId: "137",
          audioFormatId: "140",
          formatSelector: "137+140",
          height: 1080,
          width: 1920,
          fps: 30,
          videoCodec: "H.264",
          audioCodec: "AAC",
          container: "mp4",
          estimatedBytes: 250_000_000,
          recommended: false,
        },
        {
          id: "18",
          videoFormatId: "18",
          audioFormatId: null,
          formatSelector: "18",
          height: 360,
          width: 640,
          fps: 30,
          videoCodec: "H.264",
          audioCodec: "AAC",
          container: "mp4",
          estimatedBytes: 40_000_000,
          recommended: false,
        },
      ],
    }

    const groups = groupVideoOptions(richFormats.videoOptions)
    expect(groups.map((g) => g.label)).toEqual(["2160p 60fps", "1080p", "360p"])
    expect(groups[0].best).toBe(true)
    expect(findActiveResolutionGroup(groups, "248+251")?.label).toBe("1080p")

    expect(pickOptionForResolution(groups[1], "VP9").id).toBe("248+251")
    expect(pickOptionForResolution(groups[2], "VP9").id).toBe("18")

    const draft = { ...defaultModalState(richFormats, null), videoOptionId: "313+251", preferredCodec: "VP9" }
    const videoSelection = buildQualitySelection(richFormats, draft)
    expect(formatQualityFooterSummary(richFormats, draft, videoSelection)).toContain("2160p 60fps · VP9 · MKV")

    const audioDraft = { ...draft, tab: "audio" as const, audioConvert: "mp3" as const }
    const audioSelection = buildQualitySelection(richFormats, audioDraft)
    expect(formatQualityFooterSummary(richFormats, audioDraft, audioSelection)).toContain("Opus 160 kbps → MP3")
  })

  it("groups multi-language audio with Original pinned first, preserves codec, and re-pairs video selection", () => {
    const multiFormats: VideoFormats = {
      ...sampleFormats,
      audioOptions: [
        {
          id: "251-ta",
          formatId: "251-ta",
          formatSelector: "251-ta",
          codec: "Opus",
          ext: "webm",
          abrKbps: 119,
          language: "ta",
          languagePreference: -10,
          isOriginal: false,
          estimatedBytes: 4_200_000,
          recommended: false,
        },
        {
          id: "140-ta",
          formatId: "140-ta",
          formatSelector: "140-ta",
          codec: "AAC",
          ext: "m4a",
          abrKbps: 128,
          language: "ta",
          languagePreference: -10,
          isOriginal: false,
          estimatedBytes: 4_500_000,
          recommended: false,
        },
        {
          id: "251-en",
          formatId: "251-en",
          formatSelector: "251-en",
          codec: "Opus",
          ext: "webm",
          abrKbps: 118,
          language: "en-US",
          languagePreference: 10,
          isOriginal: true,
          estimatedBytes: 4_100_000,
          recommended: true,
        },
        {
          id: "140-en",
          formatId: "140-en",
          formatSelector: "140-en",
          codec: "AAC",
          ext: "m4a",
          abrKbps: 127,
          language: "en-US",
          languagePreference: 10,
          isOriginal: true,
          estimatedBytes: 4_400_000,
          recommended: false,
        },
      ],
      audioStreams: [
        {
          formatId: "251-en",
          ext: "webm",
          width: null,
          height: null,
          fps: null,
          vcodec: null,
          acodec: "Opus",
          hasVideo: false,
          hasAudio: true,
          tbrKbps: 118,
          vbrKbps: null,
          abrKbps: 118,
          filesize: 4_100_000,
          formatNote: "original (default)",
          language: "en-US",
          languagePreference: 10,
          isOriginalAudio: true,
        },
        {
          formatId: "140-en",
          ext: "m4a",
          width: null,
          height: null,
          fps: null,
          vcodec: null,
          acodec: "AAC",
          hasVideo: false,
          hasAudio: true,
          tbrKbps: 127,
          vbrKbps: null,
          abrKbps: 127,
          filesize: 4_400_000,
          formatNote: "original (default)",
          language: "en-US",
          languagePreference: 10,
          isOriginalAudio: true,
        },
        {
          formatId: "251-ta",
          ext: "webm",
          width: null,
          height: null,
          fps: null,
          vcodec: null,
          acodec: "Opus",
          hasVideo: false,
          hasAudio: true,
          tbrKbps: 119,
          vbrKbps: null,
          abrKbps: 119,
          filesize: 4_200_000,
          formatNote: "Tamil",
          language: "ta",
          languagePreference: -10,
          isOriginalAudio: false,
        },
        {
          formatId: "140-ta",
          ext: "m4a",
          width: null,
          height: null,
          fps: null,
          vcodec: null,
          acodec: "AAC",
          hasVideo: false,
          hasAudio: true,
          tbrKbps: 128,
          vbrKbps: null,
          abrKbps: 128,
          filesize: 4_500_000,
          formatNote: "Tamil",
          language: "ta",
          languagePreference: -10,
          isOriginalAudio: false,
        },
      ],
    }

    // Single-language formats keep audioLanguage null so the Audio Track dropdown stays hidden.
    expect(groupAudioOptionsByLanguage(sampleFormats.audioOptions)).toHaveLength(1)
    expect(defaultModalState(sampleFormats, null).audioLanguage).toBeNull()

    const groups = groupAudioOptionsByLanguage(multiFormats.audioOptions)
    expect(groups.map((g) => g.code)).toEqual(["en-US", "ta"])
    expect(groups[0].isOriginal).toBe(true)
    expect(groups[0].label).toContain("(Original)")

    const tamilGroup = findActiveAudioLanguageGroup(groups, "ta")!
    expect(pickAudioOptionForLanguage(tamilGroup, "AAC", 127).formatId).toBe("140-ta")
    expect(pickAudioOptionForLanguage(tamilGroup, "Opus", 118).formatId).toBe("251-ta")

    const draft = defaultModalState(multiFormats, null)
    expect(draft.audioLanguage).toBe("en-us")
    expect(draft.audioOptionId).toBe("251-en")

    const videoOptionEn = resolveVideoOptionWithAudioLanguage(multiFormats.videoOptions[1], "en-us", multiFormats)
    expect(videoOptionEn.formatSelector).toBe("137+140-en")
    expect(videoOptionEn.container).toBe("mp4")

    const videoSelTa = buildQualitySelection(multiFormats, {
      ...draft,
      videoOptionId: "137+140",
      audioLanguage: "ta",
    })
    expect(videoSelTa?.formatSelector).toBe("137+140-ta")
    expect(videoSelTa?.container).toBe("mp4")
  })
})
