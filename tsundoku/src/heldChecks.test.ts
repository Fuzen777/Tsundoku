import { beforeEach, describe, expect, it } from "vitest"
import type { WatchedItem } from "./bindings/WatchedItem"
import type { WatchedSource } from "./bindings/WatchedSource"
import { holdBack, presentWatched, releaseHold, resetHeldChecks, setHoldEnabled, stepHold } from "./heldChecks"

const item = (videoId: string) => ({ video: { site: "site", videoId } }) as WatchedItem

function source(id: number, checking: boolean, lists: Partial<Record<"newItems" | "skippedItems" | "lockedItems", string[]>> = {}) {
  return {
    id,
    checking,
    newItems: (lists.newItems ?? []).map(item),
    skippedItems: (lists.skippedItems ?? []).map(item),
    lockedItems: (lists.lockedItems ?? []).map(item),
  } as WatchedSource
}

const newOf = (sources: readonly WatchedSource[]) => sources.map((each) => each.newItems.map(({ video }) => video.videoId))

describe("presentWatched", () => {
  beforeEach(() => {
    resetHeldChecks()
  })

  it("keeps earlier items and adds what every source found together once the check ends", () => {
    presentWatched([source(1, false, { newItems: ["old"] }), source(2, false)])
    expect(newOf(presentWatched([source(1, true, { newItems: ["old"] }), source(2, true)]))).toEqual([["old"], []])
    expect(newOf(presentWatched([source(1, false, { newItems: ["a", "old"] }), source(2, true)]))).toEqual([["old"], []])
    expect(newOf(presentWatched([source(1, false, { newItems: ["a", "old"] }), source(2, false, { newItems: ["b"] })]))).toEqual([
      ["a", "old"],
      ["b"],
    ])
  })

  it("holds back an item found in the very change that starts the check", () => {
    presentWatched([source(1, false), source(2, false)])
    expect(newOf(presentWatched([source(1, false, { newItems: ["a"] }), source(2, true)]))).toEqual([[], []])
  })

  it("shows what's found so far when asked, until the next check", () => {
    presentWatched([source(1, true), source(2, true)])
    presentWatched([source(1, false, { newItems: ["a"] }), source(2, true)])
    expect(newOf(releaseHold() ?? [])).toEqual([["a"], []])
    expect(newOf(presentWatched([source(1, false, { newItems: ["a", "b"] }), source(2, true)]))).toEqual([["a", "b"], []])
    presentWatched([source(1, false, { newItems: ["a", "b"] }), source(2, false)])
    presentWatched([source(1, true, { newItems: ["a", "b"] }), source(2, false)])
    expect(newOf(presentWatched([source(1, true, { newItems: ["a", "b", "c"] }), source(2, false)]))).toEqual([["a", "b"], []])
  })

  it("follows the setting during a check, and holds nothing with it off", () => {
    presentWatched([source(1, true)])
    presentWatched([source(1, true, { newItems: ["a"] })])
    expect(newOf(setHoldEnabled(false) ?? [])).toEqual([["a"]])
    expect(newOf(setHoldEnabled(true) ?? [])).toEqual([[]])
    expect(setHoldEnabled(true)).toBeNull()
  })
})

describe("stepHold and holdBack", () => {
  it("lets a skipped item come back by hand, and holds a locked one a check unlocked", () => {
    const before = [source(1, true, { skippedItems: ["skipped"], lockedItems: ["locked"] })]
    const hold = stepHold(null, null, before)
    const after = [source(1, true, { newItems: ["skipped", "locked"] })]
    const shown = holdBack(after, hold)
    expect(newOf(shown.sources)).toEqual([["skipped"]])
    expect([...shown.heldIds]).toEqual([1])
  })

  it("shows what a source followed during the check came with", () => {
    const hold = stepHold(null, null, [source(1, true)])
    const after = [source(1, true), source(2, false, { newItems: ["a"] })]
    expect(newOf(holdBack(after, stepHold(hold, null, after)).sources)).toEqual([[], ["a"]])
  })
})
