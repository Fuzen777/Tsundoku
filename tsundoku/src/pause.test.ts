import { describe, expect, it } from "vitest"
import type { Paused } from "./bindings/Paused"
import { canTryNow, describeHold, holdEnd } from "./holds"
import { anyPaused, NOTHING_PAUSED, pauseButtonLabel, pauseChoices, shownParts } from "./pause"
import { strings } from "./strings"

const text = strings.pauseButton
const EVERYTHING: Paused = { downloads: true, torrents: true, seeding: true, clipboard: true, watched: true }

describe("the title bar's Pause button", () => {
  it("offers the clipboard watcher and scheduled checks only while enabled or still paused", () => {
    expect(shownParts(NOTHING_PAUSED, false)).toEqual(["downloads", "torrents", "seeding"])
    expect(shownParts(NOTHING_PAUSED, true)).toEqual(["downloads", "torrents", "seeding", "clipboard"])
    expect(shownParts(NOTHING_PAUSED, true, true)).toEqual(["downloads", "torrents", "seeding", "clipboard", "watched"])
    expect(shownParts({ ...NOTHING_PAUSED, clipboard: true }, false)).toContain("clipboard")
    expect(shownParts({ ...NOTHING_PAUSED, watched: true }, false, false)).toContain("watched")
  })

  it("says a click pauses everything, or resumes everything and what's paused", () => {
    expect(pauseButtonLabel(NOTHING_PAUSED, true, true)).toBe("Pause Everything\nRight-Click to Choose What")
    expect(pauseButtonLabel({ ...NOTHING_PAUSED, seeding: true, downloads: true }, true)).toBe(
      "Resume Everything\nPaused: Downloads and Seeding\nRight-Click to Choose What",
    )
    expect(pauseButtonLabel(EVERYTHING, true, true)).toBe(
      "Resume Everything\nPaused: Downloads, Torrent Downloads, Seeding, Watching the Clipboard and Scheduled Checks\nRight-Click to Choose What",
    )
    expect(anyPaused(NOTHING_PAUSED)).toBe(false)
    expect(anyPaused({ ...NOTHING_PAUSED, clipboard: true })).toBe(true)
    expect(anyPaused({ ...NOTHING_PAUSED, watched: true })).toBe(true)
  })

  it("lets the right-click menu pause or resume everything or each part", () => {
    const nothing = pauseChoices(NOTHING_PAUSED, false)
    expect(nothing.map((choice) => choice.label)).toEqual([
      "Pause Everything",
      "Pause Downloads",
      "Pause Torrent Downloads",
      "Pause Seeding",
    ])
    expect(nothing[0].paused).toEqual({
      downloads: true,
      torrents: true,
      seeding: true,
      clipboard: false,
      watched: false,
    })
    expect(nothing[2].paused).toEqual({ ...NOTHING_PAUSED, torrents: true })

    const some = pauseChoices({ ...NOTHING_PAUSED, seeding: true }, true, true)
    expect(some.map((choice) => choice.label)).toEqual([
      text.pauseEverything,
      text.resumeEverything,
      "Pause Downloads",
      "Pause Torrent Downloads",
      "Resume Seeding",
      "Pause Watching the Clipboard",
      "Pause Scheduled Checks",
    ])
    expect(some[1].paused).toEqual(NOTHING_PAUSED)
    expect(some[4].paused).toEqual(NOTHING_PAUSED)

    const all = pauseChoices(EVERYTHING, true, true).map((choice) => choice.label)
    expect(all[0]).toBe(text.resumeEverything)
    expect(all).not.toContain(text.pauseEverything)
  })
})

describe("a download the Pause button holds back", () => {
  const hold = { kind: "paused" } as const

  it("says so, with no countdown and no Try Now", () => {
    expect(describeHold(hold)).toBe(strings.queue.holds.paused)
    expect(holdEnd(hold)).toBeNull()
    expect(canTryNow(hold)).toBe(false)
  })
})
