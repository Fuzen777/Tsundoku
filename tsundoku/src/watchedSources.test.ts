import { describe, expect, it } from "vitest"
import type { WatchedItem } from "./bindings/WatchedItem"
import type { WatchedSource } from "./bindings/WatchedSource"
import { normalizeContainerId } from "./cookieSources"
import { stepTwoStepConfirm, menuConfirmTarget } from "./twoStepConfirm"
import {
  activeDisplayPreset,
  allLockedItems,
  allNewItems,
  allNewUnfollowMenuItem,
  arrangeSources,
  checkAllIdle,
  checkAllSources,
  checkFoundItems,
  emptyAllNewAction,
  DEFAULT_WATCHED_ARRANGEMENT,
  findWatchedSource,
  formatSampleItem,
  formatWatchedPreviewTooltip,
  hiddenDisplayCount,
  isExpanded,
  isSiteDisabled,
  isSourceEffectivelyDisabled,
  latestDownloadsQuery,
  matchesOnlyWithNew,
  newCount,
  newItemStartsTicked,
  orderedSampleVideos,
  siteKey,
  sortSources,
  sourceDisableStatus,
  sourceLabels,
  sourceName,
  stripShape,
  WATCHED_DISPLAY_PRESETS,
  watchedSites,
} from "./watchedSources"

function item(id: string, dates: { uploadDate?: string; approximateDate?: string; firstSeenAt?: number } = {}): WatchedItem {
  return {
    video: {
      site: "youtube",
      siteName: "youtube.com",
      videoId: id,
      url: `https://www.youtube.com/watch?v=${id}`,
      title: `Video ${id}`,
      uploader: null,
      durationSeconds: 10,
      uploadDate: dates.uploadDate ?? null,
      thumbnailUrl: null,
      bestHeight: null,
      post: null,
      files: null,
    },
    approximateDate: dates.approximateDate ?? null,
    firstSeenAt: dates.firstSeenAt ?? 0,
    lastDownload: null,
    inQueue: false,
    picked: null,
  }
}

function source(id: number, facts: Partial<WatchedSource> = {}): WatchedSource {
  return {
    id,
    url: `https://www.youtube.com/@source${id}/videos`,
    kind: "channel",
    name: `Source ${id}`,
    customName: null,
    siteName: "youtube.com",
    thumbnailUrl: null,
    picture: null,
    folder: null,
    presetId: null,
    newItemsStart: null,
    unpack: null,
    addedAt: 1000 + id,
    lastCheckedAt: 2000 + id,
    lastError: null,
    checking: false,
    downloadedCount: 0,
    latestPost: null,
    newItems: [],
    lockedItems: [],
    skippedItems: [],
    disabled: false,
    pinned: false,
    dormant: false,
    quietSince: 1000 + id,
    cookieSource: null,
    resolvedCookies: null,
    scheduleOverride: null,
    scheduleInfo: {
      effectiveMode: "off",
      overridden: false,
      effectiveIntervalSecs: null,
      nextCheckAt: null,
      medianPostGapSecs: null,
      dailyHour: null,
      dailyMinute: null,
    },
    ...facts,
  }
}

const ids = (sources: readonly WatchedSource[]) => sources.map((entry) => entry.id)
const failed = { kind: "failed", detail: "boom" } as const

