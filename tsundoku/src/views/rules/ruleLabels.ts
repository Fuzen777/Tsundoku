import { describeUnpacking } from "../../archives"
import type { CookieSource } from "../../bindings/CookieSource"
import type { DiscoveredCookieSource } from "../../bindings/DiscoveredCookieSource"
import type { DownloadKind } from "../../bindings/DownloadKind"
import type { DownloadSource } from "../../bindings/DownloadSource"
import type { FileType } from "../../bindings/FileType"
import type { FolderOverride } from "../../bindings/FolderOverride"
import type { FolderRule } from "../../bindings/FolderRule"
import type { Preset } from "../../bindings/Preset"
import type { RuleCondition } from "../../bindings/RuleCondition"
import type { RuleField } from "../../bindings/RuleField"
import type { RuleOperator } from "../../bindings/RuleOperator"
import type { RuleSuggestions } from "../../bindings/RuleSuggestions"
import type { TagChoice } from "../../components/TagInput"
import { DEFAULT_FILE_TYPES, findType } from "../../fileTypes"
import { formatCookieSourceLabel, normalizeCookieSource } from "../../cookieSources"
import { FOLDER_PLACEHOLDERS } from "../../placeholders"
import { strings } from "../../strings"

export { FOLDER_PLACEHOLDERS }

const text = strings.rules

/** The rule every install starts with, always first, which takes every download no other rule does
 * (`rules::CATCH_ALL_RULE_ID` in the core). */
export const CATCH_ALL_RULE_ID = "catch-all"

/** The elements of the Rules view's sections, which the sidebar can scroll to. */
export const RULES_SECTION_IDS = {
  automatic: "rules-automatic",
  manual: "rules-manual",
  skipClipboard: "rules-skip-clipboard",
  leaveBrowser: "rules-leave-browser",
} as const

/** The most groups a rule's folder can take from its pattern, as `{1}` to `{9}`. */
const MOST_CAPTURED_GROUPS = 9

export const RULE_FIELDS: readonly RuleField[] = [
  "site",
  "uploader",
  "title",
  "link",
  "page",
  "tags",
  "tracker",
  "size",
  "kind",
  "source",
  "preset",
]

/** Fields supported by the built-in Skip from Clipboard rule (evaluated synchronously on raw links with zero probe). */
export const CLIPBOARD_SKIP_FIELDS: readonly RuleField[] = ["site", "link", "tracker"]

/** Fields supported by the built-in Leave to Browser rule (evaluated when a direct browser download arrives). */
export const BROWSER_LEAVE_FIELDS: readonly RuleField[] = ["site", "link", "page", "title", "kind", "source", "size"]
/** What the history keeps a download as, for its Kind filter. */
export const DOWNLOAD_KINDS: readonly DownloadKind[] = ["video", "audio", "post", "file", "torrent"]
/** Where a download comes from, a Source condition's values (`DownloadSource`). */
export const DOWNLOAD_SOURCES: readonly DownloadSource[] = ["media", "post", "fileHost", "browser", "torrent"]

/** The comparisons that fit a field: a kind, a source or a preset is picked from a list, so it's either equal or not; a
 * size is over or under one. Text can also be matched with a pattern. */
export function operatorsFor(field: RuleField): readonly RuleOperator[] {
  if (field === "size") return ["over", "under"]
  return isPicked(field)
    ? ["is", "isNot"]
    : ["is", "isNot", "contains", "doesNotContain", "matches", "doesNotMatch"]
}

/** Whether a field's values are picked from a list (a kind, a source, a preset) rather than typed. */
export function isPicked(field: RuleField): boolean {
  return field === "kind" || field === "source" || field === "preset"
}

/** The units a Size condition's value takes, 1024-based as sizes are shown (`formatBytes`, and `rules::size_limit` in
 * the core). */
export const SIZE_UNITS = ["KB", "MB", "GB", "TB"] as const
export type SizeUnit = (typeof SIZE_UNITS)[number]

/** The unit a new Size condition starts with. */
const DEFAULT_SIZE_UNIT: SizeUnit = "GB"

/** A unit's label, as `formatBytes` writes it. */
export function sizeUnitLabel(unit: SizeUnit): string {
  return strings.units.bytes[SIZE_UNITS.indexOf(unit) + 1] ?? unit
}

