import { describe, expect, it } from "vitest"
import type { PendingLink } from "./bindings/PendingLink"
import type { SkipRules } from "./bindings/SkipRules"
import {
  defaultSkipTargets,
  matchesSkipPattern,
  matchingPendingLinks,
  mergeIntoSkipRule,
  mergeSkipRules,
  rootDomainOf,
  skipPatternCandidates,
  validateSkipPattern,
} from "./skipRules"

function makePending(id: number, link: string, options: { resolvedUrl?: string; direct?: boolean } = {}): PendingLink {
  return {
    id,
    link,
    state: "ready",
    preview: options.resolvedUrl || options.direct
      ? {
          video: {
            site: "generic",
            siteName: "Example",
            videoId: String(id),
            url: options.resolvedUrl ?? link,
            title: `Item ${id}`,
            uploader: null,
            durationSeconds: null,
            uploadDate: null,
            thumbnailUrl: null,
            bestHeight: null,
            post: null,
            files: null,
            direct: options.direct
              ? { fromBrowser: true, sizeUnknown: false, remoteZipInspectable: false, remoteZipInspected: false }
              : undefined,
          },
          lastDownload: null,
          inQueue: false,
          missingJsRuntime: false,
          mirrors: [],
        }
      : null,
    error: null,
    presetId: null,
    folder: null,
    ruleId: null,
    startWhenRead: false,
    addedAt: 1000,
    caught: true,
    fromFile: false,
    fromPage: false,
    hold: null,
    listing: null,
    creator: null,
    creatorPicture: null,
    savedListing: null,
    packageId: null,
    cookieSource: null,
    removedBefore: false,
    mirrors: [],
  }
}

describe("defaultSkipTargets", () => {
  it("defaults web/clipboard links to Skip from Clipboard and direct browser links to Leave to Browser", () => {
    expect(defaultSkipTargets(makePending(1, "https://store.steampowered.com/app/123"))).toEqual({
      skipClipboard: true,
      leaveBrowser: false,
    })
    expect(defaultSkipTargets(makePending(2, "https://cdn.example.com/file.zip", { direct: true }))).toEqual({
      skipClipboard: false,
      leaveBrowser: true,
    })
  })
})

describe("rootDomainOf & skipPatternCandidates", () => {
  it("generates Host, Root Domain, Host + Path, and Exact Link candidates without duplicates", () => {
    expect(rootDomainOf("store.steampowered.com")).toBe("steampowered.com")
    expect(rootDomainOf("shop.bbc.co.uk")).toBe("bbc.co.uk")
    expect(rootDomainOf("bbc.co.uk")).toBeNull()
    expect(rootDomainOf("127.0.0.1")).toBeNull()

    expect(skipPatternCandidates("https://store.steampowered.com/app/123/Game")).toEqual([
      { kind: "host", value: "store.steampowered.com", operator: "contains" },
      { kind: "rootDomain", value: "steampowered.com", operator: "contains" },
      { kind: "hostPath", value: "store.steampowered.com/app/", operator: "contains" },
      { kind: "exact", value: "https://store.steampowered.com/app/123/Game", operator: "is" },
    ])

    expect(skipPatternCandidates("https://www.example.com/watch?v=abc")).toEqual([
      { kind: "host", value: "example.com", operator: "contains" },
      { kind: "hostPath", value: "example.com/watch", operator: "contains" },
      { kind: "exact", value: "https://www.example.com/watch?v=abc", operator: "is" },
    ])

    expect(skipPatternCandidates("https://127.0.0.1:8080/")).toEqual([
      { kind: "host", value: "127.0.0.1", operator: "contains" },
      { kind: "exact", value: "https://127.0.0.1:8080/", operator: "is" },
    ])

    expect(skipPatternCandidates("magnet:?xt=urn:btih:012345")).toEqual([
      { kind: "exact", value: "magnet:?xt=urn:btih:012345", operator: "is" },
    ])
  })
})