describe("sortSources", () => {
  const sources = [
    source(1, { name: "beta", newItems: [item("a")], latestPost: "2026-11-01", lastCheckedAt: null }),
    source(2, { name: "Alpha", newItems: [item("b"), item("c")], latestPost: null, lastCheckedAt: 50 }),
    source(3, { name: "gamma", newItems: [], latestPost: "2026-11-09", lastCheckedAt: 90 }),
    source(4, { name: "alpha 2", newItems: [item("d")], latestPost: "2025-01-01", lastCheckedAt: 70 }),
  ]

  it("puts the most new first, ties by name", () => {
    expect(ids(sortSources(sources, "mostNew", true))).toEqual([2, 4, 1, 3])
    expect(ids(sortSources(sources, "mostNew", false))).toEqual([3, 4, 1, 2])
  })

  it("sorts names as people read them", () => {
    expect(ids(sortSources(sources, "name", false))).toEqual([2, 4, 1, 3])
    expect(ids(sortSources(sources, "name", true))).toEqual([3, 1, 4, 2])
  })

  it("leaves what a source doesn't have last, whichever the direction", () => {
    expect(ids(sortSources(sources, "lastChecked", true))).toEqual([3, 4, 2, 1])
    expect(ids(sortSources(sources, "lastChecked", false))).toEqual([2, 4, 3, 1])
    expect(ids(sortSources(sources, "latestPost", true))).toEqual([3, 1, 4, 2])
  })

  it("sorts by when each was watched", () => {
    expect(ids(sortSources(sources, "added", false))).toEqual([1, 2, 3, 4])
    expect(ids(sortSources(sources, "added", true))).toEqual([4, 3, 2, 1])
  })

  it("sorts by custom name when set, falling back to the site's name", () => {
    const custom = [
      source(1, { name: "Alpha", customName: "Zebra" }),
      source(2, { name: "Zulu", customName: "Beta" }),
      source(3, { name: "Middle", customName: null }),
    ]
    expect(ids(sortSources(custom, "name", false))).toEqual([2, 3, 1])
    expect(sourceName(custom[0])).toBe("Zebra")
    expect(sourceName(custom[2])).toBe("Middle")
  })
})

describe("arrangeSources", () => {
  const youtube = source(1, { name: "A channel" })
  const instagram = source(2, { name: "An account", kind: "account", siteName: "instagram.com" })
  const broken = source(3, { name: "Broken", siteName: "x.com", lastError: failed })

  it("groups by site, under Needs Attention's failed checks", () => {
    const { groups, headings } = arrangeSources([youtube, instagram, broken], DEFAULT_WATCHED_ARRANGEMENT)
    expect(headings).toBe(true)
    expect(groups.map((group) => [group.label, ids(group.items)])).toEqual([
      ["Needs Attention", [3]],
      ["instagram.com", [2]],
      ["youtube.com", [1]],
    ])
  })

  it("lists everything without headings when ungrouped and nothing failed", () => {
    const { groups, headings } = arrangeSources([youtube, instagram], {
      ...DEFAULT_WATCHED_ARRANGEMENT,
      group: "none",
      sort: "name",
      descending: false,
    })
    expect(headings).toBe(false)
    expect(groups.map((group) => ids(group.items))).toEqual([[1, 2]])
  })

  it("puts the rest under Other Sources when ungrouped and a check failed", () => {
    const { groups, headings } = arrangeSources([youtube, broken], { ...DEFAULT_WATCHED_ARRANGEMENT, group: "none" })
    expect(headings).toBe(true)
    expect(groups.map((group) => [group.label, ids(group.items)])).toEqual([
      ["Needs Attention", [3]],
      ["Other Sources", [1]],
    ])
  })

  it("has no groups for no sources", () => {
    expect(arrangeSources([], DEFAULT_WATCHED_ARRANGEMENT).groups).toEqual([])
  })

  it("filters to sources with new items, errors, or active checks when onlyWithNew is enabled", () => {
    const quiet = source(4, { name: "Quiet" })
    const busy = source(5, { name: "Checking", checking: true })
    const hasNew = source(6, { name: "Has New", newItems: [item("n1")] })
    const { groups } = arrangeSources([quiet, busy, hasNew, broken], {
      ...DEFAULT_WATCHED_ARRANGEMENT,
      onlyWithNew: true,
    })
    expect(groups.flatMap((group) => ids(group.items)).sort((a, b) => a - b)).toEqual([3, 5, 6])
    expect(
      arrangeSources([quiet], { ...DEFAULT_WATCHED_ARRANGEMENT, onlyWithNew: true }).groups,
    ).toEqual([])
  })
})

describe("display presets and only-with-new helpers", () => {
  it("recognizes Everyday, Inspect, and custom display states", () => {
    expect(activeDisplayPreset(WATCHED_DISPLAY_PRESETS.inspect)).toBe("inspect")
    expect(activeDisplayPreset(WATCHED_DISPLAY_PRESETS.everyday)).toBe("everyday")
    expect(hiddenDisplayCount(WATCHED_DISPLAY_PRESETS.inspect)).toBe(0)
    expect(hiddenDisplayCount(WATCHED_DISPLAY_PRESETS.everyday)).toBe(3)
    const custom = { showLatestDownloads: false, showDetails: true, showExtraActions: true }
    expect(activeDisplayPreset(custom)).toBeNull()
    expect(hiddenDisplayCount(custom)).toBe(1)
  })

  it("retains new, failed, and checking sources in matchesOnlyWithNew", () => {
    expect(matchesOnlyWithNew(source(1))).toBe(false)
    expect(matchesOnlyWithNew(source(2, { newItems: [item("x")] }))).toBe(true)
    expect(matchesOnlyWithNew(source(3, { lastError: failed }))).toBe(true)
    expect(matchesOnlyWithNew(source(4, { checking: true }))).toBe(true)
  })
})

