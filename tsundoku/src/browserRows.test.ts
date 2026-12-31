import { describe, expect, it } from "vitest"
import type { BrowserRow } from "./bindings/BrowserRow"
import { browserRow, describeBrowserRow, outdatedBrowser } from "./browserRows"
import { describeHold, waitedBrowser } from "./holds"
import { standIns } from "./standIns"

const last = { browser: "Dia", engine: "Chromium 159", extension: "0.7.1", mode: "on", opener: null, at: Date.now() - 7_200_000 }

describe("the browsers in Settings", () => {
  it("says where each stands", () => {
    expect(describeBrowserRow({ last: null, connected: false })).toBe("Not set up yet")
    expect(describeBrowserRow({ last, connected: true })).toBe("Extension 0.7.1, connected now")
    expect(describeBrowserRow({ last, connected: false })).toBe("Extension 0.7.1, last connected 2 hours ago")
  })

  it("finds one by its name, and the one to update", () => {
    const status = standIns.browserStatus
    expect(browserRow(status, "dia")?.chromium).toBe(true)
    expect(browserRow(status, "Netscape")).toBeNull()
    expect(browserRow(status, null)).toBeNull()
    expect(outdatedBrowser(status)).toBeNull()
    const browsers: BrowserRow[] = status.browsers.map((row) => ({ ...row, outdated: row.name === "Zen" }))
    expect(outdatedBrowser({ ...status, browsers })?.name).toBe("Zen")
    expect(outdatedBrowser(undefined)).toBeNull()
  })
})

describe("a download that waits for a browser", () => {
  it("names it, only while it waits", () => {
    const hold = { kind: "browserClosed", browser: "Dia" } as const
    expect(waitedBrowser({ state: "waiting", hold })).toBe("Dia")
    expect(waitedBrowser({ state: "stopped", hold })).toBeNull()
    expect(waitedBrowser({ state: "waiting", hold: { kind: "paused" } })).toBeNull()
    expect(describeHold(hold)).toBe("Open Dia to continue this download: it uses your sign-in there.")
  })
})