/** A Size condition's value split into its number, as typed, and its unit: "30 GB" is 30 and GB. A value without a
 * unit the editor offers takes GB. */
export function sizeParts(value: string): { amount: string; unit: SizeUnit } {
  const [, amount = "", unitText = ""] = /^\s*([^a-z]*?)\s*([a-z]*)\s*$/i.exec(value) ?? ["", value.trim()]
  const unit = SIZE_UNITS.find((candidate) => candidate === unitText.toUpperCase()) ?? DEFAULT_SIZE_UNIT
  return { amount, unit }
}

/** A Size condition's value from its number and unit, "30 GB": only digits, dots and commas are kept of the number. With
 * the number empty, the unit alone, so it stays picked; the core calls that empty (`RuleCondition::is_empty`). */
export function sizeValue(amount: string, unit: SizeUnit): string {
  const number = amount.replace(/[^\d.,]/g, "")
  return number ? `${number} ${unit}` : unit
}

/** A comparison's label for a field: a Tags condition Has or Doesn't Have one of its list rather than Is or Is Not. */
export function operatorLabel(field: RuleField, operator: RuleOperator): string {
  return field === "tags" && (operator === "is" || operator === "isNot")
    ? text.tagOperators[operator]
    : text.operators[operator]
}

/** Whether a condition's value is a list, one value a line, shown as tags: every comparison but a pattern's and a
 * size's (`RuleCondition::takes_list` in the core). A value from before lists, without a line break, is a list of one. */
export function takesTagList({ field, operator }: Pick<RuleCondition, "field" | "operator">): boolean {
  return field !== "size" && !isPattern(operator) && operator !== "over" && operator !== "under"
}

/** What a condition on `field` offers as values: the history's sites, then every supported one; the history's
 * uploaders; the torrents' names and their trackers' sites (`known`, from the core's `rules::suggestions`); each file
 * type (Settings → File Types), each source and each preset. A link or a tag offers none. */
export function fieldSuggestions(
  field: RuleField,
  known: RuleSuggestions | undefined,
  supportedSites: readonly string[],
  presets: readonly Preset[],
  fileTypes: readonly FileType[] = DEFAULT_FILE_TYPES,
): TagChoice[] {
  const asChoices = (values: readonly string[]) => {
    const seen = new Set<string>()
    return values.flatMap((value) => {
      const key = value.toLowerCase()
      if (seen.has(key)) return []
      seen.add(key)
      return [{ value, label: value }]
    })
  }
  switch (field) {
    case "site":
      return asChoices([...(known?.sites ?? []), ...supportedSites])
    case "uploader":
      return asChoices(known?.uploaders ?? [])
    case "title":
      return asChoices(known?.titles ?? [])
    case "tracker":
      return asChoices(known?.trackers ?? [])
    case "kind":
      return fileTypes.map((type) => ({ value: type.id, label: type.name }))
    case "source":
      return DOWNLOAD_SOURCES.map((source) => ({ value: source, label: text.sources[source] }))
    case "preset":
      return presets.map((preset) => ({ value: preset.id, label: preset.name }))
    case "link":
    case "page":
    case "tags":
    case "size":
      return []
  }
}

/** A Kind condition's choices with each of its values whose type was removed since, as Removed Type, so it shows by
 * that rather than its ID. */
export function withRemovedTypes(choices: readonly TagChoice[], condition: RuleCondition): TagChoice[] {
  if (condition.field !== "kind") return [...choices]
  const removed = tagList(condition.value).filter((id) => !choices.some((choice) => choice.value === id))
  return [...choices, ...removed.map((id) => ({ value: id, label: text.removedType }))]
}

/** A condition's list, one value a line, as `components/TagInput.tsx` takes it. */
export function tagList(value: string): string[] {
  return value
    .split(/\r?\n/)
    .map((tag) => tag.trim())
    .filter(Boolean)
}

/** A condition with another comparison, its value turned into a list or back into a pattern when that changes: a
 * list's first value, or the pattern as a list's one value. */
export function withOperator(condition: RuleCondition, operator: RuleOperator): RuleCondition {
  const changed = { ...condition, operator }
  if (takesTagList(condition) === takesTagList(changed)) return changed
  return { ...changed, value: takesTagList(changed) ? condition.value.trim() : (tagList(condition.value)[0] ?? "") }
}