describe("allNewItems", () => {
  it("puts every source's new items together, the latest posted first, each once", () => {
    const first = source(1, {
      name: "First",
      newItems: [item("old", { uploadDate: "2026-01-01" }), item("shared", { approximateDate: "2026-11-03" })],
    })
    const second = source(2, {
      name: "Second",
      newItems: [
        item("shared", { uploadDate: "2026-11-03" }),
        item("undated", { firstSeenAt: Date.parse("2026-11-05T12:00:00Z") / 1000 }),
        item("newest", { uploadDate: "2026-11-10" }),
      ],
    })
    const items = allNewItems([second, first])
    expect(items.map((entry) => [entry.video.videoId, entry.sourceName])).toEqual([
      ["newest", "Second"],
      ["undated", "Second"],
      ["shared", "First"],
      ["old", "First"],
    ])
  })

  it("names a source with its site when another one has the same name", () => {
    const sources = [
      source(1, { name: "NASA", siteName: "youtube.com", newItems: [item("a")] }),
      source(2, { name: "nasa", siteName: "x.com", newItems: [item("b")] }),
      source(3, { name: "3Blue1Brown", newItems: [item("c")] }),
    ]
    expect(allNewItems(sources).map((entry) => entry.sourceName).sort()).toEqual([
      "3Blue1Brown",
      "NASA on youtube.com",
      "nasa on x.com",
    ])
  })

  it("uses custom names when labeling and disambiguating sources", () => {
    const sources = [
      source(1, { name: "Channel A", customName: "Favorites", siteName: "youtube.com", newItems: [item("a")] }),
      source(2, { name: "Channel B", customName: "favorites", siteName: "x.com", newItems: [item("b")] }),
      source(3, { name: "Channel C", customName: null, siteName: "youtube.com", newItems: [item("c")] }),
    ]
    expect(sourceLabels(sources)).toEqual(
      new Map([
        [1, "Favorites on youtube.com"],
        [2, "favorites on x.com"],
        [3, "Channel C"],
      ]),
    )
    expect(allNewItems(sources).map((entry) => entry.sourceName).sort()).toEqual([
      "Channel C",
      "Favorites on youtube.com",
      "favorites on x.com",
    ])
  })
})

describe("dormant sources", () => {
  const active = source(1)
  const quiet = source(2, { dormant: true })
  const quietAndFailed = source(3, { dormant: true, pinned: true, lastError: { kind: "unsupportedSite" } })
  const quietAndOff = source(4, { dormant: true, disabled: true })
  const all = [quietAndOff, quietAndFailed, quiet, active]

  it("sit together just above Disabled, pinned and failed ones too, whatever the grouping", () => {
    for (const group of ["site", "none"] as const) {
      const { groups, headings } = arrangeSources(all, { ...DEFAULT_WATCHED_ARRANGEMENT, group })
      expect(headings).toBe(true)
      expect(groups.map((each) => each.key).slice(1)).toEqual(["dormant", "disabled"])
      expect(ids(groups[0].items)).toEqual([1])
      expect(ids(groups[1].items).sort()).toEqual([2, 3])
      expect(ids(groups[2].items)).toEqual([4])
    }
  })

  it("are left out of Check All", () => {
    expect(ids(checkAllSources(all, DEFAULT_WATCHED_ARRANGEMENT))).toEqual([1])
  })
})

