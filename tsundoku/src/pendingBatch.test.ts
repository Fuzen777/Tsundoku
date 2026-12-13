import { describe, expect, it } from "vitest"
import type { FolderRule } from "./bindings/FolderRule"
import type { PendingLink } from "./bindings/PendingLink"
import type { PendingState } from "./bindings/PendingState"
import type { PresetsOverview } from "./bindings/PresetsOverview"
import type { VideoPreview } from "./bindings/VideoPreview"
import {
  BATCH_DEFAULT_PRESET,
  BATCH_MIXED_PRESET,
  acceptsBatchPreset,
  acceptsBatchRuleOrFolder,
  summarizePendingBatch,
} from "./pendingBatch"

function pendingLink(id: number, state: PendingState, fields: Partial<PendingLink> = {}): PendingLink {
  return {
    id,
    link: `https://example.com/${id}`,
    state,
    preview: null,
    error: null,
    presetId: null,
    folder: null,
    ruleId: null,
    startWhenRead: false,
    addedAt: 0,
    caught: false,
    fromFile: false,
    fromPage: false,
    hold: null,
    listing: null,
    creator: null,
    creatorPicture: null,
    savedListing: null,
    ...fields,
  }
}

function preview(options: { inQueue?: boolean; post?: boolean; files?: boolean } = {}): VideoPreview {
  return {
    video: {
      url: "https://example.com/v",
      post: options.post ? { images: 2, videos: 0, others: 0 } : null,
      files: options.files ? { count: 3, bytes: 100 } : null,
      postFiles: [],
      sharedFiles: [],
    },
    lastDownload: null,
    inQueue: options.inQueue ?? false,
    missingJsRuntime: false,
  } as unknown as VideoPreview
}

const RULES = [
  { id: "rule-1", name: "First", manual: true, enabled: true },
  { id: "rule-2", name: "Second", manual: false, enabled: true },
] as FolderRule[]

const PRESETS: PresetsOverview = {
  defaultId: "best-video",
  presets: [
    { id: "best-video", name: "Best Video" },
    { id: "audio-mp3", name: "Audio MP3" },
  ],
} as PresetsOverview

describe("pendingBatch eligibility", () => {
  it("allows Ready, Waiting, Reading, NeedsPassword, and Failed for rules/folders, skipping NeedsPicking and inQueue", () => {
    const ready = pendingLink(1, "ready", { preview: preview() })
    const waiting = pendingLink(2, "waiting")
    const reading = pendingLink(3, "reading")
    const password = pendingLink(4, "needsPassword")
    const failed = pendingLink(5, "failed")
    const picking = pendingLink(6, "needsPicking")
    const queued = pendingLink(7, "ready", { preview: preview({ inQueue: true }) })

    expect([ready, waiting, reading, password, failed].every(acceptsBatchRuleOrFolder)).toBe(true)
    expect(acceptsBatchRuleOrFolder(picking)).toBe(false)
    expect(acceptsBatchRuleOrFolder(queued)).toBe(false)
  })

  it("allows only read non-post, non-shared-file, non-queued links for presets", () => {
    const video = pendingLink(1, "ready", { preview: preview() })
    const post = pendingLink(2, "ready", { preview: preview({ post: true }) })
    const shared = pendingLink(3, "ready", { preview: preview({ files: true }) })
    const queued = pendingLink(4, "ready", { preview: preview({ inQueue: true }) })
    const unread = pendingLink(5, "waiting")
    const failed = pendingLink(6, "failed")

    expect(acceptsBatchPreset(video)).toBe(true)
    expect([post, shared, queued, unread, failed].every((link) => !acceptsBatchPreset(link))).toBe(true)
  })
})

