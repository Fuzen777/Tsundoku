import { describe, expect, it } from "vitest"
import type { PastDownload } from "./bindings/PastDownload"
import type { WatchedItem } from "./bindings/WatchedItem"
import { itemKey } from "./listingPicker"
import {
  EMPTY_OVERRIDES,
  itemBucket,
  itemStartsUnreviewed,
  resolveActiveTab,
  splitByTabs,
  tabSelectAllState,
  undoneTabTicks,
  unseenUnreviewed,
  watchedSkipTargets,
  withTabTicks,
} from "./pickerTabs"

function watchedItem(
  videoId: string,
  options: {
    post?: boolean
    downloaded?: boolean
    inQueue?: boolean
    locked?: boolean
  } = {},
): WatchedItem {
  const downloaded: PastDownload | null = options.downloaded
    ? {
        id: 1,
        preset: "Best Video",
        filePath: "D:\\Videos\\a.mkv",
        fileSize: null,
        format: null,
        downloadedAt: 0,
        fileExists: true,
        fileCount: 1,
      }
    : null
  return {
    video: {
      site: options.locked ? "fanbox" : options.post ? "instagram" : "youtube",
      siteName: options.locked ? "fanbox.cc" : options.post ? "instagram.com" : "youtube.com",
      videoId,
      url: `https://example.com/${videoId}`,
      title: `Title ${videoId}`,
      uploader: null,
      durationSeconds: null,
      uploadDate: null,
      thumbnailUrl: null,
      bestHeight: null,
      post: options.post ? { images: 2, videos: 0, others: 0 } : null,
      files: null,
      ...(options.locked ? { fanbox: { fee: 500, locked: true } } : {}),
    },
    approximateDate: null,
    firstSeenAt: 0,
    lastDownload: downloaded,
    inQueue: options.inQueue ?? false,
    picked: null,
  }
}

const ids = (list: readonly WatchedItem[]) => list.map((entry) => entry.video.videoId)

describe("itemStartsUnreviewed", () => {
  const fresh = watchedItem("fresh")
  const downloaded = watchedItem("downloaded", { downloaded: true })
  const queued = watchedItem("queued", { inQueue: true })
  const locked = watchedItem("locked", { locked: true })

  it("follows source override, else Settings fallback, else unticked", () => {
    expect(itemStartsUnreviewed(fresh, { newItemsStart: "unticked" }, "ticked")).toBe(true)
    expect(itemStartsUnreviewed(fresh, { newItemsStart: "ticked" }, "unticked")).toBe(false)
    expect(itemStartsUnreviewed(fresh, { newItemsStart: null }, "unticked")).toBe(true)
    expect(itemStartsUnreviewed(fresh, { newItemsStart: null }, "ticked")).toBe(false)
    expect(itemStartsUnreviewed(fresh, { newItemsStart: null }, undefined)).toBe(true)
  })

  it("excludes downloaded, queued, and locked items from Unreviewed", () => {
    expect(itemStartsUnreviewed(downloaded, { newItemsStart: "unticked" }, "unticked")).toBe(false)
    expect(itemStartsUnreviewed(queued, { newItemsStart: "unticked" }, "unticked")).toBe(false)
    expect(itemStartsUnreviewed(locked, { newItemsStart: "unticked" }, "unticked")).toBe(false)
  })
})

describe("splitByTabs and itemBucket", () => {
  const ticked = watchedItem("ticked")
  const unticked = watchedItem("unticked")
  const downloaded = watchedItem("downloaded", { downloaded: true })
  const queued = watchedItem("queued", { inQueue: true })
  const locked = watchedItem("locked", { locked: true })
  const unreviewedIds = new Set([itemKey(unticked)])
  const startsUnreviewed = (entry: WatchedItem) => unreviewedIds.has(itemKey(entry))

  it("splits mixed items across Selected, Unreviewed, and Discarded", () => {
    const split = splitByTabs([ticked, unticked, downloaded, queued, locked], EMPTY_OVERRIDES.overrides, startsUnreviewed)
    expect(ids(split.selected)).toEqual(["ticked"])
    expect(ids(split.unreviewed)).toEqual(["unticked"])
    expect(ids(split.discarded)).toEqual(["downloaded", "queued", "locked"])
  })

  it("moves ticked Unreviewed/Discarded items to Selected and unticked Selected items to Discarded", () => {
    let state = withTabTicks(EMPTY_OVERRIDES, [unticked], "selected", startsUnreviewed)
    expect(itemBucket(unticked, state.overrides, startsUnreviewed)).toBe("selected")

    // Unticking a Selected item always moves it to Discarded, even if it started unreviewed.
    state = withTabTicks(state, [unticked], "discarded", startsUnreviewed)
    expect(itemBucket(unticked, state.overrides, startsUnreviewed)).toBe("discarded")

    // Ticking a Discarded item moves it back to Selected.
    state = withTabTicks(state, [downloaded], "selected", startsUnreviewed)
    expect(itemBucket(downloaded, state.overrides, startsUnreviewed)).toBe("selected")

    // Queued and locked items stay in Discarded.
    const untouched = withTabTicks(state, [queued, locked], "selected", startsUnreviewed)
    expect(untouched).toBe(state)
    expect(itemBucket(queued, untouched.overrides, startsUnreviewed)).toBe("discarded")
    expect(itemBucket(locked, untouched.overrides, startsUnreviewed)).toBe("discarded")
  })
})