describe("newCount and isExpanded", () => {
  const quiet = source(1)
  const busy = source(2, { newItems: [item("a"), item("b")] })

  it("counts the new items across the sources, leaving locked items out", () => {
    const withLocked = source(3, { lockedItems: [item("c"), item("d")] })
    expect(newCount([quiet, busy, withLocked])).toBe(2)
    expect(ids(sortSources([quiet, busy, withLocked], "mostNew", true))).toEqual([2, 1, 3])
    expect(isExpanded(withLocked, new Map())).toBe(false)
    expect(checkFoundItems([quiet, busy], [quiet, busy, withLocked])).toBe(false)
    expect(
      checkFoundItems([source(1, { lockedItems: [] })], [source(1, { lockedItems: [item("c")] })]),
    ).toBe(false)
  })

  it("opens a source with new items, unless it was opened or closed by hand", () => {
    expect(isExpanded(quiet, new Map())).toBe(false)
    expect(isExpanded(busy, new Map())).toBe(true)
    expect(isExpanded(busy, new Map([[2, false]]))).toBe(false)
    expect(isExpanded(quiet, new Map([[1, true]]))).toBe(true)
  })
})

describe("allLockedItems", () => {
  it("puts every source's locked items together, newest posted first, each once from the first source", () => {
    const first = source(1, {
      name: "First",
      lockedItems: [
        item("old", { uploadDate: "2026-01-01" }),
        item("shared", { approximateDate: "2026-11-03" }),
      ],
    })
    const second = source(2, {
      name: "Second",
      lockedItems: [
        item("shared", { uploadDate: "2026-11-03" }),
        item("newest", { uploadDate: "2026-11-10" }),
      ],
    })
    const items = allLockedItems([second, first])
    expect(items.map((entry) => [entry.video.videoId, entry.sourceName])).toEqual([
      ["newest", "Second"],
      ["shared", "First"],
      ["old", "First"],
    ])
  })
})

describe("newItemStartsTicked", () => {
  const downloaded: WatchedItem = {
    ...item("old"),
    lastDownload: {
      id: 1,
      preset: "Best Video",
      filePath: "old.mp4",
      fileSize: null,
      format: null,
      downloadedAt: 0,
      fileExists: true,
      fileCount: 1,
    },
  }

  it("follows the source's own choice, else Settings', else unticked", () => {
    expect(newItemStartsTicked(item("a"), source(1, { newItemsStart: "ticked" }), "unticked")).toBe(true)
    expect(newItemStartsTicked(item("a"), source(1, { newItemsStart: "unticked" }), "ticked")).toBe(false)
    expect(newItemStartsTicked(item("a"), source(1), "ticked")).toBe(true)
    expect(newItemStartsTicked(item("a"), source(1), "unticked")).toBe(false)
    expect(newItemStartsTicked(item("a"), source(1), undefined)).toBe(false)
  })

  it("never ticks what was downloaded before", () => {
    expect(newItemStartsTicked(downloaded, source(1, { newItemsStart: "ticked" }), "ticked")).toBe(false)
  })
})

describe("checkFoundItems", () => {
  const before = [source(1, { newItems: [item("a")] }), source(2)]

  it("tells when a source has a new item it didn't have", () => {
    expect(checkFoundItems(before, [source(1, { newItems: [item("b"), item("a")] }), source(2)])).toBe(true)
    expect(checkFoundItems(before, [source(1, { newItems: [item("a")] }), source(2, { newItems: [item("c")] })])).toBe(
      true,
    )
  })

  it("is quiet while nothing new came: the same items, fewer, or a check that found none", () => {
    expect(checkFoundItems(before, before)).toBe(false)
    expect(checkFoundItems(before, [source(1), source(2)])).toBe(false)
    expect(checkFoundItems(before, [source(1, { newItems: [item("a")], lastCheckedAt: 9000 }), source(2)])).toBe(false)
  })

  it("doesn't count a source added since, whose new items came with the adding", () => {
    expect(checkFoundItems(before, [...before, source(3, { newItems: [item("d")] })])).toBe(false)
  })
})

describe("the latest downloads strip", () => {
  it("asks the history for what the source met, the latest downloaded first, ungrouped, with no other filter", () => {
    expect(latestDownloadsQuery(7)).toEqual({
      origin: null,
      search: null,
      site: null,
      preset: null,
      kind: null,
      files: null,
      downloadedFrom: null,
      downloadedUntil: null,
      watchedSource: 7,
      folder: null,
      group: "none",
      sort: "downloaded",
      descending: true,
    })
  })

  it("shows a post's picture square and a video's wide", () => {
    expect(stripShape({ post: { images: 3, videos: 0, others: 0 } })).toBe("square")
    expect(stripShape({ post: null })).toBe("wide")
  })
})