/** Whether a rule's conditions offer `{tag}`: one of them looks for tags (a Tags condition that Has, Contains or
 * Matches), as `FolderRule::matched_tag` in the core reads it. */
export function looksForTags(conditions: readonly RuleCondition[]): boolean {
  return conditions.some(
    ({ field, operator }) =>
      field === "tags" && (operator === "is" || operator === "contains" || operator === "matches"),
  )
}

/** Whether a comparison takes a pattern (a regular expression) rather than text. */
export function isPattern(operator: RuleOperator): boolean {
  return operator === "matches" || operator === "doesNotMatch"
}

/** How many groups a rule's folder can take as `{1}`, `{2}`…: those of its first Matches pattern that captures any,
 * as the core picks them (`FolderRule::captured`), at most nine. The core reads patterns, so one JavaScript reads
 * differently, or can't read, counts as one group. */
export function capturedGroups(conditions: readonly RuleCondition[]): number {
  for (const { operator, value } of conditions) {
    const pattern = value.trim()
    if (operator !== "matches" || !pattern) continue
    const groups = countGroups(pattern)
    if (groups > 0) return Math.min(groups, MOST_CAPTURED_GROUPS)
  }
  return 0
}

/** The groups in a pattern: an empty alternative makes it match "", and the match has a slot for each group. */
function countGroups(pattern: string): number {
  try {
    return (new RegExp(`${pattern}|`).exec("")?.length ?? 1) - 1
  } catch {
    return 1
  }
}

/** A new condition on `field`, with the comparison most rules on it want. */
export function newCondition(field: RuleField, defaultPresetId: string): RuleCondition {
  switch (field) {
    case "kind":
      return { field, operator: "is", value: "videos", caseSensitive: false, join: "all" }
    case "source":
      return { field, operator: "is", value: "media", caseSensitive: false, join: "all" }
    case "preset":
      return { field, operator: "is", value: defaultPresetId, caseSensitive: false, join: "all" }
    case "title":
    case "link":
    case "page":
      return { field, operator: "contains", value: "", caseSensitive: false, join: "all" }
    case "site":
    case "uploader":
    case "tags":
    case "tracker":
      return { field, operator: "is", value: "", caseSensitive: false, join: "all" }
    case "size":
      return { field, operator: "over", value: DEFAULT_SIZE_UNIT, caseSensitive: false, join: "all" }
  }
}

/** A rule not saved yet: one empty condition on the site (a manual one's on the title, for a pattern to fill its
 * placeholders), and nothing it does yet. Saving gives it its ID. */
export function newRule(manual = false): FolderRule {
  return {
    id: "",
    name: "",
    enabled: true,
    manual,
    conditions: [manual ? { ...newCondition("title", ""), operator: "matches" } : newCondition("site", "")],
    folder: "",
    fileName: "",
    missingValues: "standIn",
    presetId: null,
    downloadRightAway: null,
    unpack: null,
  }
}

/** What a rule is called wherever it's named: its name, or "Rule 3" (its number, counting from 1) without one, or
 * before the rules are read. */
export function ruleLabel(rules: readonly FolderRule[] | undefined, number: number): string {
  return rules?.[number - 1]?.name.trim() || text.number(number)
}

/** A copy of a rule to be saved as a new one: the same conditions and actions, with no ID, so the core gives it its
 * own. */
export function copyOfRule(rule: FolderRule): FolderRule {
  return {
    ...rule,
    id: "",
    conditions: rule.conditions.map((condition) => ({ ...condition })),
    folderOverrides: rule.folderOverrides?.map((branch) => ({
      ...branch,
      conditions: branch.conditions.map((condition) => ({ ...condition })),
    })),
  }
}

/** The rules with the one at `from` moved to just before the one at `before` (the list's length for the end), or
 * `null` when that leaves it where it is. */
export function movedRule(rules: readonly FolderRule[], from: number, before: number): FolderRule[] | null {
  if (before === from || before === from + 1) return null
  const list = [...rules]
  const [rule] = list.splice(from, 1)
  list.splice(before > from ? before - 1 : before, 0, rule)
  return list
}

/** Whether a rule with these conditions and conditional Save In overrides may pick the preset: not when any of them
 * checks the kind, the preset or the size (`FolderRule::can_pick_preset` in the core). */