describe("withTabTicks and undoneTabTicks", () => {
  const a = watchedItem("a")
  const b = watchedItem("b")
  const c = watchedItem("c")
  const downloaded = watchedItem("downloaded", { downloaded: true })
  const unreviewedKeys = new Set([itemKey(b), itemKey(c)])
  const startsUnreviewed = (entry: WatchedItem) => unreviewedKeys.has(itemKey(entry))

  it("tracks multi-step single and batch changes and restores exact prior buckets including Unreviewed", () => {
    expect(undoneTabTicks(EMPTY_OVERRIDES)).toBe(EMPTY_OVERRIDES)

    // 1. Tick b from Unreviewed -> Selected.
    const step1 = withTabTicks(EMPTY_OVERRIDES, [b], "selected", startsUnreviewed)
    expect(step1.undo[0]?.ticked).toEqual([itemKey(b)])
    expect(step1.undo[0]?.unticked).toEqual([])
    expect(itemBucket(b, step1.overrides, startsUnreviewed)).toBe("selected")

    // 2. Deselect All in Selected (a, b) -> Discarded.
    const step2 = withTabTicks(step1, [a, b], "discarded", startsUnreviewed)
    expect(step2.undo[1]?.unticked).toEqual([itemKey(a), itemKey(b)])
    expect(itemBucket(a, step2.overrides, startsUnreviewed)).toBe("discarded")
    expect(itemBucket(b, step2.overrides, startsUnreviewed)).toBe("discarded")

    // 3. Select All in Unreviewed (c) and tick downloaded from Discarded.
    const step3 = withTabTicks(step2, [c, downloaded], "selected", startsUnreviewed)
    expect(itemBucket(c, step3.overrides, startsUnreviewed)).toBe("selected")
    expect(itemBucket(downloaded, step3.overrides, startsUnreviewed)).toBe("selected")

    // Undo step 3 -> c returns to Unreviewed, downloaded returns to Discarded.
    const back2 = undoneTabTicks(step3)
    expect(itemBucket(c, back2.overrides, startsUnreviewed)).toBe("unreviewed")
    expect(itemBucket(downloaded, back2.overrides, startsUnreviewed)).toBe("discarded")

    // Undo step 2 -> a and b return to Selected.
    const back1 = undoneTabTicks(back2)
    expect(itemBucket(a, back1.overrides, startsUnreviewed)).toBe("selected")
    expect(itemBucket(b, back1.overrides, startsUnreviewed)).toBe("selected")

    // Undo step 1 -> b returns to Unreviewed.
    const back0 = undoneTabTicks(back1)
    expect(itemBucket(b, back0.overrides, startsUnreviewed)).toBe("unreviewed")
    expect(back0.overrides.size).toBe(0)
    expect(back0.undo).toEqual([])
  })

  it("returns the same reference when no item changes bucket", () => {
    const same = withTabTicks(EMPTY_OVERRIDES, [a], "selected", startsUnreviewed)
    expect(same).toBe(EMPTY_OVERRIDES)
  })
})

