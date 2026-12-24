import { describe, expect, it } from "vitest"
import type { WatchedSource } from "./bindings/WatchedSource"
import { arrivalView, hasNewIds, NO_FEEDS_WAVE, stepFeedsWave } from "./arrivalSwitch"

const ON = { switchWhenItemsArrive: true, switchToFeedsWhenFound: true }

function source(id: number, checking: boolean, newItems: string[] = []): WatchedSource {
  return {
    id,
    siteName: "youtube.com",
    disabled: false,
    checking,
    newItems: newItems.map((key) => ({ video: { siteName: "youtube.com", videoId: key }, url: key })),
  } as unknown as WatchedSource
}

describe("turning to where items arrive", () => {
  it("never takes the lists' first look for an arrival", () => {
    expect(hasNewIds(null, [{ id: 1 }])).toBe(false)
    expect(hasNewIds(new Set([1]), [{ id: 1 }])).toBe(false)
    expect(hasNewIds(new Set([1]), [{ id: 1 }, { id: 2 }])).toBe(true)
    expect(hasNewIds(new Set([1, 2]), [{ id: 2 }]), "a removal").toBe(false)
  })

  it("turns only while the window isn't focused, and while it's on", () => {
    expect(arrivalView({ torrents: true }, ON, false)).toBe("torrents")
    expect(arrivalView({ torrents: true }, ON, true)).toBeNull()
    expect(arrivalView({ torrents: true }, { ...ON, switchWhenItemsArrive: false }, false)).toBeNull()
  })

  it("prefers Downloads, where a link started at once ends up", () => {
    expect(arrivalView({ pending: true, queue: true }, ON, false)).toBe("queue")
    expect(arrivalView({ pending: true }, ON, false)).toBe("pending")
  })

  it("turns to Feeds only when its own toggle is on too", () => {
    expect(arrivalView({ feedsFound: true }, ON, false)).toBe("watched")
    expect(arrivalView({ feedsFound: true }, { ...ON, switchToFeedsWhenFound: false }, false)).toBeNull()
  })
})

describe("a Feeds check", () => {
  it("counts as found once the whole check ends, not after its first source", () => {
    const idle = [source(1, false), source(2, false)]
    let step = stepFeedsWave(NO_FEEDS_WAVE, null, idle, [])
    expect(step.endedWithItems).toBe(false)
    const started = [source(1, true), source(2, true)]
    step = stepFeedsWave(step.wave, idle, started, [])
    const firstDone = [source(1, false, ["a"]), source(2, true)]
    step = stepFeedsWave(step.wave, started, firstDone, [])
    expect(step.endedWithItems).toBe(false)
    expect(step.wave).toEqual({ checking: true, found: true })
    const allDone = [source(1, false, ["a"]), source(2, false)]
    step = stepFeedsWave(step.wave, firstDone, allDone, [])
    expect(step.endedWithItems).toBe(true)
    expect(step.wave).toEqual(NO_FEEDS_WAVE)
  })

  it("stays put when a check finds nothing, or only on a disabled site", () => {
    const started = [source(1, true)]
    let step = stepFeedsWave(NO_FEEDS_WAVE, [source(1, false)], started, [])
    step = stepFeedsWave(step.wave, started, [source(1, false)], [])
    expect(step.endedWithItems).toBe(false)
    step = stepFeedsWave(NO_FEEDS_WAVE, started, [source(1, false, ["a"])], ["youtube.com"])
    expect(step.endedWithItems).toBe(false)
  })
})
