import { describe, expect, it } from "vitest"
import { EDGE_PROGRESS_TRACK, progressBarTrackClasses } from "./progressBar"

describe("progressBarTrackClasses", () => {
  it("uses edge-hugging height variable and matches host container corner rounding", () => {
    expect(EDGE_PROGRESS_TRACK).toContain("absolute inset-x-0 bottom-0")
    expect(EDGE_PROGRESS_TRACK).toContain("h-[var(--progress-bar-height,4px)]")

    expect(progressBarTrackClasses()).toBe(`${EDGE_PROGRESS_TRACK} rounded-b-[7px]`)
    expect(progressBarTrackClasses("card", false)).toBe(`${EDGE_PROGRESS_TRACK} rounded-b-[7px]`)
    expect(progressBarTrackClasses("tile", false)).toBe(`${EDGE_PROGRESS_TRACK} rounded-b-[6px]`)
    expect(progressBarTrackClasses("none", false)).toBe(EDGE_PROGRESS_TRACK)
    expect(progressBarTrackClasses("card", true)).toBe(EDGE_PROGRESS_TRACK)
  })
})
