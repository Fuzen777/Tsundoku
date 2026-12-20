import { describe, expect, it } from "vitest"
import type { ConditionTrace } from "./bindings/ConditionTrace"
import {
  candidateSourceBadge,
  formatConditionSummary,
  formatDecidedAspects,
  formatDecisionSource,
  formatRuleTraceTitle,
  formatTraceValue,
  isCopyableUrlField,
  moreExplainSubmenu,
} from "./explainRule"

describe("explainRule helpers", () => {
  it("formats decision sources across rules, overrides, picked rules, built-ins, and fallbacks", () => {
    expect(
      formatDecisionSource({ kind: "rule", number: 3, name: "MissKon", picked: false, folder_override: null }),
    ).toBe("Rule 3 (MissKon)")
    expect(
      formatDecisionSource({ kind: "rule", number: 2, name: null, picked: true, folder_override: 1 }),
    ).toBe("Rule 2 · Condition 1 (Picked)")
    expect(formatDecisionSource({ kind: "leaveBrowser" })).toBe("Leave to Browser")
    expect(formatDecisionSource({ kind: "skipClipboard" })).toBe("Skip from Clipboard")
    expect(formatDecisionSource({ kind: "package", name: "Game Mods" })).toBe("Package: Game Mods")
    expect(formatDecisionSource({ kind: "preset", name: "Best Video" })).toBe("Preset: Best Video")
    expect(formatDecisionSource({ kind: "chosen" })).toBe("Chosen Folder")
    expect(formatDecisionSource({ kind: "setting" })).toBe("Settings")
    expect(formatDecisionSource({ kind: "ownName" })).toBe("Original Name")
  })

  it("formats condition summaries, candidate source badges, and readable byte values", () => {
    const linkTrace: ConditionTrace = {
      field: "link",
      operator: "contains",
      value: "misskon.com\nexample.org",
      caseSensitive: false,
      join: "all",
      matched: true,
      matchedValue: "https://misskon.com/post/1",
      matchedVia: "extraLink",
      missingData: false,
    }
    expect(formatConditionSummary(linkTrace)).toBe('Link Contains "misskon.com | example.org"')
    expect(candidateSourceBadge(linkTrace.matchedVia)).toBe("via Extra Link")
    expect(candidateSourceBadge("page")).toBe("via Page")
    expect(candidateSourceBadge("primary")).toBeNull()
    expect(formatTraceValue(linkTrace)).toBe("https://misskon.com/post/1")

    const sizeTrace: ConditionTrace = {
      field: "size",
      operator: "under",
      value: "20 MB",
      caseSensitive: false,
      join: "all",
      matched: true,
      matchedValue: String(4 * 1024 * 1024),
      matchedVia: "size",
      missingData: false,
    }
    expect(formatTraceValue(sizeTrace)).toBe("4.0 MB")
    expect(isCopyableUrlField("link")).toBe(true)
    expect(isCopyableUrlField("page")).toBe(true)
    expect(isCopyableUrlField("title")).toBe(false)
  })

  it("builds rule titles, decided aspect lists, and More submenu entries", () => {
    expect(
      formatRuleTraceTitle({
        kind: "leaveBrowser",
        ruleNumber: null,
        ruleId: null,
        name: "Leave to Browser",
        manual: false,
        matched: true,
        decidedAspects: ["takeBrowser"],
        conditions: [],
        folderOverrides: [],
      }),
    ).toBe("Leave to Browser")
    expect(
      formatRuleTraceTitle({
        kind: "automatic",
        ruleNumber: 4,
        ruleId: "rule-4",
        name: "Archives",
        manual: false,
        matched: true,
        decidedAspects: ["folder", "unpack"],
        conditions: [],
        folderOverrides: [],
      }),
    ).toBe("Rule 4 — Archives")
    expect(formatDecidedAspects(["folder", "takeBrowser"])).toBe("Folder, Browser Downloads")

    const picked: string[] = []
    const submenu = moreExplainSubmenu((target) => picked.push(target.kind), { kind: "pending", id: 7 })
    expect(submenu.label).toBe("More")
    if ("items" in submenu) {
      expect(submenu.items).toHaveLength(1)
      const first = submenu.items[0]
      if (!("items" in first)) {
        expect(first.label).toBe("Explain Rule Match")
        first.onSelect()
      }
    }
    expect(picked).toEqual(["pending"])
  })
})