describe("tabSelectAllState", () => {
  const a = watchedItem("a")
  const b = watchedItem("b")
  const queued = watchedItem("queued", { inQueue: true })
  const locked = watchedItem("locked", { locked: true })

  it("computes checked, indeterminate, and selectable for Selected, Unreviewed, Discarded, and plain lists", () => {
    // Selected tab (all items selected)
    expect(tabSelectAllState([a, b], () => true)).toEqual({
      selectable: [a, b],
      pickedCount: 2,
      allSelected: true,
      indeterminate: false,
    })
    // Unreviewed tab (none selected)
    expect(tabSelectAllState([a, b], () => false)).toEqual({
      selectable: [a, b],
      pickedCount: 0,
      allSelected: false,
      indeterminate: false,
    })
    // Discarded tab with only queued item (disabled)
    expect(tabSelectAllState([queued], () => false)).toEqual({
      selectable: [],
      pickedCount: 0,
      allSelected: false,
      indeterminate: false,
    })
    // Locked list with allowLocked=true and partial selection
    const picked = new Set([itemKey(locked)])
    expect(tabSelectAllState([locked, a, queued], (entry) => picked.has(itemKey(entry)), true)).toEqual({
      selectable: [locked, a],
      pickedCount: 1,
      allSelected: false,
      indeterminate: true,
    })
  })
})

describe("resolveActiveTab", () => {
  it("starts on Selected when it has items or nothing is selected, Unreviewed when Selected is empty, and never auto-switches to Requires Subscription", () => {
    expect(
      resolveActiveTab(null, { selectedCount: 2, showUnreviewed: true, unreviewedCount: 3, hasLocked: true }),
    ).toBe("selected")
    expect(
      resolveActiveTab(null, { selectedCount: 0, showUnreviewed: true, unreviewedCount: 3, hasLocked: true }),
    ).toBe("unreviewed")
    expect(
      resolveActiveTab(null, { selectedCount: 0, showUnreviewed: false, unreviewedCount: 0, hasLocked: true }),
    ).toBe("selected")
    expect(
      resolveActiveTab(null, { selectedCount: 0, showUnreviewed: false, unreviewedCount: 0, hasLocked: false }),
    ).toBe("selected")
  })

  it("keeps explicit user choice (including Unreviewed (0) and Requires Subscription) and falls back cleanly if a tab disappears", () => {
    expect(
      resolveActiveTab("unreviewed", {
        selectedCount: 2,
        showUnreviewed: true,
        unreviewedCount: 0,
        hasLocked: false,
      }),
    ).toBe("unreviewed")
    expect(
      resolveActiveTab("unreviewed", {
        selectedCount: 1,
        showUnreviewed: false,
        unreviewedCount: 0,
        hasLocked: false,
      }),
    ).toBe("selected")
    expect(
      resolveActiveTab("locked", {
        selectedCount: 0,
        showUnreviewed: false,
        unreviewedCount: 0,
        hasLocked: true,
      }),
    ).toBe("locked")
    expect(
      resolveActiveTab("locked", {
        selectedCount: 0,
        showUnreviewed: true,
        unreviewedCount: 2,
        hasLocked: false,
      }),
    ).toBe("unreviewed")
  })
})

describe("unseenUnreviewed", () => {
  const a = watchedItem("a")
  const b = watchedItem("b")

  it("reports unseen unreviewed items until the Unreviewed tab has been viewed, and catches newly arriving ones", () => {
    const seen = new Set<string>()
    expect(ids(unseenUnreviewed([a], seen, false))).toEqual(["a"])
    expect(unseenUnreviewed([a], seen, true)).toEqual([])
    seen.add(itemKey(a))
    expect(unseenUnreviewed([a], seen, false)).toEqual([])
    expect(ids(unseenUnreviewed([a, b], seen, false))).toEqual(["b"])
  })
})

describe("watchedSkipTargets", () => {
  const video = watchedItem("video")
  const post = watchedItem("post", { post: true })
  const downloadedVideo = watchedItem("done-video", { downloaded: true })

  it("includes downloaded items hidden by Hide Downloaded in the active type while excluding picked items and hidden types", () => {
    const targets = watchedSkipTargets([video, downloadedVideo], [video])
    expect(ids(targets)).toEqual(["done-video"])
    expect(watchedSkipTargets([post], [])).toEqual([post])
  })
})

describe("tabSelectAllState exclusions", () => {
  it("excludes specified keys from Select All while keeping other items selectable", () => {
    const ok = watchedItem("ok")
    const banned = watchedItem("banned")
    const excluded = new Set([itemKey(banned)])
    const state = tabSelectAllState([ok, banned], (entry) => entry.video.videoId === "ok", false, excluded)
    expect(ids(state.selectable)).toEqual(["ok"])
    expect(state.pickedCount).toBe(1)
    expect(state.allSelected).toBe(true)
    expect(state.indeterminate).toBe(false)
  })
})
