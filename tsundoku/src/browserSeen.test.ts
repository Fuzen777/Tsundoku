import { describe, expect, it } from "vitest"
import type { SeenDownload } from "./bindings/SeenDownload"
import { seenDetails, seenReason, withSeen } from "./browserSeen"

function download(id: string, fields: Partial<SeenDownload> = {}): SeenDownload {
  return {
    id,
    at: 1_000_000,
    via: "headers",
    site: "example.com",
    name: `${id}.zip`,
    size: 1024 * 1024,
    kind: "application/zip",
    redirected: false,
    verdict: { kind: "looking" },
    answeredIn: null,
    browser: null,
    ...fields,
  }
}

describe("withSeen", () => {
  it("puts a new download first and changes one in its place", () => {
    const list = withSeen(withSeen(undefined, download("a")), download("b"))
    expect(list.map((entry) => entry.id)).toEqual(["b", "a"])
    const changed = withSeen(list, download("a", { verdict: { kind: "wouldTake" } }))
    expect(changed.map((entry) => entry.id)).toEqual(["b", "a"])
    expect(changed[1].verdict).toEqual({ kind: "wouldTake" })
  })

  it("keeps the latest 200", () => {
    let list: SeenDownload[] = []
    for (let count = 0; count < 205; count += 1) list = withSeen(list, download(`d${count}`))
    expect(list).toHaveLength(200)
    expect(list[0].id).toBe("d204")
    expect(list[199].id).toBe("d5")
  })
})

describe("seenReason and seenDetails", () => {
  it("says why the browser keeps it", () => {
    expect(seenReason({ kind: "refused", status: 410 })).toBe("The site answered Tsundoku with 410 instead of the file.")
    expect(seenReason({ kind: "late", ms: 4200 })).toBe("Tsundoku's answer took 4.2 s, too late to take it.")
    expect(seenReason({ kind: "otherSize", browser: 2048, site: 1024 })).toBe(
      "The site gave 1.0 KB, and the browser was told 2.0 KB.",
    )
    expect(seenReason({ kind: "form", method: "POST" })).toBe("A form's answer (POST), which can't be asked for twice.")
    expect(seenReason({ kind: "pickedFolder" })).toBe(
      "Saved to a chosen folder instead of the browser's default download folder.",
    )
    expect(seenReason({ kind: "notTorrent" })).toBe("The file wasn't a valid .torrent.")
    expect(seenReason({ kind: "rule", rule: 2, name: "Small Browser Downloads" })).toBe(
      "Left to the browser by Small Browser Downloads (Rule 2).",
    )
    expect(seenReason({ kind: "rule", rule: 4, name: null })).toBe("Left to the browser by Rule 4.")
    expect(seenReason({ kind: "bypassed" })).toBe("You held Alt while clicking to leave it to the browser.")
  })

  it("lists what's known of it", () => {
    const line = seenDetails(
      download("a", {
        via: "downloads",
        redirected: true,
        answeredIn: 170,
        browser: { kind: "finished", size: 1024 },
      }),
      1_000_000 + 5 * 60_000,
    )
    expect(line).toBe(
      "example.com · 1.0 MB · 5 minutes ago · caught once started · after a redirect · answered in 170 ms · finished in the browser",
    )
  })
})
