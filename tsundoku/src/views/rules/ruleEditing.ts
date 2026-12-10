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

/** Whether a save was refused only because the rule isn't finished yet: a condition still empty, or nothing it does
 * yet, as a rule just added is. Saving as it's edited says nothing of it until Done; other mistakes (a pattern that
 * isn't valid, a size that isn't a number) show at once. */
export function isUnfinishedRule(error: unknown): boolean {
  const kind = typeof error === "object" && error !== null && "kind" in error ? error.kind : null
  return kind === "emptyValue" || kind === "noAction"
}
