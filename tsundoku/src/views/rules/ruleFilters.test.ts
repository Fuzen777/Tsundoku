import { describe, expect, it } from "vitest"
import type { FileType } from "../../bindings/FileType"
import type { FolderRule } from "../../bindings/FolderRule"
import type { Preset } from "../../bindings/Preset"
import type { RuleCondition } from "../../bindings/RuleCondition"
import type { SkipRule } from "../../bindings/SkipRule"
import {
  countRulesByFilter,
  matchesRuleFilter,
  matchesRuleSearch,
  matchesSkipRuleFilter,
  matchesSkipRuleSearch,
} from "./ruleFilters"

function rule(fields: Partial<FolderRule> = {}): FolderRule {
  return {
    id: "rule-1",
    name: "",
    enabled: true,
    manual: false,
    conditions: [],
    folder: "",
    fileName: "",
    missingValues: "standIn",
    presetId: null,
    downloadRightAway: null,
    unpack: null,
    ...fields,
  }
}

function condition(
  field: RuleCondition["field"],
  operator: RuleCondition["operator"],
  value: string,
): RuleCondition {
  return { field, operator, value, caseSensitive: false, join: "all" }
}

const PRESETS: Preset[] = [
  { id: "best-video", name: "Best Video" },
  { id: "audio-mp3", name: "Audio MP3" },
] as Preset[]

const FILE_TYPES: FileType[] = [
  { id: "videos", name: "Videos", extensions: ["mp4"], decidesKind: true },
  { id: "archives", name: "Archives", extensions: ["zip"], decidesKind: true },
]

describe("matchesRuleFilter", () => {
  it("matches every rule under all and manual rules under manual", () => {
    const auto = rule({ manual: false })
    const manual = rule({ manual: true })

    expect(matchesRuleFilter(auto, "all")).toBe(true)
    expect(matchesRuleFilter(manual, "all")).toBe(true)
    expect(matchesRuleFilter(auto, "manual")).toBe(false)
    expect(matchesRuleFilter(manual, "manual")).toBe(true)
  })

  it("matches torrent rules by tracker, source, site, or seed action while excluding negated source conditions", () => {
    const byTracker = rule({ conditions: [condition("tracker", "contains", "ubuntu")] })
    const bySource = rule({ conditions: [condition("source", "is", "torrent")] })
    const byMultiSource = rule({ conditions: [condition("source", "is", "media\ntorrent")] })
    const byNegatedSource = rule({ conditions: [condition("source", "isNot", "torrent")] })
    const bySeedOn = rule({ seed: true })
    const bySeedOff = rule({ seed: false })
    const byTorrentFolder = rule({ torrentFolder: "E:\\Torrents" })
    const bySite = rule({ conditions: [condition("site", "is", "Torrent\nYouTube")] })
    const unrelated = rule({ conditions: [condition("site", "is", "YouTube")], folder: "{site}" })

    expect(matchesRuleFilter(byTracker, "torrents")).toBe(true)
    expect(matchesRuleFilter(bySource, "torrents")).toBe(true)
    expect(matchesRuleFilter(byMultiSource, "torrents")).toBe(true)
    expect(matchesRuleFilter(byNegatedSource, "torrents")).toBe(false)
    expect(matchesRuleFilter(bySeedOn, "torrents")).toBe(true)
    expect(matchesRuleFilter(byTorrentFolder, "torrents")).toBe(true)
    expect(matchesRuleFilter(bySeedOff, "torrents")).toBe(true)
    expect(matchesRuleFilter(bySite, "torrents")).toBe(true)
    expect(matchesRuleFilter(unrelated, "torrents")).toBe(false)
  })

  it("matches browser rules by takeBrowser action, page condition, or positive browser source", () => {
    const byTake = rule({ takeBrowser: "take" })
    const byAdopt = rule({ takeBrowser: "adopt" })
    const byLeave = rule({ takeBrowser: "leave" })
    const byPage = rule({ conditions: [condition("page", "contains", "example.com")] })
    const bySource = rule({ conditions: [condition("source", "is", "browser")] })
    const byNegatedSource = rule({ conditions: [condition("source", "isNot", "browser")] })
    const unrelated = rule({ conditions: [condition("site", "is", "Instagram")] })

    expect(matchesRuleFilter(byTake, "browser")).toBe(true)
    expect(matchesRuleFilter(byAdopt, "browser")).toBe(true)
    expect(matchesRuleFilter(byLeave, "browser")).toBe(true)
    expect(matchesRuleFilter(byPage, "browser")).toBe(true)
    expect(matchesRuleFilter(bySource, "browser")).toBe(true)
    expect(matchesRuleFilter(byNegatedSource, "browser")).toBe(false)
    expect(matchesRuleFilter(unrelated, "browser")).toBe(false)
  })
})

