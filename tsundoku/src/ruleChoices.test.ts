import { describe, expect, it } from "vitest"
import type { FolderRule } from "./bindings/FolderRule"
import { ruleChoices } from "./ruleChoices"
import { strings } from "./strings"

function makeRule(partial: Partial<FolderRule> & { id: string; name: string }): FolderRule {
  return {
    enabled: true,
    manual: false,
    conditions: [],
    folder: "",
    fileName: "",
    missingValues: "standIn",
    presetId: null,
    downloadRightAway: null,
    unpack: null,
    ...partial,
  }
}

describe("ruleChoices", () => {
  const youtube = makeRule({
    id: "yt",
    name: "YouTube",
    conditions: [{ field: "site", operator: "is", value: "youtube.com", caseSensitive: false, join: "all" }],
  })
  const torrentSource = makeRule({
    id: "tor",
    name: "Torrent Downloads",
    conditions: [{ field: "source", operator: "is", value: "torrent", caseSensitive: false, join: "all" }],
  })
  const trackerRule = makeRule({
    id: "trk",
    name: "Private Trackers",
    conditions: [{ field: "tracker", operator: "contains", value: "example", caseSensitive: false, join: "all" }],
  })
  const manualRule = makeRule({
    id: "man",
    name: "Archive Pick",
    manual: true,
  })
  const label = (n: number) => `Rule ${n}`

  it("keeps default manual-then-automatic order when prioritizeTorrents is off", () => {
    const items = ruleChoices([youtube, torrentSource, manualRule], label, () => {})
    expect(items.map((item) => [item.label, item.group])).toEqual([
      ["Rule 3", strings.rules.sections.manual],
      ["Rule 1", strings.rules.sections.automatic],
      ["Rule 2", strings.rules.sections.automatic],
    ])
  })

  it("orders manual, then torrent-applicable automatic, then other automatic rules when prioritizeTorrents is on", () => {
    const items = ruleChoices([youtube, torrentSource, trackerRule, manualRule], label, () => {}, {
      prioritizeTorrents: true,
    })
    expect(items.map((item) => [item.label, item.group])).toEqual([
      ["Rule 4", strings.rules.sections.manual],
      ["Rule 2", strings.rules.sections.torrent],
      ["Rule 3", strings.rules.sections.torrent],
      ["Rule 1", strings.rules.sections.otherAutomatic],
    ])
  })

  it("omits group headings when all rules fall into a single prioritized bucket", () => {
    const items = ruleChoices([torrentSource, trackerRule], label, () => {}, { prioritizeTorrents: true })
    expect(items.map((item) => [item.label, item.group])).toEqual([
      ["Rule 1", undefined],
      ["Rule 2", undefined],
    ])
  })

  it("uses Automatic Rules for unrelated rules when there are no torrent-specific automatic rules", () => {
    const items = ruleChoices([youtube, manualRule], label, () => {}, { prioritizeTorrents: true })
    expect(items.map((item) => [item.label, item.group])).toEqual([
      ["Rule 2", strings.rules.sections.manual],
      ["Rule 1", strings.rules.sections.automatic],
    ])
  })
})