describe("disabling sources and sites", () => {
  const youtubeA = source(1, { name: "Artist A", siteName: "youtube.com", disabled: true, newItems: [item("a")], lastError: failed })
  const youtubeB = source(2, { name: "Artist B", siteName: "youtube.com", disabled: false, newItems: [item("b")] })
  const xC = source(3, { name: "Creator C", siteName: "x.com", disabled: false, lockedItems: [item("c")] })

  it("places disabled sites and individually disabled sources at the bottom while keeping site toggles independent", () => {
    const onlyAOff = arrangeSources([youtubeA, youtubeB, xC], { ...DEFAULT_WATCHED_ARRANGEMENT, group: "site" }, [])
    expect(onlyAOff.groups.map((g) => g.key)).toEqual(["site:x.com", "site:youtube.com", "disabled"])
    expect(ids(onlyAOff.groups[1].items)).toEqual([2])
    expect(ids(onlyAOff.groups[2].items)).toEqual([1])

    const ytOff = arrangeSources([youtubeA, youtubeB, xC], { ...DEFAULT_WATCHED_ARRANGEMENT, group: "site" }, ["youtube.com"])
    expect(ytOff.groups.map((g) => g.key)).toEqual(["site:x.com", "disabled-site:youtube.com"])
    expect(ids(ytOff.groups[1].items)).toEqual([1, 2])
    expect(sourceDisableStatus(youtubeA, ["youtube.com"])).toBe("both")
    expect(sourceDisableStatus(youtubeB, ["youtube.com"])).toBe("site")
    expect(sourceDisableStatus(youtubeA, [])).toBe("source")
    expect(sourceDisableStatus(xC, ["youtube.com"])).toBe("active")

    const ungrouped = arrangeSources([youtubeA, youtubeB, xC], { ...DEFAULT_WATCHED_ARRANGEMENT, group: "none" }, ["youtube.com"])
    expect(ungrouped.headings).toBe(true)
    expect(ungrouped.groups.map((g) => [g.key, ids(g.items)])).toEqual([
      ["others", [3]],
      ["disabled", [1, 2]],
    ])
    expect(watchedSites([youtubeB, xC, youtubeA])).toEqual(["x.com", "youtube.com"])
    expect(isSiteDisabled("YouTube.com", ["youtube.com"])).toBe(true)
    expect(siteKey(" Pixiv.net ")).toBe("pixiv.net")
  })

  it("excludes disabled sources and sites from allNewItems, allLockedItems, newCount, checkFoundItems, and default expansion", () => {
    expect(allNewItems([youtubeA, youtubeB], []).map((entry) => entry.video.videoId)).toEqual(["b"])
    expect(allNewItems([youtubeA, youtubeB], ["youtube.com"])).toEqual([])
    expect(allLockedItems([xC], ["x.com"])).toEqual([])
    expect(newCount([youtubeA, youtubeB], [])).toBe(1)
    expect(newCount([youtubeA, youtubeB], ["youtube.com"])).toBe(0)
    expect(checkFoundItems([source(2, { siteName: "youtube.com" })], [youtubeB], ["youtube.com"])).toBe(false)
    expect(isExpanded(youtubeB, new Map(), [])).toBe(true)
    expect(isExpanded(youtubeA, new Map(), [])).toBe(false)
    expect(isExpanded(youtubeB, new Map(), ["youtube.com"])).toBe(false)
    expect(isExpanded(youtubeB, new Map([[2, true]]), ["youtube.com"])).toBe(true)
    expect(isSourceEffectivelyDisabled(youtubeB, ["youtube.com"])).toBe(true)
  })
  it("pulls active pinned sources into a top Pinned group with precedence below Needs Attention and Disabled", () => {
    const pinnedFailed = source(1, { name: "Failed Pin", siteName: "instagram.com", pinned: true, lastError: failed })
    const pinnedX = source(2, {
      name: "X Likes",
      siteName: "x.com",
      pinned: true,
      newItems: [item("x1", { firstSeenAt: 100 * 86_400 })],
    })
    const pinnedPixiv = source(3, {
      name: "Pixiv Bookmarks",
      siteName: "pixiv.net",
      pinned: true,
      newItems: [
        item("p1", { firstSeenAt: 50 * 86_400 }),
        item("p2", { firstSeenAt: 200 * 86_400 }),
      ],
    })
    const pinnedDisabled = source(4, { name: "Disabled Pin", siteName: "x.com", pinned: true, disabled: true })
    const regularYt = source(5, { name: "YouTube Regular", siteName: "youtube.com", pinned: false })

    // Grouped by site: Needs Attention (-2) -> Pinned (-1, sorted by active Sort By) -> regular sites -> Disabled.
    const bySite = arrangeSources(
      [regularYt, pinnedDisabled, pinnedX, pinnedFailed, pinnedPixiv],
      { ...DEFAULT_WATCHED_ARRANGEMENT, group: "site", sort: "mostNew", descending: true },
      [],
    )
    expect(bySite.headings).toBe(true)
    expect(bySite.groups.map((g) => [g.key, g.rank, ids(g.items)])).toEqual([
      ["attention", -2, [1]],
      ["pinned", -1, [3, 2]],
      ["site:youtube.com", 0, [5]],
      ["disabled", 2, [4]],
    ])

    // Site-level disable moves a pinned source out of Pinned to Disabled site group without losing pinned flag.
    const siteOff = arrangeSources([pinnedX, regularYt], { ...DEFAULT_WATCHED_ARRANGEMENT, group: "site" }, ["x.com"])
    expect(siteOff.groups.map((g) => [g.key, ids(g.items)])).toEqual([
      ["site:youtube.com", [5]],
      ["disabled-site:x.com", [2]],
    ])

    // Ungrouped mode still surfaces Pinned heading above Other Sources, honoring Name ascending sort.
    const ungrouped = arrangeSources(
      [pinnedX, regularYt, pinnedPixiv],
      { ...DEFAULT_WATCHED_ARRANGEMENT, group: "none", sort: "name", descending: false },
      [],
    )
    expect(ungrouped.headings).toBe(true)
    expect(ungrouped.groups.map((g) => [g.key, ids(g.items)])).toEqual([
      ["pinned", [3, 2]],
      ["others", [5]],
    ])

    // All New Items remains purely chronological regardless of pinning.
    expect(allNewItems([pinnedX, pinnedPixiv], []).map((entry) => entry.video.videoId)).toEqual(["p2", "x1", "p1"])
  })
})

