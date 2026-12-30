import { describe, expect, it } from "vitest"
import type { NavigationSettings } from "./bindings/NavigationSettings"
import type { PendingLink } from "./bindings/PendingLink"
import type { QueueState } from "./bindings/QueueState"
import type { TorrentState } from "./bindings/TorrentState"
import type { WatchedSource } from "./bindings/WatchedSource"
import {
  allNewClearedTarget,
  asStartView,
  followSmartTarget,
  hasActionableDownloads,
  hasActionablePending,
  hasActionableTorrents,
  recordVisitedView,
  smartStartView,
  startView,
  type StartWork,
} from "./startPage"

const NOTHING: StartWork = { queue: [], torrents: [], pending: [], watched: [], disabledSites: [] }

function options(changes: Partial<NavigationSettings>): NavigationSettings {
  return {
    startPage: "lastVisited",
    fixedView: "queue",
    lastVisited: null,
    switchWhenItemsArrive: true,
    switchToFeedsWhenFound: true,
    ...changes,
  }
}

const pendingLink = (changes: Partial<PendingLink> = {}) =>
  ({ id: 1, state: "waiting", caught: false, fromFile: false, fromPage: false, removedBefore: false, ...changes }) as unknown as PendingLink
const waitingLink = pendingLink()
const withNew = { id: 1, siteName: "youtube.com", disabled: false, newItems: [{}] } as unknown as WatchedSource

describe("Start Page", () => {
  it("opens the last working view visited, Downloads before any", () => {
    expect(startView(options({}), () => NOTHING)).toBe("queue")
    expect(startView(options({ lastVisited: "history" }), () => NOTHING)).toBe("history")
  })

  it("opens the tab picked, without reading what waits", () => {
    const work = () => {
      throw new Error("Fixed reads nothing")
    }
    expect(startView(options({ startPage: "fixed", fixedView: "rules", lastVisited: "pending" }), work)).toBe("rules")
  })

  it("counts only actionable items for Pending, Downloads, and Torrents", () => {
    expect(hasActionablePending([])).toBe(false)
    expect(hasActionablePending([pendingLink({ state: "failed" })])).toBe(false)
    expect(hasActionablePending([pendingLink({ removedBefore: true })])).toBe(false)
    expect(
      hasActionablePending([
        pendingLink({
          state: "ready",
          preview: {
            lastDownload: { downloadedAt: 1, preset: "Best" },
            inQueue: false,
          } as unknown as PendingLink["preview"],
        }),
      ]),
    ).toBe(false)
    expect(hasActionablePending([pendingLink({ caught: true, state: "reading" })])).toBe(false)
    expect(hasActionablePending([waitingLink])).toBe(true)

    const actionableDownloads: QueueState[] = ["stopped", "failed"]
    const passiveDownloads: QueueState[] = ["running", "waiting", "done"]
    for (const state of actionableDownloads) expect(hasActionableDownloads([{ state }])).toBe(true)
    for (const state of passiveDownloads) expect(hasActionableDownloads([{ state }])).toBe(false)

    const actionableTorrents: TorrentState[] = ["ready", "stopped", "needsAttention", "filesMissing"]
    const passiveTorrents: TorrentState[] = [
      "gettingFileList",
      "waiting",
      "checking",
      "downloading",
      "moving",
      "seeding",
      "finished",
    ]
    for (const state of actionableTorrents) expect(hasActionableTorrents([{ state }])).toBe(true)
    for (const state of passiveTorrents) expect(hasActionableTorrents([{ state }])).toBe(false)
  })

  it("opens the first view with actionable items, in order", () => {
    const smart = options({ startPage: "smart" })
    expect(startView(smart, () => NOTHING)).toBe("queue")
    const everything: StartWork = {
      queue: [{ state: "failed" }],
      torrents: [{ state: "ready" }],
      pending: [waitingLink],
      watched: [withNew],
      disabledSites: [],
    }
    expect(smartStartView(everything)).toBe("queue")
    // Running, waiting, and done downloads do not hold Smart on Downloads.
    expect(
      smartStartView({ ...everything, queue: [{ state: "running" }, { state: "waiting" }, { state: "done" }] }),
    ).toBe("torrents")
    // Active transfers, seeding, and finished torrents are ignored.
    const noTorrents = {
      ...everything,
      queue: [{ state: "running" as const }],
      torrents: [
        { state: "gettingFileList" as const },
        { state: "waiting" as const },
        { state: "checking" as const },
        { state: "downloading" as const },
        { state: "moving" as const },
        { state: "seeding" as const },
        { state: "finished" as const },
      ],
    }
    expect(smartStartView(noTorrents)).toBe("pending")
    expect(smartStartView({ ...noTorrents, pending: [] })).toBe("watched")
    // New items on a disabled site don't count.
    expect(smartStartView({ ...noTorrents, pending: [], disabledSites: ["youtube.com"] })).toBe("queue")
  })

  it("never opens on Settings", () => {
    expect(asStartView("settings")).toBeNull()
    expect(asStartView("torrents")).toBe("torrents")
  })
})

