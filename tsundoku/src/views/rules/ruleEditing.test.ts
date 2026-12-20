import { describe, expect, it } from "vitest"
import type { FolderRule } from "../../bindings/FolderRule"
import {
  insertIndexForNewRule,
  isUnfinishedRule,
  resolveRuleIndexById,
  ruleSaveStatus,
  runAfterClosingEditor,
  sameRule,
  tabOfRuleError,
  unfinishedReason,
  withDraft,
  withUndone,
  type Editing,
} from "./ruleEditing"
import { newRule } from "./ruleLabels"

const rule = (id: string, folder: string): FolderRule => ({ ...newRule(), id, folder })
const list = [rule("catch-all", "{site}"), rule("rule-1", "A"), rule("rule-2", "B")]
const editing = (fields: Partial<Editing>): Editing => ({
  index: 1,
  draft: list[1],
  isNew: false,
  opened: list[1],
  key: 0,
  ...fields,
})

describe("saving a rule as it's edited", () => {
  it("puts the draft in place of the rule, or at its place when it's new", () => {
    const changed = rule("rule-1", "A2")
    expect(withDraft(list, editing({ draft: changed })).map((each) => each.folder)).toEqual(["{site}", "A2", "B"])
    const added = rule("", "New")
    expect(withDraft(list, editing({ index: 2, draft: added, isNew: true, opened: null })).map((each) => each.folder)).toEqual([
      "{site}",
      "A",
      "New",
      "B",
    ])
  })

  it("undoes back to the rule as opened, or removes a new rule once saved", () => {
    const saved = [list[0], rule("rule-1", "A2"), list[2]]
    expect(withUndone(saved, editing({ draft: saved[1] })).map((each) => each.folder)).toEqual(["{site}", "A", "B"])
    const withNew = [...list, rule("rule-3", "New")]
    expect(withUndone(withNew, editing({ index: 3, draft: withNew[3], opened: null }))).toEqual(list)
    expect(withUndone(list, editing({ index: 3, draft: rule("", "New"), isNew: true, opened: null }))).toEqual(list)
  })

  it("waits without a word while a rule isn't finished, and tells of other refusals", () => {
    expect(isUnfinishedRule({ kind: "emptyValue", rule: 2 })).toBe(true)
    expect(isUnfinishedRule({ kind: "emptyOverrideFolder", rule: 2 })).toBe(true)
    expect(isUnfinishedRule({ kind: "noAction", rule: 2 })).toBe(true)
    expect(isUnfinishedRule({ kind: "invalidPattern", rule: 2, detail: "unclosed group" })).toBe(false)
    expect(isUnfinishedRule("broken")).toBe(false)
    expect(unfinishedReason({ kind: "noAction", rule: 2 })).toBe("noAction")
    expect(unfinishedReason({ kind: "emptyOverrideFolder", rule: 2 })).toBe("emptyOverrideFolder")
    expect(unfinishedReason({ kind: "invalidSize", rule: 2 })).toBeNull()
  })

  it("says how saving goes", () => {
    const none = { kind: "none" } as const
    const saved = { kind: "saved" } as const
    const empty = { kind: "refused", error: { kind: "emptyValue", rule: 2 } } as const
    const badPattern = { kind: "refused", error: { kind: "invalidPattern", rule: 2, detail: "" } } as const
    // Nothing edited: how saving works, even while a rule just added can't be saved yet.
    expect(ruleSaveStatus({ touched: false, busy: false, result: none })).toEqual({ kind: "idle" })
    expect(ruleSaveStatus({ touched: false, busy: true, result: none })).toEqual({ kind: "idle" })
    expect(ruleSaveStatus({ touched: false, busy: false, result: empty })).toEqual({ kind: "idle" })
    // A duplicate saved as it opens.
    expect(ruleSaveStatus({ touched: false, busy: false, result: saved })).toEqual({ kind: "saved" })
    expect(ruleSaveStatus({ touched: true, busy: true, result: saved })).toEqual({ kind: "saving" })
    expect(ruleSaveStatus({ touched: true, busy: false, result: saved })).toEqual({ kind: "saved" })
    expect(ruleSaveStatus({ touched: true, busy: false, result: empty })).toEqual({
      kind: "unfinished",
      reason: "emptyValue",
    })
    expect(ruleSaveStatus({ touched: true, busy: false, result: badPattern })).toEqual({ kind: "refused" })
    expect(ruleSaveStatus({ touched: false, busy: false, result: badPattern })).toEqual({ kind: "refused" })
  })

  it("finds the tab of the field a refusal is about", () => {
    expect(tabOfRuleError({ kind: "emptyValue", rule: 2 })).toBe("basic")
    expect(tabOfRuleError({ kind: "emptyOverrideFolder", rule: 2 })).toBe("basic")
    expect(tabOfRuleError({ kind: "invalidPattern", rule: 2, detail: "" })).toBe("basic")
    expect(tabOfRuleError({ kind: "fileName", rule: 2, error: { kind: "empty" } })).toBe("basic")
    expect(tabOfRuleError({ kind: "circularPreset", rule: 2 })).toBe("advanced")
    expect(tabOfRuleError({ kind: "noAction", rule: 2 })).toBeNull()
    expect(tabOfRuleError({ kind: "storage", detail: "" })).toBeNull()
    expect(tabOfRuleError("broken")).toBeNull()
  })

  it("compares two versions of a rule", () => {
    expect(sameRule(list[1], { ...list[1] })).toBe(true)
    expect(sameRule(list[1], list[2])).toBe(false)
    expect(sameRule(null, list[1])).toBe(false)
  })

  it("re-resolves target rule indices safely by ID and computes new-rule insertion positions", () => {
    const withManual = [...list, { ...rule("manual-1", "M"), manual: true }]
    expect(resolveRuleIndexById(withManual, "rule-2")).toBe(2)
    expect(resolveRuleIndexById(withManual, "missing")).toBe(-1)
    expect(insertIndexForNewRule(withManual, false)).toBe(3)
    expect(insertIndexForNewRule(withManual, true)).toBe(4)
    expect(insertIndexForNewRule(list, false)).toBe(3)

    // After discarding an unsaved rule above rule-2, resolving by ID keeps the right row.
    const afterDiscard = [withManual[0], withManual[2], withManual[3]]
    expect(resolveRuleIndexById(afterDiscard, "rule-2")).toBe(1)
  })

  it("auto-closes the open editor before opening another and aborts on cancel", async () => {
    const order: string[] = []
    const switched = await runAfterClosingEditor(
      async () => {
        order.push("close-regular")
        return true
      },
      () => order.push("open-skip"),
    )
    expect(switched).toBe(true)
    expect(order).toEqual(["close-regular", "open-skip"])

    const cancelledOrder: string[] = []
    const aborted = await runAfterClosingEditor(
      async () => {
        cancelledOrder.push("confirm-cancelled")
        return false
      },
      () => cancelledOrder.push("should-not-open"),
    )
    expect(aborted).toBe(false)
    expect(cancelledOrder).toEqual(["confirm-cancelled"])
  })
})