describe("validateSkipPattern, matchesSkipPattern & matchingPendingLinks", () => {
  it("validates empty and regex inputs and matches case-insensitively across raw and resolved Pending links", () => {
    expect(validateSkipPattern("contains", "  ")).toBe("empty")
    expect(validateSkipPattern("matches", "(unclosed")).toBe("invalidRegex")
    expect(validateSkipPattern("matches", "steampowered\\.com/app/\\d+")).toBeNull()

    expect(matchesSkipPattern("https://Store.Steampowered.COM/app/10", "contains", "steampowered.com")).toBe(true)
    expect(matchesSkipPattern("https://example.com/a", "is", "https://EXAMPLE.com/a")).toBe(true)
    expect(matchesSkipPattern("https://example.com/a?x=1", "is", "https://example.com/a")).toBe(false)
    expect(matchesSkipPattern("https://cdn.example.com/file_42.zip", "matches", "file_\\d+\\.zip$")).toBe(true)

    const links = [
      makePending(1, "https://store.steampowered.com/app/10"),
      makePending(2, "https://t.co/short", { resolvedUrl: "https://store.steampowered.com/app/20" }),
      makePending(3, "https://youtube.com/watch?v=1"),
    ]
    expect(matchingPendingLinks(links, "contains", "steampowered.com").map((l) => l.id)).toEqual([1, 2])
    expect(matchingPendingLinks(links, "matches", "(bad").map((l) => l.id)).toEqual([])
  })
})

describe("mergeIntoSkipRule & mergeSkipRules", () => {
  it("creates, turns on, merges into trailing OR newline lists, deduplicates, and respects AND groups", () => {
    // 1. Empty rule -> single `join: "all"` condition and `enabled: true`.
    const fromEmpty = mergeIntoSkipRule({ enabled: false, conditions: [] }, "contains", "store.steampowered.com")
    expect(fromEmpty).toEqual({
      enabled: true,
      conditions: [
        { field: "link", operator: "contains", value: "store.steampowered.com", caseSensitive: false, join: "all" },
      ],
    })

    // 2. Merges into existing matching `link` `contains` condition and deduplicates case-insensitively.
    const merged = mergeIntoSkipRule(fromEmpty, "contains", "cdn.example.com")
    expect(merged.conditions).toHaveLength(1)
    expect(merged.conditions[0].value).toBe("store.steampowered.com\ncdn.example.com")

    const deduped = mergeIntoSkipRule(merged, "contains", "STORE.STEAMPOWERED.COM")
    expect(deduped.conditions[0].value).toBe("store.steampowered.com\ncdn.example.com")

    // 3. Appends OR condition when existing condition is on `site`.
    const withSite = mergeIntoSkipRule(
      {
        enabled: true,
        conditions: [{ field: "site", operator: "contains", value: "tiktok", caseSensitive: false, join: "all" }],
      },
      "contains",
      "store.steampowered.com",
    )
    expect(withSite.conditions).toHaveLength(2)
    expect(withSite.conditions[1].join).toBe("any")

    // 4. Respects trailing AND group isolation: never merges into an earlier `AND` group.
    const andIsolated = mergeIntoSkipRule(
      {
        enabled: true,
        conditions: [
          { field: "link", operator: "contains", value: "alpha.example", caseSensitive: false, join: "all" },
          { field: "site", operator: "is", value: "example", caseSensitive: false, join: "all" },
        ],
      },
      "contains",
      "beta.example",
    )
    expect(andIsolated.conditions).toHaveLength(3)
    expect(andIsolated.conditions[2]).toEqual({
      field: "link",
      operator: "contains",
      value: "beta.example",
      caseSensitive: false,
      join: "any",
    })

    // 5. `matches` appends a distinct regex condition and deduplicates exact repeats.
    const regexAdded = mergeIntoSkipRule(withSite, "matches", "steampowered\\.com/app/")
    expect(regexAdded.conditions).toHaveLength(3)
    const regexDeduped = mergeIntoSkipRule(regexAdded, "matches", "steampowered\\.com/app/")
    expect(regexDeduped.conditions).toHaveLength(3)

    // 6. Both targets checked updates both skip rules.
    const initial: SkipRules = {
      skipClipboard: { enabled: false, conditions: [] },
      leaveBrowser: { enabled: true, conditions: [] },
    }
    const both = mergeSkipRules(initial, { skipClipboard: true, leaveBrowser: true }, "contains", "example.com")
    expect(both.skipClipboard.enabled).toBe(true)
    expect(both.skipClipboard.conditions[0].value).toBe("example.com")
    expect(both.leaveBrowser.conditions[0].value).toBe("example.com")
  })
})