describe("Save In preview sample helpers", () => {
  it("orders unlocked items ahead of locked items while keeping relative order", () => {
    const unlocked1 = item("u1")
    const locked1 = { ...item("l1"), video: { ...item("l1").video, fanbox: { fee: 500, locked: true } } }
    const unlocked2 = item("u2")
    const ordered = orderedSampleVideos([locked1, unlocked1, unlocked2])
    expect(ordered.map((video) => video.videoId)).toEqual(["u1", "u2", "l1"])
  })

  it("formats sample attribution without repeating identical uploader and account", () => {
    expect(formatSampleItem("Voyager", "NASA", "nasa")).toBe("@nasa — Voyager")
    expect(formatSampleItem("Post", "Alice Display", "alice")).toBe("Alice Display (@alice) — Post")
    expect(formatSampleItem("Post", "Alice", null)).toBe("Alice — Post")
    expect(formatSampleItem("Post", null, "alice")).toBe("@alice — Post")
    expect(formatSampleItem("Post", null, null)).toBe("Post")
  })

  it("builds a two-line tooltip with folder path first and sample attribution second", () => {
    expect(formatWatchedPreviewTooltip("D:\\Downloads\\X Likes\\alice", "Post", "Alice Display", "alice")).toBe(
      "D:\\Downloads\\X Likes\\alice\nFrom Alice Display (@alice) — Post",
    )
    expect(formatWatchedPreviewTooltip("D:\\Downloads\\X Likes", "", null, null)).toBe("D:\\Downloads\\X Likes")
  })
})