describe("matchesRuleSearch", () => {
  it("matches empty/whitespace queries, rule name, rule number, folder, and fileName case-insensitively", () => {
    const target = rule({
      name: "Nat Geo",
      folder: String.raw`D:\Hydrus\{site}\{account}`,
      fileName: "{account} {post}",
    })

    expect(matchesRuleSearch(target, "")).toBe(true)
    expect(matchesRuleSearch(target, "   ")).toBe(true)
    expect(matchesRuleSearch(target, "nat geo")).toBe(true)
    expect(matchesRuleSearch(target, "hydrus")).toBe(true)
    expect(matchesRuleSearch(target, "{post}")).toBe(true)
    expect(matchesRuleSearch(target, "Rule 4", { number: 4 })).toBe(true)
    expect(matchesRuleSearch(target, "Rule 5", { number: 4 })).toBe(false)
  })

  it("matches condition raw values and resolved preset, kind, and source labels", () => {
    const target = rule({
      presetId: "audio-mp3",
      conditions: [
        condition("uploader", "is", "natgeo"),
        condition("tracker", "contains", "ubuntu.com"),
        condition("preset", "is", "best-video"),
        condition("kind", "is", "archives"),
        condition("source", "is", "fileHost"),
      ],
    })
    const context = { presets: PRESETS, fileTypes: FILE_TYPES, number: 2 }

    expect(matchesRuleSearch(target, "AUDIO MP3", context)).toBe(true)
    expect(matchesRuleSearch(target, "NATGEO", context)).toBe(true)
    expect(matchesRuleSearch(target, "ubuntu", context)).toBe(true)
    expect(matchesRuleSearch(target, "Best Video", context)).toBe(true)
    expect(matchesRuleSearch(target, "Archives", context)).toBe(true)
    expect(matchesRuleSearch(target, "File Host", context)).toBe(true)
    expect(matchesRuleSearch(target, "nonexistent", context)).toBe(false)
  })
})

describe("countRulesByFilter", () => {
  it("counts matching rules across every filter chip with and without a search query", () => {
    const rules = [
      rule({ id: "catch-all", folder: "{site}" }),
      rule({ id: "r2", name: "Linux ISOs", conditions: [condition("tracker", "contains", "ubuntu")], seed: true }),
      rule({ id: "r3", name: "Small Browser", conditions: [condition("source", "is", "browser")], takeBrowser: "adopt" }),
      rule({ id: "r4", name: "Voice Works", manual: true, conditions: [condition("title", "matches", "(RJ\\d+)")] }),
      rule({ id: "r5", name: "Manual Torrents", manual: true, conditions: [condition("source", "is", "torrent")] }),
    ]

    expect(countRulesByFilter(rules, "", { presets: PRESETS, fileTypes: FILE_TYPES })).toEqual({
      all: 5,
      torrents: 2,
      browser: 1,
      manual: 2,
    })
    expect(countRulesByFilter(rules, "manual", { presets: PRESETS, fileTypes: FILE_TYPES })).toEqual({
      all: 1,
      torrents: 1,
      browser: 0,
      manual: 1,
    })
    expect(countRulesByFilter(rules, "Rule 3", { presets: PRESETS, fileTypes: FILE_TYPES })).toEqual({
      all: 1,
      torrents: 0,
      browser: 1,
      manual: 0,
    })
  })

  it("includes conditional Save In overrides in torrent/browser filters and search", () => {
    const withOverrides = rule({
      conditions: [condition("site", "is", "Pixiv")],
      folder: String.raw`D:\Artists\{uploader}`,
      folderOverrides: [
        {
          conditions: [condition("source", "is", "torrent")],
          folder: "TorrentArchive",
        },
        {
          conditions: [condition("page", "contains", "fanbox.cc")],
          folder: String.raw`E:\FanboxMirror`,
        },
      ],
    })
    expect(matchesRuleFilter(withOverrides, "torrents")).toBe(true)
    expect(matchesRuleFilter(withOverrides, "browser")).toBe(true)
    expect(matchesRuleSearch(withOverrides, "TorrentArchive")).toBe(true)
    expect(matchesRuleSearch(withOverrides, "fanbox.cc")).toBe(true)
  })

  it("filters and searches built-in skip rules", () => {
    const skipClipboard: SkipRule = {
      enabled: true,
      conditions: [condition("site", "contains", "steam")],
    }
    const leaveBrowser: SkipRule = {
      enabled: true,
      conditions: [condition("page", "contains", "nexusmods")],
    }
    expect(matchesSkipRuleFilter("all", "clipboard")).toBe(true)
    expect(matchesSkipRuleFilter("all", "browser")).toBe(true)
    expect(matchesSkipRuleFilter("browser", "clipboard")).toBe(false)
    expect(matchesSkipRuleFilter("browser", "browser")).toBe(true)
    expect(matchesSkipRuleFilter("torrents", "browser")).toBe(false)
    expect(matchesSkipRuleFilter("manual", "clipboard")).toBe(false)

    expect(
      matchesSkipRuleSearch(skipClipboard, "Skip from Clipboard", "Ignores matching links", "steam", FILE_TYPES),
    ).toBe(true)
    expect(
      matchesSkipRuleSearch(leaveBrowser, "Leave to Browser", "Keeps matching downloads", "nexusmods", FILE_TYPES),
    ).toBe(true)
    expect(
      matchesSkipRuleSearch(skipClipboard, "Skip from Clipboard", "Ignores matching links", "youtube", FILE_TYPES),
    ).toBe(false)
  })
})
