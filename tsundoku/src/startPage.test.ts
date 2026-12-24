import { describe, expect, it } from "vitest"
import type { NavigationSettings } from "./bindings/NavigationSettings"
import type { PendingLink } from "./bindings/PendingLink"
import type { WatchedSource } from "./bindings/WatchedSource"
import { asStartView, smartStartView, startView, type StartWork } from "./startPage"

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

const waitingLink = { id: 1, state: "waiting", removedBefore: false } as unknown as PendingLink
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

  it("opens the first view with something waiting, in order", () => {
    const smart = options({ startPage: "smart" })
    expect(startView(smart, () => NOTHING)).toBe("queue")
    const everything: StartWork = {
      queue: [{ state: "failed" }],
      torrents: [{ state: "downloading" }],
      pending: [waitingLink],
      watched: [withNew],
      disabledSites: [],
    }
    expect(smartStartView(everything)).toBe("queue")
    expect(smartStartView({ ...everything, queue: [{ state: "done" }] })).toBe("torrents")
    // Seeding and finished torrents are done.
    const noTorrents = { ...everything, queue: [], torrents: [{ state: "seeding" as const }, { state: "finished" as const }] }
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