describe("watched source URL + cookie source matching", () => {
  it("normalizes container IDs equivalently to the core", () => {
    expect(normalizeContainerId(null)).toBeNull()
    expect(normalizeContainerId(undefined)).toBeNull()
    expect(normalizeContainerId("   ")).toBeNull()
    expect(normalizeContainerId("firefox-default")).toBe("firefox-default")
    expect(normalizeContainerId(" firefox-container-02 ")).toBe("firefox-container-2")
    expect(normalizeContainerId("firefox-container-0")).toBeNull()
    expect(normalizeContainerId("invalid")).toBeNull()
  })

  it("matches by exact URL and normalized cookie source across browsers, profiles, and containers", () => {
    const sharedUrl = "https://x.com/i/history/likes"
    const defaultSource = source(1, { url: sharedUrl, cookieSource: null })
    const zenR18 = source(2, {
      url: sharedUrl,
      cookieSource: { browser: "zen", profile: "abc.Default (release)", container: "firefox-container-7" },
    })
    const chromeWork = source(3, {
      url: sharedUrl,
      cookieSource: { browser: "chrome", profile: "Profile 1" },
    })
    const sources = [defaultSource, zenR18, chromeWork]

    expect(findWatchedSource(sources, sharedUrl, null)?.id).toBe(1)
    expect(
      findWatchedSource(sources, sharedUrl, {
        browser: "zen",
        profile: "abc.Default (release)",
        container: "firefox-container-07",
      })?.id,
    ).toBe(2)
    expect(findWatchedSource(sources, sharedUrl, { browser: "chrome", profile: "Profile 1" })?.id).toBe(3)
    expect(findWatchedSource(sources, sharedUrl, { container: "firefox-container-9" })).toBeNull()
    expect(findWatchedSource(sources, sharedUrl, { browser: "zen", container: "firefox-default" })).toBeNull()
  })
})

describe("allNewUnfollowMenuItem", () => {
  it("builds a separated two-step danger menu item keyed per source", () => {
    let called = 0
    const first = allNewUnfollowMenuItem({ sourceId: 42, sourceName: "NASA on x.com" }, () => {
      called += 1
    })
    const second = allNewUnfollowMenuItem({ sourceId: 7, sourceName: "jawed" }, () => {})

    expect(first.label).toBe("Unfollow NASA on x.com")
    expect(first.confirmLabel).toBe("Click again to unfollow NASA on x.com")
    expect(first.confirmTarget).toBe("unfollow-source:42")
    expect(first.danger).toBe(true)
    expect(first.separatorBefore).toBe(true)
    expect(menuConfirmTarget(3, first)).toBe("3:unfollow-source:42")
    expect(menuConfirmTarget(3, second)).toBe("3:unfollow-source:7")

    const target = menuConfirmTarget(3, first)
    const arm = stepTwoStepConfirm(null, target, true)
    expect(arm.confirmed).toBe(false)
    expect(arm.next).toBe(target)
    const fire = stepTwoStepConfirm(arm.next, target, true)
    expect(fire.confirmed).toBe(true)
    expect(fire.next).toBeNull()
    first.onSelect()
    expect(called).toBe(1)
  })
})

describe("Feeds going back to Sources", () => {
  it("opens on Sources when All New Items is empty", () => {
    expect(emptyAllNewAction("allNew", 0, null)).toBe("sources")
    expect(emptyAllNewAction("allNew", 3, null)).toBe("stay")
    expect(emptyAllNewAction("sources", 0, null)).toBe("stay")
  })

  it("leaves Feeds once the last new item drains, and not while some are left", () => {
    expect(emptyAllNewAction("allNew", 0, 4)).toBe("leave")
    expect(emptyAllNewAction("allNew", 1, 4)).toBe("stay")
    expect(emptyAllNewAction("sources", 0, 4)).toBe("stay")
  })

  it("stays on All New Items opened by hand while it's empty", () => {
    expect(emptyAllNewAction("allNew", 0, 0)).toBe("stay")
  })
})

describe("Check All", () => {
  const youtubeA = source(1, { name: "Artist A", siteName: "youtube.com", disabled: true })
  const youtubeB = source(2, { name: "Artist B", siteName: "youtube.com" })
  const xC = source(3, { name: "Creator C", siteName: "x.com" })

  it("checks every enabled source in the order shown, whatever Only With New hides", () => {
    const arrangement = { ...DEFAULT_WATCHED_ARRANGEMENT, group: "site" as const, onlyWithNew: true }
    expect(ids(checkAllSources([youtubeA, youtubeB, xC], arrangement))).toEqual([3, 2])
    expect(ids(checkAllSources([youtubeA, youtubeB, xC], arrangement, ["x.com"]))).toEqual([2])
  })

  it("has nothing to start while every source checks, or none is left", () => {
    expect(checkAllIdle([])).toBe(true)
    expect(checkAllIdle([{ ...xC, checking: true }])).toBe(true)
    expect(checkAllIdle([{ ...xC, checking: true }, youtubeB])).toBe(false)
  })
})