export function canPickPreset(
  conditions: readonly RuleCondition[],
  overrides: readonly FolderOverride[] = [],
): boolean {
  const checksPresetDependent = (list: readonly RuleCondition[]) =>
    list.some(({ field }) => field === "kind" || field === "preset" || field === "size")
  return !checksPresetDependent(conditions) && !overrides.some((branch) => checksPresetDependent(branch.conditions))
}

/** What a rule does besides picking a folder, as short phrases: how it names files, whether it leaves out placeholders
 * without a value (when it has a folder or a file name for them), the preset it starts videos with, whether matching
 * links download right away, whether and where their archives are unpacked, and whether torrents seed. */
export function describeActions(
  rule: FolderRule,
  presets: readonly Preset[],
  cookieSources: readonly DiscoveredCookieSource[] = [],
): string[] {
  const actions = text.actions
  const phrases: string[] = []
  if (rule.fileName.trim()) phrases.push(actions.namesFiles(rule.fileName.trim()))
  if (rule.missingValues === "leaveOut" && (rule.folder.trim() || (rule.folderOverrides?.length ?? 0) > 0 || rule.fileName.trim())) {
    phrases.push(actions.leavesOut)
  }
  if (rule.presetId !== null) {
    const preset = presets.find((candidate) => candidate.id === rule.presetId)
    phrases.push(preset ? actions.startsAs(preset.name) : actions.presetDeleted)
  }
  if (rule.downloadRightAway !== null) phrases.push(rule.downloadRightAway ? actions.rightAway : actions.notRightAway)
  if (rule.takeBrowser !== undefined) {
    phrases.push(
      rule.takeBrowser === "take"
        ? actions.takeBrowser
        : rule.takeBrowser === "adopt"
          ? actions.adoptBrowser
          : actions.leaveBrowser,
    )
  }
  const cookiesFrom = normalizeCookieSource(rule.cookiesFrom)
  if (cookiesFrom) {
    const label = formatCookieSourceLabel(cookiesFrom as CookieSource, cookieSources)
    if (label) phrases.push(actions.cookiesFrom(label))
  }
  if (rule.unpack !== null) phrases.push(describeUnpacking(rule.unpack))
  if (rule.inspectRemoteZip !== undefined) {
    phrases.push(rule.inspectRemoteZip ? actions.inspectRemoteZip : actions.downloadWholeRemoteZip)
  }
  if (rule.seed !== undefined) phrases.push(rule.seed ? actions.seeds : actions.doesntSeed)
  const torrentFolder = rule.torrentFolder?.trim()
  if (torrentFolder) phrases.push(actions.torrentFolder(torrentFolder))
  return phrases
}

/** A rule's conditions as a sentence, each after the AND or OR that joins it to the one before: "When the site is
 * Instagram AND the uploader is “natgeo”". */
export function describeConditions(
  conditions: readonly RuleCondition[],
  presets: readonly Preset[],
  fileTypes: readonly FileType[] = DEFAULT_FILE_TYPES,
): string {
  if (conditions.length === 0) return text.sentence.every
  return text.sentence.when(joinedConditions(conditions, presets, fileTypes))
}

/** A manual rule's conditions, which don't decide when it applies: "Conditions: the title matches “(RJ\d+)”", or
 * `null` without any. */
export function describeManualConditions(
  conditions: readonly RuleCondition[],
  presets: readonly Preset[],
  fileTypes: readonly FileType[] = DEFAULT_FILE_TYPES,
): string | null {
  return conditions.length === 0 ? null : text.sentence.manual(joinedConditions(conditions, presets, fileTypes))
}

function joinedConditions(
  conditions: readonly RuleCondition[],
  presets: readonly Preset[],
  fileTypes: readonly FileType[],
): string {
  return conditions
    .map((condition, index) =>
      index === 0
        ? describeCondition(condition, presets, fileTypes)
        : `${text.join[condition.join]} ${describeCondition(condition, presets, fileTypes)}`,
    )
    .join(" ")
}

function describeCondition(condition: RuleCondition, presets: readonly Preset[], fileTypes: readonly FileType[]): string {
  const described = describeComparison(condition, presets, fileTypes)
  return mindsCase(condition) ? `${described} ${text.sentence.matchingCase}` : described
}

/** Whether a condition compares letter case: when it asks to, on a field of text (`RuleCondition::minds_case` in the
 * core). */
export function mindsCase({ field, caseSensitive }: RuleCondition): boolean {
  return caseSensitive && hasCase(field)
}

