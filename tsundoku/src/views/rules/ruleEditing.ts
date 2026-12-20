import type { FolderRule } from "../../bindings/FolderRule"

/** How long the editor waits after a change before saving it, so typing a folder saves once, not every letter. */
export const AUTOSAVE_DELAY_MS = 600

/** The rule being edited. */
export interface Editing {
  /** Its place in the list: for a new one, where it goes (at the bottom of its list, or just below the rule it
   * duplicates). */
  index: number
  draft: FolderRule
  /** Not saved yet: it goes in at `index` once it is. */
  isNew: boolean
  /** How it was when opened, which Undo takes it back to, or `null` for a rule that didn't exist, which Undo removes. */
  opened: FolderRule | null
  /** The same while the rule is edited, so saving a new rule, which gives it its ID, keeps its editor as it is. */
  key: number
}

/** The rules with the draft in: in place of the rule edited, or at its place when it's new. */
export function withDraft(rules: readonly FolderRule[], editing: Editing): FolderRule[] {
  return editing.isNew
    ? [...rules.slice(0, editing.index), editing.draft, ...rules.slice(editing.index)]
    : rules.map((rule, at) => (at === editing.index ? editing.draft : rule))
}

/** The rules with the one edited back as it was when opened, or without it when it was new (and saved since). */
export function withUndone(rules: readonly FolderRule[], editing: Editing): FolderRule[] {
  const { opened, draft } = editing
  if (opened === null) return rules.filter((rule) => !draft.id || rule.id !== draft.id)
  return rules.map((rule) => (rule.id === opened.id ? opened : rule))
}

/** Whether two versions of a rule are the same. */
export function sameRule(first: FolderRule | null, second: FolderRule | null): boolean {
  return JSON.stringify(first) === JSON.stringify(second)
}

/** Why a save was refused, when it's only because the rule isn't finished yet: a condition still empty
 * (`emptyValue`), or nothing it does yet (`noAction`), as a rule just added. Saving as it's edited says so in the
 * editor's save status only; other mistakes (a pattern that isn't valid, a size that isn't a number) show in full. */
export type UnfinishedReason = "emptyValue" | "emptyOverrideFolder" | "noAction"

export function unfinishedReason(error: unknown): UnfinishedReason | null {
  const kind = typeof error === "object" && error !== null && "kind" in error ? error.kind : null
  return kind === "emptyValue" || kind === "emptyOverrideFolder" || kind === "noAction" ? kind : null
}

/** Whether a save was refused only because the rule isn't finished yet (`unfinishedReason`). */
export function isUnfinishedRule(error: unknown): boolean {
  return unfinishedReason(error) !== null
}

/** The rule editor's tabs: Basic (the name, the conditions, Save In and File Name) and Advanced (the rest). */
export type RuleEditorTab = "basic" | "advanced"

/** The tab holding the field a refusal is about, or `null` when it's about no one field: a rule that does nothing
 * yet (its folder and file name are on Basic, the rest on Advanced), or the rules not being stored. */
export function tabOfRuleError(error: unknown): RuleEditorTab | null {
  const kind = typeof error === "object" && error !== null && "kind" in error ? error.kind : null
  switch (kind) {
    case "emptyFolder":
    case "emptyOverrideFolder":
    case "emptyValue":
    case "fileName":
    case "invalidPattern":
    case "invalidSize":
      return "basic"
    case "circularPreset":
      return "advanced"
    default:
      return null
  }
}

/** How the last save of the rule edited went: none since it was opened, saved, or refused with the core's error. */
export type RuleSaveResult = { kind: "none" } | { kind: "saved" } | { kind: "refused"; error: unknown }

/** What the editor's save status says: how saving works while nothing has been edited, Saving… while a change waits
 * for its moment or is being saved, Saved., Not saved yet with why for a rule not finished, or Not saved for another
 * refusal (whose full reason shows above it). */
export type RuleSaveStatus =
  | { kind: "idle" }
  | { kind: "saving" }
  | { kind: "saved" }
  | { kind: "unfinished"; reason: UnfinishedReason }
  | { kind: "refused" }

export interface RuleSaveState {
  /** Whether the rule was edited since it was opened. */
  touched: boolean
  /** A change waits for its moment, or a save runs. */
  busy: boolean
  result: RuleSaveResult
}

/** The editor's save status. A rule not edited yet says how saving works rather than Saving… or Not saved yet, so a
 * duplicate saved as it opens says Saved., and a rule just added, which can't be saved before it's filled in, says
 * nothing is wrong. */
export function ruleSaveStatus({ touched, busy, result }: RuleSaveState): RuleSaveStatus {
  if (busy && touched) return { kind: "saving" }
  if (result.kind === "saved") return { kind: "saved" }
  if (result.kind === "refused") {
    const reason = unfinishedReason(result.error)
    if (reason === null) return { kind: "refused" }
    return touched ? { kind: "unfinished", reason } : { kind: "idle" }
  }
  return { kind: "idle" }
}

/** Finds a saved rule's current index by ID after closing/discarding another editor may have shifted indices. */
export function resolveRuleIndexById(rules: readonly FolderRule[], ruleId: string): number {
  return rules.findIndex((rule) => rule.id === ruleId)
}

/** Computes the insertion index for a new automatic or manual rule against the latest saved list. */
export function insertIndexForNewRule(rules: readonly FolderRule[], manual: boolean): number {
  if (manual) return rules.length
  const firstManual = rules.findIndex((rule) => rule.manual)
  return firstManual < 0 ? rules.length : firstManual
}

/** Flushes/closes the currently open editor before opening another, aborting if closing fails or is cancelled. */
export async function runAfterClosingEditor(
  closeCurrent: () => Promise<boolean>,
  openNext: () => void,
): Promise<boolean> {
  if (!(await closeCurrent())) return false
  openNext()
  return true
}
