import { describe, expect, it, vi } from "vitest"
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
  pendingBatchMenuItems,
  pendingDestinationMenuItems,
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
    packageId: null,
    cookieSource: null,
    removedBefore: false,
    mirrors: [],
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

describe("pendingDestinationMenuItems", () => {
  const ruleLabel = (number: number) => RULES[number - 1]?.name || `Rule ${number}`

  it("builds single-item destination menu with rule submenu, matching reset, folder pick, and usual folder reset", () => {
    const onChooseRule = vi.fn()
    const onChooseFolder = vi.fn()
    const onResetFolder = vi.fn()
    const link = pendingLink(10, "ready", {
      preview: preview(),
      ruleId: "rule-1",
      folder: "D:\\Custom",
    })

    const items = pendingDestinationMenuItems({
      links: [link],
      scope: "item",
      rules: RULES,
      ruleLabel,
      onChooseRule,
      onChooseFolder,
      onResetFolder,
    })

    expect(items.map((item) => item.label)).toEqual([
      "Apply a Rule…",
      "Use the Matching Rules",
      "Change Folder…",
      "Use the Usual Folder",
    ])
    const applySubmenu = items[0]
    expect("items" in applySubmenu).toBe(true)
    if ("items" in applySubmenu) {
      expect(
        applySubmenu.items.map((choice) => ({ label: choice.label, group: "group" in choice ? choice.group : undefined })),
      ).toEqual([
        { label: "First", group: "Manual Rules" },
        { label: "Second", group: "Automatic Rules" },
      ])
      const second = applySubmenu.items[1]
      if ("onSelect" in second) second.onSelect()
      expect(onChooseRule).toHaveBeenCalledWith([10], "rule-2")
    }
    if ("onSelect" in items[1]) items[1].onSelect()
    expect(onChooseRule).toHaveBeenCalledWith([10], null)
    if ("onSelect" in items[2]) items[2].onSelect()
    expect(onChooseFolder).toHaveBeenCalledWith([10], "D:\\Custom")
    if ("onSelect" in items[3]) items[3].onSelect()
    expect(onResetFolder).toHaveBeenCalledWith([10])
  })

  it("omits reset items for a single item without picked rule (or deleted rule) and without custom folder", () => {
    const link = pendingLink(11, "waiting", { ruleId: "deleted-rule", folder: null })
    const items = pendingDestinationMenuItems({
      links: [link],
      scope: "item",
      rules: RULES,
      ruleLabel,
      onChooseRule: vi.fn(),
      onChooseFolder: vi.fn(),
      onResetFolder: vi.fn(),
    })

    expect(items.map((item) => item.label)).toEqual(["Apply a Rule…", "Change Folder…"])
  })

  it("supports unread, needsPassword, and failed links while returning [] for needsPicking and inQueue", () => {
    for (const link of [
      pendingLink(1, "waiting"),
      pendingLink(2, "reading"),
      pendingLink(3, "needsPassword"),
      pendingLink(4, "failed"),
    ]) {
      const items = pendingDestinationMenuItems({
        links: [link],
        scope: "item",
        rules: RULES,
        ruleLabel,
        onChooseRule: vi.fn(),
        onChooseFolder: vi.fn(),
        onResetFolder: vi.fn(),
      })
      expect(items.map((item) => item.label)).toEqual(["Apply a Rule…", "Change Folder…"])
    }

    for (const ineligible of [
      pendingLink(5, "needsPicking"),
      pendingLink(6, "ready", { preview: preview({ inQueue: true }) }),
    ]) {
      expect(
        pendingDestinationMenuItems({
          links: [ineligible],
          scope: "item",
          rules: RULES,
          ruleLabel,
          onChooseRule: vi.fn(),
          onChooseFolder: vi.fn(),
          onResetFolder: vi.fn(),
        }),
      ).toEqual([])
    }
  })

  it("builds counted group-scope items excluding Needs Attention and In Downloads links", () => {
    const onChooseRule = vi.fn()
    const onChooseFolder = vi.fn()
    const onResetFolder = vi.fn()
    const groupLinks = [
      pendingLink(1, "ready", { preview: preview(), ruleId: "rule-1", folder: "D:\\Shared" }),
      pendingLink(2, "waiting", { folder: "D:\\Shared" }),
      pendingLink(3, "failed"),
      pendingLink(4, "needsPicking", { ruleId: "rule-1", folder: "D:\\Ignored" }),
      pendingLink(5, "ready", { preview: preview({ inQueue: true }), ruleId: "rule-2", folder: "D:\\Ignored" }),
    ]

    const items = pendingDestinationMenuItems({
      links: groupLinks,
      scope: "group",
      rules: RULES,
      ruleLabel,
      onChooseRule,
      onChooseFolder,
      onResetFolder,
    })

    expect(items.map((item) => item.label)).toEqual([
      "Apply a Rule to 3 Links…",
      "Use the Matching Rules for 1 Link",
      "Change Folder for 3 Links…",
      "Use the Usual Folder for 2 Links",
    ])
    const applySubmenu = items[0]
    if ("items" in applySubmenu) {
      const first = applySubmenu.items[0]
      if ("onSelect" in first) first.onSelect()
      expect(onChooseRule).toHaveBeenCalledWith([1, 2, 3], "rule-1")
    }
    if ("onSelect" in items[1]) items[1].onSelect()
    expect(onChooseRule).toHaveBeenCalledWith([1, 2, 3], null)
    if ("onSelect" in items[2]) items[2].onSelect()
    expect(onChooseFolder).toHaveBeenCalledWith([1, 2, 3], undefined)
    if ("onSelect" in items[3]) items[3].onSelect()
    expect(onResetFolder).toHaveBeenCalledWith([1, 2, 3])
  })

  it("passes shared folder defaultPath for uniform custom folders, omits Apply a Rule when rules are empty, and returns [] when disabled or empty-eligible", () => {
    const onChooseFolder = vi.fn()
    const uniformLinks = [
      pendingLink(1, "ready", { preview: preview(), folder: "D:\\OneFolder" }),
      pendingLink(2, "needsPassword", { folder: "D:\\OneFolder" }),
    ]

    const withoutRules = pendingDestinationMenuItems({
      links: uniformLinks,
      scope: "group",
      rules: [],
      ruleLabel,
      onChooseRule: vi.fn(),
      onChooseFolder,
      onResetFolder: vi.fn(),
    })

    expect(withoutRules.map((item) => item.label)).toEqual([
      "Change Folder for 2 Links…",
      "Use the Usual Folder for 2 Links",
    ])
    if ("onSelect" in withoutRules[0]) withoutRules[0].onSelect()
    expect(onChooseFolder).toHaveBeenCalledWith([1, 2], "D:\\OneFolder")

    expect(
      pendingDestinationMenuItems({
        links: uniformLinks,
        scope: "group",
        rules: RULES,
        ruleLabel,
        disabled: true,
        onChooseRule: vi.fn(),
        onChooseFolder: vi.fn(),
        onResetFolder: vi.fn(),
      }),
    ).toEqual([])
  })

  it("summarizes unfetched, fetched, and active Needs Attention profiles for batch Pre-Fetch controls", () => {
    const saved = {
      kind: "channel" as const,
      title: "Saved Channel",
      siteName: "youtube.com",
      thumbnailUrl: null,
      itemCount: 25,
      newestOnly: true,
      hasMore: true,
      total: null,
      pickedCount: null,
    }
    const summary = summarizePendingBatch(
      [
        pendingLink(1, "needsPicking", { savedListing: null }),
        pendingLink(2, "needsPicking", { savedListing: saved }),
        pendingLink(3, "needsPicking", { prefetchState: "fetching" }),
        pendingLink(4, "needsPicking", { prefetchState: "queued" }),
        pendingLink(5, "ready", { preview: preview() }),
      ],
      RULES,
      PRESETS,
    )
    expect(summary.unfetchedProfiles.map((l) => l.id)).toEqual([1])
    expect(summary.fetchedProfiles.map((l) => l.id)).toEqual([2])
    expect(summary.activePrefetches.map((l) => l.id)).toEqual([3, 4])
  })
})

