import { describe, expect, it, vi } from "vitest"
import type { MirrorEntry } from "./bindings/MirrorEntry"
import {
  alternateMirrors,
  availableAlternateCount,
  canonicalMirrorKey,
  displayMirrors,
  historyDownloadMirrors,
  mirrorStatusMeta,
  nextUntriedMirror,
  sanitizeMirrorUrlForDisplay,
  switchMirrorMenuItems,
} from "./mirrors"

function mirror(overrides: Partial<MirrorEntry> & Pick<MirrorEntry, "url" | "hostName">): MirrorEntry {
  return {
    status: "untried",
    kind: "mirror",
    ...overrides,
  }
}

describe("mirrors helpers", () => {
  it("canonicalizes URLs while preserving identity params and stripping credentials/secrets", () => {
    expect(
      canonicalMirrorKey("https://www.MediaFire.com/file/abc/pack.zip/?utm_source=x&token=secret#frag"),
    ).toBe("https://mediafire.com/file/abc/pack.zip")
    expect(canonicalMirrorKey("https://1fichier.com/?abc123&pass=hunter2")).toBe(
      canonicalMirrorKey("https://1fichier.com/?abc123"),
    )
    expect(canonicalMirrorKey("https://1fichier.com/?abc123")).not.toBe(
      canonicalMirrorKey("https://1fichier.com/?xyz999"),
    )
    expect(sanitizeMirrorUrlForDisplay("https://user:pass@mega.nz/file/ID?password=123&keep=1#SecretKey")).toBe(
      "https://mega.nz/file/ID?keep=1",
    )
  })

  it("filters alternates, counts non-dead hosts, and picks next untried mirror", () => {
    const active = "https://www.mediafire.com/file/mf1/pack.zip/file"
    const entries: MirrorEntry[] = [
      mirror({ url: active, hostName: "mediafire.com", status: "failed" }),
      mirror({ url: "https://gofile.io/d/dead", hostName: "gofile.io", status: "dead" }),
      mirror({ url: "https://1fichier.com/?acc", hostName: "1fichier.com", status: "needsAccount" }),
      mirror({ url: "https://mega.nz/file/ok#k", hostName: "mega.nz", status: "untried" }),
      mirror({ url: "https://mega.nz/file/ok?utm_source=dup#k", hostName: "mega.nz", status: "untried" }),
      mirror({ url: "https://multiup.io/en/mirror/xyz", hostName: "MultiUp", kind: "aggregator" }),
    ]

    const alts = alternateMirrors(entries, active)
    expect(alts.map((entry) => entry.hostName)).toEqual(["gofile.io", "1fichier.com", "mega.nz"])
    expect(availableAlternateCount(entries, active)).toBe(2)
    expect(nextUntriedMirror(entries, active)?.hostName).toBe("mega.nz")

    const shown = displayMirrors(entries, active)
    expect(shown.map((entry) => [entry.hostName, entry.isActive, entry.kind])).toEqual([
      ["mediafire.com", true, "mirror"],
      ["gofile.io", false, "mirror"],
      ["1fichier.com", false, "mirror"],
      ["mega.nz", false, "mirror"],
      ["MultiUp", false, "aggregator"],
    ])
    expect(shown[3].displayUrl).toBe("https://mega.nz/file/ok")
  })

  it("builds history mirror options with original first, downloadable mirrors before reference aliases", () => {
    const options = historyDownloadMirrors({
      url: "https://www.mediafire.com/file/mf1/pack.zip/file",
      siteName: "mediafire.com",
      aliases: [
        { url: "https://multiup.io/en/mirror/abc", hostName: "MultiUp", kind: "aggregator" },
        { url: "https://mega.nz/file/ALT?token=secret#Key", hostName: "mega.nz", kind: "mirror" },
        { url: "https://mediafire.com/file/mf1/pack.zip/file/", hostName: "mediafire.com", kind: "mirror" },
      ],
    })
    expect(options.map((option) => [option.hostName, option.isOriginal, option.kind, option.displayUrl])).toEqual([
      ["mediafire.com", true, "mirror", "https://www.mediafire.com/file/mf1/pack.zip/file"],
      ["mega.nz", false, "mirror", "https://mega.nz/file/ALT"],
      ["MultiUp", false, "aggregator", "https://multiup.io/en/mirror/abc"],
    ])
  })

  it("returns empty switch submenu with no alternates and builds active + alternate items otherwise", () => {
    const onSwitch = vi.fn()
    const active = "https://www.mediafire.com/file/mf1/pack.zip/file"
    expect(switchMirrorMenuItems({ mirrors: [], activeUrl: active, onSwitch })).toEqual([])

    const menu = switchMirrorMenuItems({
      mirrors: [
        mirror({ url: active, hostName: "mediafire.com", status: "ready" }),
        mirror({ url: "https://mega.nz/file/alt#k", hostName: "mega.nz", status: "untried" }),
        mirror({ url: "https://multiup.io/en/mirror/xyz", hostName: "MultiUp", kind: "aggregator" }),
      ],
      activeUrl: active,
      onSwitch,
    })
    expect(menu).toHaveLength(1)
    const first = menu[0]
    expect("items" in first).toBe(true)
    if (!("items" in first)) return
    expect(first.items).toHaveLength(2)
    expect(first.items[0].label).toContain("Active")
    expect("onSelect" in first.items[1] && first.items[1].label).toContain(mirrorStatusMeta("untried").label)
    if ("onSelect" in first.items[1]) first.items[1].onSelect()
    expect(onSwitch).toHaveBeenCalledWith("https://mega.nz/file/alt#k")
  })
})
