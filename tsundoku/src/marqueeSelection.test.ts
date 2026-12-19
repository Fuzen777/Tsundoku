import { describe, expect, it } from "vitest"
import {
  computeRangeKeys,
  edgeScrollDelta,
  isInteractiveTarget,
  pickFirstTouchedKey,
  rectFromPoints,
  rectsIntersect,
  resolveSweepTarget,
  type Rect,
} from "./marqueeSelection"

describe("marqueeSelection pure helpers", () => {
  it("normalizes rectangles and checks intersections", () => {
    const a = rectFromPoints(100, 120, 40, 20)
    expect(a).toEqual({ left: 40, top: 20, right: 100, bottom: 120 })
    expect(rectsIntersect(a, { left: 90, top: 10, right: 130, bottom: 50 })).toBe(true)
    expect(rectsIntersect(a, { left: 100, top: 10, right: 130, bottom: 50 })).toBe(false)
    expect(rectsIntersect(a, { left: 0, top: 0, right: 30, bottom: 30 })).toBe(false)
  })

  it("computes Shift-click ranges in either direction and skips disabled items", () => {
    const ordered = ["a", "b", "c", "d", "e"]
    const isDisabled = (key: string) => key === "c"

    expect(computeRangeKeys(ordered, "b", "e", isDisabled)).toEqual(["b", "d", "e"])
    expect(computeRangeKeys(ordered, "e", "a", isDisabled)).toEqual(["a", "b", "d", "e"])
    expect(computeRangeKeys(ordered, "missing", "d", isDisabled)).toEqual(["d"])
    expect(computeRangeKeys(ordered, "b", "c", isDisabled)).toEqual([])
  })

  it("picks the item under the drag origin first, else the closest touched item", () => {
    const rects = new Map<string, Rect>([
      ["1", { left: 10, top: 10, right: 90, bottom: 50 }],
      ["2", { left: 100, top: 10, right: 180, bottom: 50 }],
    ])
    expect(pickFirstTouchedKey({ x: 50, y: 30 }, ["2", "1"], rects)).toBe("1")
    expect(pickFirstTouchedKey({ x: 96, y: 30 }, ["1", "2"], rects)).toBe("2")
    expect(pickFirstTouchedKey({ x: 0, y: 0 }, [], rects)).toBeNull()
  })

  it("locks sweep target opposite the first touched item for smart select/deselect", () => {
    const selected = new Set(["a"])
    const isSelected = (k: string) => selected.has(k)

    expect(resolveSweepTarget(null, null, isSelected)).toBeNull()
    expect(resolveSweepTarget("b", null, isSelected)).toBe(true)
    expect(resolveSweepTarget("a", null, isSelected)).toBe(false)
    // Once locked, later items preserve that decision for the entire drag.
    expect(resolveSweepTarget("a", true, isSelected)).toBe(true)
    expect(resolveSweepTarget("b", false, isSelected)).toBe(false)
  })

  it("calculates edge auto-scroll deltas smoothly near top and bottom bounds", () => {
    expect(edgeScrollDelta(100, 100, 500)).toBeLessThan(0)
    expect(edgeScrollDelta(300, 100, 500)).toBe(0)
    expect(edgeScrollDelta(499, 100, 500)).toBeGreaterThan(0)
    expect(edgeScrollDelta(100, 100, 100)).toBe(0)
  })

  it("treats real interactive controls as drag exclusions while allowing labels", () => {
    const buttonEl = { closest: (sel: string) => (sel.includes("button") ? {} : null) }
    const ignoredEl = { closest: (sel: string) => (sel.includes("[data-marquee-ignore]") ? {} : null) }
    const labelEl = { closest: () => null }
    expect(isInteractiveTarget(buttonEl as unknown as EventTarget)).toBe(true)
    expect(isInteractiveTarget(ignoredEl as unknown as EventTarget)).toBe(true)
    expect(isInteractiveTarget(labelEl as unknown as EventTarget)).toBe(false)
    expect(isInteractiveTarget(null)).toBe(false)
  })
})