describe("Feeds All New Items return target", () => {
  it("tracks visited views most-recent-first without duplicates", () => {
    expect(recordVisitedView(["queue"], "torrents")).toEqual(["torrents", "queue"])
    expect(recordVisitedView(["torrents", "queue"], "watched")).toEqual(["watched", "torrents", "queue"])
    expect(recordVisitedView(["watched", "torrents", "queue"], "queue")).toEqual(["queue", "watched", "torrents"])
    expect(recordVisitedView(["queue", "watched"], "queue")).toEqual(["queue", "watched"])
  })

  it("always returns to Pending when Pending has actionable links", () => {
    expect(
      allNewClearedTarget(["watched", "torrents", "queue"], {
        pending: [waitingLink],
        queue: [{ state: "failed" }],
        torrents: [{ state: "ready" }],
      }),
    ).toBe("pending")
  })

  it("returns to the most recently visited actionable tab among Downloads and Torrents", () => {
    expect(
      allNewClearedTarget(["watched", "torrents", "queue"], {
        pending: [],
        queue: [{ state: "failed" }],
        torrents: [{ state: "ready" }],
      }),
    ).toBe("torrents")
    expect(
      allNewClearedTarget(["watched", "queue", "torrents"], {
        pending: [],
        queue: [{ state: "stopped" }],
        torrents: [{ state: "needsAttention" }],
      }),
    ).toBe("queue")
    // Non-actionable recent tab falls through to an older visited actionable tab.
    expect(
      allNewClearedTarget(["watched", "torrents", "queue"], {
        pending: [],
        queue: [{ state: "failed" }],
        torrents: [{ state: "downloading" }, { state: "seeding" }],
      }),
    ).toBe("queue")
    // Non-working views in history are skipped cleanly.
    expect(
      allNewClearedTarget(["watched", "history", "torrents", "queue"], {
        pending: [],
        queue: [{ state: "stopped" }],
        torrents: [{ state: "filesMissing" }],
      }),
    ).toBe("torrents")
  })

  it("checks unvisited Downloads then Torrents when visited tabs have no actionable items", () => {
    expect(
      allNewClearedTarget(["watched"], {
        pending: [],
        queue: [{ state: "stopped" }],
        torrents: [{ state: "ready" }],
      }),
    ).toBe("queue")
    expect(
      allNewClearedTarget(["watched"], {
        pending: [],
        queue: [{ state: "running" }],
        torrents: [{ state: "ready" }],
      }),
    ).toBe("torrents")
    expect(
      allNewClearedTarget(["watched", "torrents"], {
        pending: [],
        queue: [{ state: "failed" }],
        torrents: [{ state: "seeding" }],
      }),
    ).toBe("queue")
  })

  it("defaults to Pending when nothing is actionable anywhere", () => {
    expect(
      allNewClearedTarget(["watched", "torrents", "queue"], {
        pending: [pendingLink({ state: "failed" }), pendingLink({ removedBefore: true })],
        queue: [{ state: "running" }, { state: "waiting" }, { state: "done" }],
        torrents: [{ state: "downloading" }, { state: "seeding" }, { state: "finished" }],
      }),
    ).toBe("pending")
  })
})

describe("Pending Picker Follow smart target", () => {
  it("stays on Pending when another actionable link remains, even if other tabs are actionable", () => {
    const work: StartWork = {
      pending: [pendingLink({ id: 10 }), pendingLink({ id: 11 })],
      queue: [{ state: "failed" }],
      torrents: [{ state: "ready" }],
      watched: [withNew],
      disabledSites: [],
    }
    expect(followSmartTarget(work, 10)).toBe("pending")
  })

  it("excludes the followed link and ignores non-actionable Pending links", () => {
    const work: StartWork = {
      pending: [
        pendingLink({ id: 10 }),
        pendingLink({ id: 11, state: "failed" }),
        pendingLink({ id: 12, removedBefore: true }),
        pendingLink({ id: 13, caught: true, state: "reading" }),
      ],
      queue: [{ state: "stopped" }],
      torrents: [{ state: "ready" }],
      watched: [withNew],
      disabledSites: [],
    }
    expect(followSmartTarget(work, 10)).toBe("queue")
  })

  it("navigates to Downloads, then Torrents, then Feeds, then falls back to Pending", () => {
    const cleared: StartWork = {
      pending: [pendingLink({ id: 10 })],
      queue: [{ state: "running" }, { state: "waiting" }, { state: "done" }],
      torrents: [{ state: "downloading" }, { state: "seeding" }, { state: "finished" }],
      watched: [],
      disabledSites: [],
    }
    expect(followSmartTarget({ ...cleared, queue: [{ state: "failed" }], torrents: [{ state: "ready" }], watched: [withNew] }, 10)).toBe("queue")
    expect(followSmartTarget({ ...cleared, queue: [{ state: "stopped" }], torrents: [{ state: "filesMissing" }] }, 10)).toBe("queue")
    expect(followSmartTarget({ ...cleared, torrents: [{ state: "ready" }], watched: [withNew] }, 10)).toBe("torrents")
    expect(followSmartTarget({ ...cleared, torrents: [{ state: "stopped" }] }, 10)).toBe("torrents")
    expect(followSmartTarget({ ...cleared, torrents: [{ state: "needsAttention" }] }, 10)).toBe("torrents")
    expect(followSmartTarget({ ...cleared, torrents: [{ state: "filesMissing" }] }, 10)).toBe("torrents")
    expect(followSmartTarget({ ...cleared, watched: [withNew] }, 10)).toBe("watched")
    expect(followSmartTarget({ ...cleared, watched: [withNew], disabledSites: ["youtube.com"] }, 10)).toBe("pending")
    expect(followSmartTarget(cleared, 10)).toBe("pending")
  })

  it("handles a null followedPendingId without excluding any Pending link", () => {
    const work: StartWork = {
      pending: [pendingLink({ id: 10 })],
      queue: [{ state: "failed" }],
      torrents: [{ state: "ready" }],
      watched: [withNew],
      disabledSites: [],
    }
    expect(followSmartTarget(work, null)).toBe("pending")
    expect(followSmartTarget({ ...work, pending: [] }, null)).toBe("queue")
  })
})
