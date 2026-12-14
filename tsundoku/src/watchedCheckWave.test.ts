import { beforeEach, describe, expect, it } from "vitest"
import { advanceCheckWave, describeCheckWave, resetCheckWaveForTest } from "./watchedCheckWave"

function source(id: number, name: string, checking: boolean, customName: string | null = null) {
  return { id, name, customName, checking }
}

describe("watchedCheckWave", () => {
  beforeEach(() => {
    resetCheckWaveForTest()
  })

  it("tracks single-source check waves using customName over site name", () => {
    const sources = [source(1, "site_handle", true, "ArtistName"), source(2, "Other", false)]
    const wave = advanceCheckWave(new Set(), sources)
    expect([...wave]).toEqual([1])
    expect(describeCheckWave(wave, sources)).toEqual({
      total: 1,
      remaining: 1,
      current: 1,
      label: "Checking ArtistName…",
      tabTooltip: "Feeds — Checking ArtistName…",
      tooltip: "Checking ArtistName…",
    })
  })

  it("progresses monotonically through multi-source waves, handles mid-wave additions, and resets when idle", () => {
    const step1 = [source(1, "A", true), source(2, "B", true), source(3, "C", true)]
    let wave = advanceCheckWave(new Set(), step1)
    expect(describeCheckWave(wave, step1)).toMatchObject({
      total: 3,
      remaining: 3,
      current: 1,
      label: "Checking 1 of 3…",
      tabTooltip: "Feeds — Checking 1 of 3…",
    })

    // First source finishes; mid-wave enqueue adds source 4 without moving completed backward.
    const step2 = [source(1, "A", false), source(2, "B", true), source(3, "C", true), source(4, "D", true)]
    wave = advanceCheckWave(wave, step2)
    expect(wave.size).toBe(4)
    expect(describeCheckWave(wave, step2)).toMatchObject({
      total: 4,
      remaining: 3,
      current: 2,
      label: "Checking 2 of 4…",
    })

    // Last remaining source in a multi-source wave still displays N of M (4 of 4).
    const step3 = [source(1, "A", false), source(2, "B", false), source(3, "C", false), source(4, "D", true)]
    expect(describeCheckWave(wave, step3)).toMatchObject({
      total: 4,
      remaining: 1,
      current: 4,
      label: "Checking 4 of 4…",
      tooltip: "Checking D…",
    })

    // Once all finish, wave clears and describeCheckWave returns null.
    const idle = [source(1, "A", false), source(2, "B", false), source(3, "C", false), source(4, "D", false)]
    wave = advanceCheckWave(wave, idle)
    expect(wave.size).toBe(0)
    expect(describeCheckWave(wave, idle)).toBeNull()
  })

  it("caps multi-source header tooltip list at 8 remaining names with overflow count", () => {
    const many = Array.from({ length: 11 }, (_, index) => source(index + 1, `Creator ${index + 1}`, true))
    const wave = advanceCheckWave(new Set(), many)
    const summary = describeCheckWave(wave, many)
    expect(summary?.tooltip).toBe(
      [
        "Checking 11 sources:",
        "Creator 1",
        "Creator 2",
        "Creator 3",
        "Creator 4",
        "Creator 5",
        "Creator 6",
        "Creator 7",
        "Creator 8",
        "and 3 more",
      ].join("\n"),
    )
  })
})