/** Whether a field's values have letter case: not a kind, a source or a preset, picked from a list, nor a size. */
export function hasCase(field: RuleField): boolean {
  return !isPicked(field) && field !== "size"
}

function describeComparison(
  { field, operator, value }: RuleCondition,
  presets: readonly Preset[],
  fileTypes: readonly FileType[],
): string {
  const sentence = text.sentence
  // A size's comparisons are its own; Over or Under on another field, which only a settings.json edited by hand can
  // hold, reads as one too.
  if (field === "size" || operator === "over" || operator === "under") {
    const { amount, unit } = sizeParts(value)
    return `${sentence.fields.size} ${sentence.operators[operator]} ${amount} ${sizeUnitLabel(unit)}`
  }
  // Several values read as alternatives: "the site is X, Bluesky or Tumblr", "the title doesn't contain “cat” or
  // “dog”" (neither).
  const listed = takesTagList({ field, operator }) ? tagList(value) : [value.trim()]
  const isNot = operator === "isNot" || operator === "doesNotContain"
  if (field === "kind") {
    return sentence.kind(isNot, sentence.anyOf(listed.map((id) => kindLabel(id, fileTypes))))
  }
  if (field === "source") {
    const sources = listed.map((source) => (isDownloadSource(source) ? sentence.sources[source] : source))
    return sentence.source(isNot, sentence.anyOf(sources))
  }
  if (field === "tracker") {
    return `${sentence.trackerOperators[operator]} ${sentence.anyOf(listed.map(sentence.quoted))}`
  }
  if (field === "tags") {
    if (operator === "is" || operator === "isNot") {
      return sentence.hasTags(listed.map(sentence.quoted), operator === "isNot")
    }
    return `${sentence.tagOperators[operator]} ${sentence.anyOf(listed.map(sentence.quoted))}`
  }
  const shown = listed.map((one) =>
    field === "preset"
      ? (presets.find((preset) => preset.id === one)?.name ?? one)
      : field === "site" && !isPattern(operator)
        ? one
        : sentence.quoted(one),
  )
  return `${sentence.fields[field]} ${sentence.operators[operator]} ${sentence.anyOf(shown)}`
}

function isDownloadSource(value: string): value is DownloadSource {
  return (DOWNLOAD_SOURCES as readonly string[]).includes(value)
}

/** A Kind condition's value by its file type's name, or Removed Type for a type removed since. */
export function kindLabel(id: string, fileTypes: readonly FileType[]): string {
  return findType(fileTypes, id)?.name ?? text.removedType
}

/** A rule's folder as it will be used: inside the download folder unless it's a full path ("D:\…" or "\\server\…"). */
export function shownFolder(folder: string, downloadFolder: string): string {
  if (!downloadFolder || /^([a-z]:[\\/]|[\\/]{2})/i.test(folder)) return folder
  return `${downloadFolder.replace(/[\\/]+$/, "")}\\${folder.replace(/^[\\/]+/, "")}`
}

/** A conditional override's destination path: absolute as-is, or resolved relative to the rule's base Save In folder
 * (or the download folder when base Save In is empty). */
export function shownOverrideFolder(overrideFolder: string, baseFolder: string, downloadFolder: string): string {
  const trimmed = overrideFolder.trim()
  if (/^([a-z]:[\\/]|[\\/]{2})/i.test(trimmed)) return trimmed
  const resolvedBase = baseFolder.trim() ? shownFolder(baseFolder.trim(), downloadFolder) : downloadFolder
  if (!resolvedBase) return trimmed
  if (!trimmed) return resolvedBase
  return `${resolvedBase.replace(/[\\/]+$/, "")}\\${trimmed.replace(/^[\\/]+/, "")}`
}

/** One conditional override's readable condition and resolved destination for a RuleRow summary. */
export function describeOverrideSummary(
  override: FolderOverride,
  baseFolder: string,
  downloadFolder: string,
  presets: readonly Preset[],
  fileTypes: readonly FileType[] = DEFAULT_FILE_TYPES,
): { condition: string; folder: string } {
  const condition =
    override.conditions.length > 0
      ? joinedConditions(override.conditions, presets, fileTypes)
      : text.sentence.every
  return {
    condition,
    folder: shownOverrideFolder(override.folder, baseFolder, downloadFolder),
  }
}
