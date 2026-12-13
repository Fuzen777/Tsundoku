import { describe, expect, it } from "vitest"
import type { ItemKey } from "./bindings/ItemKey"
import type { WatchedItem } from "./bindings/WatchedItem"
import { itemKey } from "./listingPicker"
import type { ManualBucket, OverrideDelta } from "./pickerTabs"
import {
  bucketToPicked,
  mergeWatchedOverrides,
  mergeWatchedPicked,
  overridesFromWatchedItems,
  pickedKeysFromWatchedItems,
  pruneSettledOverrides,
  pruneSettledPicked,
  tickChangesFromDeltas,
} from "./watchedTicks"

function watchedItem(videoId: string, picked: boolean | null = null): WatchedItem {
  return {
    video: {
      site: "youtube",
      siteName: "youtube.com",
      videoId,
      url: `https://www.youtube.com/watch?v=${videoId}`,
      title: `Title ${videoId}`,
      uploader: null,
      durationSeconds: null,
      uploadDate: null,
      thumbnailUrl: null,
      bestHeight: null,
      post: null,
      files: null,
    },
    approximateDate: null,
    firstSeenAt: 0,
    lastDownload: null,
    inQueue: false,
    picked,
  }
}

describe("overridesFromWatchedItems & bucketToPicked", () => {
  it("extracts only explicit true/false overrides and ignores null defaults", () => {
    const items = [watchedItem("a", true), watchedItem("b", false), watchedItem("c", null)]
    const overrides = overridesFromWatchedItems(items)
    expect([...overrides.entries()]).toEqual([
      [itemKey(items[0]), "selected"],
      [itemKey(items[1]), "discarded"],
    ])
    expect(bucketToPicked("selected")).toBe(true)
    expect(bucketToPicked("discarded")).toBe(false)
    expect(bucketToPicked(null)).toBeNull()
    expect(bucketToPicked(undefined)).toBeNull()
  })
})

describe("mergeWatchedOverrides & pruneSettledOverrides", () => {
  it("overlays pending additions, overwrites, and reverts-to-null over saved overrides", () => {
    const saved = new Map<string, ManualBucket>([
      ["youtube:a", "selected"],
      ["youtube:b", "discarded"],
    ])
    const pending = new Map<string, ManualBucket | null>([
      ["youtube:a", null],
      ["youtube:c", "selected"],
    ])
    expect([...mergeWatchedOverrides(saved, pending).entries()]).toEqual([
      ["youtube:b", "discarded"],
      ["youtube:c", "selected"],
    ])
  })

  it("prunes only keys whose saved state matches the pending target and preserves reference when none settled", () => {
    const saved = new Map<string, ManualBucket>([
      ["youtube:a", "selected"],
      ["youtube:b", "discarded"],
    ])
    const unsettled = new Map<string, ManualBucket | null>([
      ["youtube:a", null],
      ["youtube:c", "selected"],
    ])
    expect(pruneSettledOverrides(saved, unsettled)).toBe(unsettled)

    const partial = new Map<string, ManualBucket | null>([
      ["youtube:a", "selected"],
      ["youtube:c", "selected"],
    ])
    const pruned = pruneSettledOverrides(saved, partial)
    expect([...pruned.entries()]).toEqual([["youtube:c", "selected"]])
  })
})

describe("tickChangesFromDeltas", () => {
  it("maps apply and undo directions accurately including returning to Unreviewed (null)", () => {
    const keyMap = new Map<string, ItemKey>([
      ["youtube:a", { site: "youtube", videoId: "a" }],
      ["youtube:b", { site: "youtube", videoId: "b" }],
    ])
    const deltas: OverrideDelta[] = [
      { key: "youtube:a", previous: undefined, next: "selected" },
      { key: "youtube:b", previous: "discarded", next: "selected" },
    ]
    expect(tickChangesFromDeltas(deltas, keyMap, "apply")).toEqual([
      { key: { site: "youtube", videoId: "a" }, picked: true },
      { key: { site: "youtube", videoId: "b" }, picked: true },
    ])
    expect(tickChangesFromDeltas(deltas, keyMap, "undo")).toEqual([
      { key: { site: "youtube", videoId: "a" }, picked: null },
      { key: { site: "youtube", videoId: "b" }, picked: false },
    ])
  })
})

describe("pickedKeysFromWatchedItems, mergeWatchedPicked, and pruneSettledPicked", () => {
  it("builds opt-in set from picked === true and merges/prunes per-key pending toggles", () => {
    const a = watchedItem("a", true)
    const b = watchedItem("b", null)
    const saved = pickedKeysFromWatchedItems([a, b])
    expect([...saved]).toEqual([itemKey(a)])

    const pending = new Map<string, boolean>([
      [itemKey(a), false],
      [itemKey(b), true],
    ])
    expect([...mergeWatchedPicked(saved, pending)]).toEqual([itemKey(b)])
    expect(pruneSettledPicked(saved, pending)).toBe(pending)

    const updatedSaved = new Set([itemKey(b)])
    expect(pruneSettledPicked(updatedSaved, pending).size).toBe(0)
  })
})
