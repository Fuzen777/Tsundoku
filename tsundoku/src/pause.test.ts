import { describe, expect, it } from "vitest"
import type { Paused } from "./bindings/Paused"
import { canTryNow, describeHold, holdEnd } from "./holds"
import {
  allTransfersPaused,
  anyPaused,
  anyTransfersPaused,
  NOTHING_PAUSED,
  pauseButtonLabel,
  pauseChoices,
  shownParts,
} from "./pause"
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

  it("tracks transfer vs overall pause state and labels left-click as transfers only", () => {
    expect(pauseButtonLabel(NOTHING_PAUSED, true, true)).toBe("Pause Transfers\nRight-Click to Choose What")
    expect(pauseButtonLabel({ ...NOTHING_PAUSED, clipboard: true }, true, true)).toBe(
      "Pause Transfers\nPaused: Watching the Clipboard\nRight-Click to Choose What",
    )
    expect(pauseButtonLabel({ ...NOTHING_PAUSED, seeding: true, downloads: true }, true)).toBe(
      "Resume Transfers\nPaused: Downloads and Seeding\nRight-Click to Choose What",
    )
    expect(pauseButtonLabel(EVERYTHING, true, true)).toBe(
      "Resume Transfers\nPaused: Downloads, Torrent Downloads, Seeding, Watching the Clipboard and Scheduled Checks\nRight-Click to Choose What",
    )

    expect(anyPaused(NOTHING_PAUSED)).toBe(false)
    expect(anyTransfersPaused(NOTHING_PAUSED)).toBe(false)
    expect(allTransfersPaused(NOTHING_PAUSED)).toBe(false)

    const clipboardOnly = { ...NOTHING_PAUSED, clipboard: true }
    expect(anyPaused(clipboardOnly)).toBe(true)
    expect(anyTransfersPaused(clipboardOnly)).toBe(false)

    const watchedOnly = { ...NOTHING_PAUSED, watched: true }
    expect(anyPaused(watchedOnly)).toBe(true)
    expect(anyTransfersPaused(watchedOnly)).toBe(false)

    const partialTransfers = { ...NOTHING_PAUSED, downloads: true }
    expect(anyTransfersPaused(partialTransfers)).toBe(true)
    expect(allTransfersPaused(partialTransfers)).toBe(false)

    const allTransfers = { ...NOTHING_PAUSED, downloads: true, torrents: true, seeding: true }
    expect(anyTransfersPaused(allTransfers)).toBe(true)
    expect(allTransfersPaused(allTransfers)).toBe(true)
  })

  it("groups the right-click menu into quick actions, Transfers, and Automation with deduplication", () => {
    // No automation monitors enabled or paused: no Automation section and no duplicate Pause/Resume Everything.
    const noMonitors = pauseChoices(NOTHING_PAUSED, false)
    expect(noMonitors.map((choice) => ({ label: choice.label, group: choice.group }))).toEqual([
      { label: "Pause Transfers", group: undefined },
      { label: "Pause Downloads", group: "Transfers" },
      { label: "Pause Torrent Downloads", group: "Transfers" },
      { label: "Pause Seeding", group: "Transfers" },
    ])
    expect(noMonitors[0].paused).toEqual({
      downloads: true,
      torrents: true,
      seeding: true,
      clipboard: false,
      watched: false,
    })
    expect(noMonitors[2].paused).toEqual({ ...NOTHING_PAUSED, torrents: true })

    // Partial transfer pause with active monitors: all four quick actions are distinct and monitors stay preserved.
    const mixed = { ...NOTHING_PAUSED, seeding: true }
    const some = pauseChoices(mixed, true, true)
    expect(some.map((choice) => ({ label: choice.label, group: choice.group }))).toEqual([
      { label: text.pauseTransfers, group: undefined },
      { label: text.resumeTransfers, group: undefined },
      { label: text.pauseEverything, group: undefined },
      { label: "Pause Downloads", group: "Transfers" },
      { label: "Pause Torrent Downloads", group: "Transfers" },
      { label: "Resume Seeding", group: "Transfers" },
      { label: "Pause Watching the Clipboard", group: "Automation" },
      { label: "Pause Scheduled Checks", group: "Automation" },
    ])
    expect(some[0].paused).toEqual({ downloads: true, torrents: true, seeding: true, clipboard: false, watched: false })
    expect(some[1].paused).toEqual(NOTHING_PAUSED)
    expect(some[2].paused).toEqual(EVERYTHING)

    // With clipboard paused, Pause Transfers and Resume Transfers keep clipboard paused while Resume Everything clears it.
    const clipboardAndSeeding = { ...NOTHING_PAUSED, seeding: true, clipboard: true }
    const withPausedMonitor = pauseChoices(clipboardAndSeeding, true, true)
    expect(withPausedMonitor.filter((c) => !c.group).map((c) => c.label)).toEqual([
      text.pauseTransfers,
      text.resumeTransfers,
      text.pauseEverything,
      text.resumeEverything,
    ])
    expect(withPausedMonitor[0].paused).toEqual({
      downloads: true,
      torrents: true,
      seeding: true,
      clipboard: true,
      watched: false,
    })
    expect(withPausedMonitor[1].paused).toEqual({
      downloads: false,
      torrents: false,
      seeding: false,
      clipboard: true,
      watched: false,
    })
    expect(withPausedMonitor[3].paused).toEqual(NOTHING_PAUSED)

    const all = pauseChoices(EVERYTHING, true, true)
    expect(all.filter((c) => !c.group).map((c) => c.label)).toEqual([
      text.resumeTransfers,
      text.resumeEverything,
    ])
    expect(all[0].paused).toEqual({
      downloads: false,
      torrents: false,
      seeding: false,
      clipboard: true,
      watched: true,
    })
    expect(all[1].paused).toEqual(NOTHING_PAUSED)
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