describe("pendingBatchMenuItems", () => {
  it("builds full counted multi-select RMB actions with eligible destination IDs and two-step Remove", () => {
    const onStart = vi.fn()
    const onDownloadAgain = vi.fn()
    const onPrefetch = vi.fn()
    const onCancelPrefetch = vi.fn()
    const onTryAgain = vi.fn()
    const onChooseRule = vi.fn()
    const onChooseFolder = vi.fn()
    const onResetFolder = vi.fn()
    const onSelectPackage = vi.fn()
    const onNewPackage = vi.fn()
    const onCopyLinks = vi.fn()
    const onRemove = vi.fn()

    const links = [
      pendingLink(1, "ready", { preview: preview(), ruleId: "rule-1" }),
      pendingLink(2, "ready", {
        preview: { ...preview(), lastDownload: { downloadedAt: 1, preset: "Best Video" } } as unknown as VideoPreview,
        folder: "D:\\Custom",
      }),
      pendingLink(3, "failed"),
      pendingLink(4, "needsPicking", { prefetchState: "fetching" }),
      pendingLink(5, "ready", { preview: preview({ inQueue: true }) }),
    ]

    const items = pendingBatchMenuItems({
      links,
      rules: RULES,
      ruleLabel: (number) => `Rule ${number}`,
      disabled: false,
      canStart: true,
      onStart,
      onDownloadAgain,
      onPrefetch,
      onCancelPrefetch,
      onTryAgain,
      onChooseRule,
      onChooseFolder,
      onResetFolder,
      onSelectPackage,
      onNewPackage,
      onCopyLinks,
      onRemove,
    })

    expect(items.map((item) => item.label)).toEqual([
      "Cancel Pre-Fetch for 1 Profile",
      "Start 1 Link",
      "Download 1 Link Again",
      "Try 1 Link Again",
      "Apply a Rule to 3 Links…",
      "Use the Matching Rules for 1 Link",
      "Change Folder for 3 Links…",
      "Use the Usual Folder for 1 Link",
      "Copy 5 Links",
      "Remove 5 Links",
    ])

    const applyRule = items.find((item) => item.label === "Apply a Rule to 3 Links…")
    expect(applyRule && "items" in applyRule).toBe(true)
    if (applyRule && "items" in applyRule) {
      const rule1 = applyRule.items[0]
      if ("onSelect" in rule1) rule1.onSelect()
      // Only eligible links (1, 2, 3) receive the rule; needsPicking (4) and inQueue (5) are skipped.
      expect(onChooseRule).toHaveBeenCalledWith([1, 2, 3], "rule-1")
    }

    const changeFolder = items.find((item) => item.label === "Change Folder for 3 Links…")
    if (changeFolder && "onSelect" in changeFolder) changeFolder.onSelect()
    expect(onChooseFolder).toHaveBeenCalledWith([1, 2, 3], undefined)

    const cancelPrefetch = items.find((item) => item.label === "Cancel Pre-Fetch for 1 Profile")
    if (cancelPrefetch && "onSelect" in cancelPrefetch) cancelPrefetch.onSelect()
    expect(onCancelPrefetch).toHaveBeenCalledWith([4])

    const removeItem = items.at(-1)
    expect(removeItem).toMatchObject({
      label: "Remove 5 Links",
      danger: true,
      confirmLabel: "Click again to remove 5 links",
    })
    if (removeItem && "onSelect" in removeItem) removeItem.onSelect()
    expect(onRemove).toHaveBeenCalledWith([1, 2, 3, 4, 5])
  })
})