describe("summarizePendingBatch", () => {
  it("reports mixed eligibility counts accurately", () => {
    const selected = [
      pendingLink(1, "ready", { preview: preview() }),
      pendingLink(2, "waiting"),
      pendingLink(3, "needsPicking"),
      pendingLink(4, "ready", { preview: preview({ inQueue: true }) }),
    ]
    const summary = summarizePendingBatch(selected, RULES, PRESETS)
    expect(summary.total).toBe(4)
    expect(summary.eligible.map((link) => link.id)).toEqual([1, 2])
    expect(summary.videos.map((link) => link.id)).toEqual([1])
  })

  it("handles all-ineligible selections", () => {
    const selected = [
      pendingLink(1, "needsPicking"),
      pendingLink(2, "ready", { preview: preview({ inQueue: true }) }),
    ]
    const summary = summarizePendingBatch(selected, RULES, PRESETS)
    expect(summary.eligible).toEqual([])
    expect(summary.videos).toEqual([])
    expect(summary.hasPickedRule).toBe(false)
    expect(summary.hasCustomFolder).toBe(false)
    expect(summary.presetValue).toBe(BATCH_DEFAULT_PRESET)
  })

  it("detects shared, partial, and deleted picked rules", () => {
    const allSame = [
      pendingLink(1, "ready", { preview: preview(), ruleId: "rule-1" }),
      pendingLink(2, "waiting", { ruleId: "rule-1" }),
    ]
    expect(summarizePendingBatch(allSame, RULES, PRESETS)).toMatchObject({
      hasPickedRule: true,
      sharedRuleId: "rule-1",
      withPickedRuleCount: 2,
    })

    const partial = [
      pendingLink(1, "ready", { preview: preview(), ruleId: "rule-1" }),
      pendingLink(2, "waiting", { ruleId: null }),
    ]
    expect(summarizePendingBatch(partial, RULES, PRESETS)).toMatchObject({
      hasPickedRule: true,
      sharedRuleId: null,
      withPickedRuleCount: 1,
    })

    const deletedRule = [
      pendingLink(1, "ready", { preview: preview(), ruleId: "deleted-rule" }),
      pendingLink(2, "waiting"),
    ]
    expect(summarizePendingBatch(deletedRule, RULES, PRESETS)).toMatchObject({
      hasPickedRule: false,
      sharedRuleId: null,
      withPickedRuleCount: 0,
    })
  })

  it("detects shared and mixed custom folders", () => {
    const shared = [
      pendingLink(1, "ready", { preview: preview(), folder: "D:\\Media" }),
      pendingLink(2, "failed", { folder: "D:\\Media" }),
    ]
    expect(summarizePendingBatch(shared, RULES, PRESETS)).toMatchObject({
      hasCustomFolder: true,
      sharedFolder: "D:\\Media",
      withCustomFolderCount: 2,
    })

    const mixed = [
      pendingLink(1, "ready", { preview: preview(), folder: "D:\\Media" }),
      pendingLink(2, "ready", { preview: preview(), folder: "D:\\Other" }),
    ]
    expect(summarizePendingBatch(mixed, RULES, PRESETS)).toMatchObject({
      hasCustomFolder: true,
      sharedFolder: null,
      withCustomFolderCount: 2,
    })
  })

  it("resolves batch preset value across default, shared, and mixed video presets", () => {
    const allDefault = [
      pendingLink(1, "ready", { preview: preview(), presetId: null }),
      pendingLink(2, "ready", { preview: preview({ post: true }) }),
      pendingLink(3, "ready", { preview: preview(), presetId: "deleted-preset" }),
    ]
    expect(summarizePendingBatch(allDefault, RULES, PRESETS).presetValue).toBe(BATCH_DEFAULT_PRESET)

    const allSame = [
      pendingLink(1, "ready", { preview: preview(), presetId: "audio-mp3" }),
      pendingLink(2, "ready", { preview: preview(), presetId: "audio-mp3" }),
      pendingLink(3, "ready", { preview: preview({ files: true }) }),
    ]
    expect(summarizePendingBatch(allSame, RULES, PRESETS).presetValue).toBe("audio-mp3")

    const mixedWithDefault = [
      pendingLink(1, "ready", { preview: preview(), presetId: "audio-mp3" }),
      pendingLink(2, "ready", { preview: preview(), presetId: null }),
    ]
    expect(summarizePendingBatch(mixedWithDefault, RULES, PRESETS).presetValue).toBe(BATCH_MIXED_PRESET)

    const mixedPresets = [
      pendingLink(1, "ready", { preview: preview(), presetId: "audio-mp3" }),
      pendingLink(2, "ready", { preview: preview(), presetId: "best-video" }),
    ]
    expect(summarizePendingBatch(mixedPresets, RULES, PRESETS).presetValue).toBe(BATCH_MIXED_PRESET)
  })
})
