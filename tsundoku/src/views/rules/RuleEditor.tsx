import { useRef, useState } from "react"
import { ArrowDown, ArrowUp, CaseSensitive, Check, CircleAlert, Loader2, Plus, Settings, Trash2, TriangleAlert, X } from "lucide-react"
import { pickFolder } from "../../api"
import { UNPACKING_CHOICES } from "../../archives"
import type { ConditionJoin } from "../../bindings/ConditionJoin"
import type { FolderOverride } from "../../bindings/FolderOverride"
import type { FolderRule } from "../../bindings/FolderRule"
import type { MissingValues } from "../../bindings/MissingValues"
import type { Preset } from "../../bindings/Preset"
import type { RuleCondition } from "../../bindings/RuleCondition"
import type { RuleField } from "../../bindings/RuleField"
import type { RuleOperator } from "../../bindings/RuleOperator"
import type { TakeBrowserAction } from "../../bindings/TakeBrowserAction"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { CookieSourceSelect } from "../../components/CookieSourceSelect"
import { Field, SelectInput, TextInput } from "../../components/Field"
import { IconButton } from "../../components/IconButton"
import { LinkButton } from "../../components/LinkButton"
import { PlaceholderButtons } from "../../components/PlaceholderButtons"
import { SITE_PLACEHOLDERS } from "../../placeholders"
import { DEFAULT_POST_FILE_NAME, PostNameInput } from "../../components/PostNameInput"
import { StatusMessage } from "../../components/StatusMessage"
import { SegmentedControl } from "../../components/SegmentedControl"
import { TagInput, type TagChoice } from "../../components/TagInput"
import { Tooltip } from "../../components/Tooltip"
import { classes } from "../../components/styles"
import type { ErrorDescription } from "../../errors"
import { useBrowserCookieSources, useBrowserStatus, useDownloadOptions, useFileTypes, useRuleSuggestions, useSupportedSites } from "../../queries"
import { useAppActions } from "../../navigation"
import { strings } from "../../strings"
import { RuleExamples } from "./RuleExamples"
import type { RuleEditorTab, RuleSaveStatus } from "./ruleEditing"
import {
  CATCH_ALL_RULE_ID,
  FOLDER_PLACEHOLDERS,
  RULE_FIELDS,
  SIZE_UNITS,
  newCondition,
  canPickPreset,
  capturedGroups,
  fieldSuggestions,
  isPicked,
  withRemovedTypes,
  hasCase,
  looksForTags,
  mindsCase,
  operatorLabel,
  operatorsFor,
  sizeParts,
  sizeUnitLabel,
  sizeValue,
  tagList,
  takesTagList,
  withOperator,
  type SizeUnit,
} from "./ruleLabels"

const text = strings.rules

/** A rule's Download Right Away: unset follows the rules above it, then Settings. */
type RightAwayChoice = "unset" | "on" | "off"

const RIGHT_AWAY_CHOICES: readonly { value: RightAwayChoice; label: string }[] = [
  { value: "unset", label: text.leaveAsIs },
  { value: "on", label: text.on },
  { value: "off", label: text.off },
]

/** A rule's Seed Torrents: unset follows the rules above it, then Settings → Torrents. */
const SEED_CHOICES: readonly { value: RightAwayChoice; label: string }[] = [
  { value: "unset", label: text.leaveAsIs },
  { value: "on", label: text.seed },
  { value: "off", label: text.dontSeed },
]

type RemoteZipChoice = "unset" | "inspect" | "whole"

/** A rule's Remote ZIP Archives override: unset follows Settings → Archives. */
const REMOTE_ZIP_CHOICES: readonly { value: RemoteZipChoice; label: string }[] = [
  { value: "unset", label: text.inspectRemoteZipChoices.unset },
  { value: "inspect", label: text.inspectRemoteZipChoices.inspect },
  { value: "whole", label: text.inspectRemoteZipChoices.whole },
]

/** A rule's Take Browser Downloads: unset follows the rules above it, then Settings; take, adopt once finished, or leave. */
type TakeBrowserChoice = "unset" | TakeBrowserAction

const TAKE_BROWSER_CHOICES: readonly { value: TakeBrowserChoice; label: string }[] = [
  { value: "unset", label: text.leaveAsIs },
  { value: "take", label: text.takeBrowserChoices.take },
  { value: "adopt", label: text.takeBrowserChoices.adopt },
  { value: "leave", label: text.takeBrowserChoices.leave },
]

/** The tab last picked, kept while the app runs so the next rule opened shows it too. */
let lastTab: RuleEditorTab = "basic"

const MISSING_VALUE_CHOICES: readonly { value: MissingValues; label: string }[] = [
  { value: "standIn", label: text.missingValueChoices.standIn },
  { value: "leaveOut", label: text.missingValueChoices.leaveOut },
]

interface RuleEditorProps {
  draft: FolderRule
  /** The rule's place in the list, from 1. */
  number: number
  presets: readonly Preset[]
  defaultPresetId: string
  /** Closing or Undo is waiting on the saves in line. */
  saving: boolean
  /** Why the core refused the rule, unless it's only not finished yet (that's in `status`). */
  error: ErrorDescription | null
  status: RuleSaveStatus
  /** The tab holding the field the last refusal is about (`tabOfRuleError`), marked while the other tab is open. */
  errorTab: RuleEditorTab | null
  /** Whether Undo has something to take back: the rule differs from how it was when opened, or it's new. */
  canUndo: boolean
  onChange: (draft: FolderRule) => void
  onUndo: () => void
  onClose: () => void
}

/** One rule's conditions and what it does (its folder, the preset videos start with, Download Right Away, unpacking),
 * saved as it's edited (`RulesView`): its save status says how that goes, Undo takes it back to how it was when opened
 * (a new rule goes), and its × at the top right, or Escape, closes it. Two tabs left of its heading split its fields:
 * Basic (the name, the conditions, Save In, File Name and examples from the history) and Advanced (the rest), the last one picked kept for the
 * next rule while the app runs; the error and the save status show under both. The catch-all has no conditions, only a
 * folder, and Missing Values on Advanced. A manual rule's conditions are its Conditions rather than When, since they
 * only fill its placeholders, and it has no Download Right Away. */
export function RuleEditor({
  draft,
  number,
  presets,
  defaultPresetId,
  saving,
  error,
  status,
  errorTab,
  canUndo,
  onChange,
  onUndo,
  onClose,
}: RuleEditorProps) {
  const { data: supportedSites } = useSupportedSites()
  const { data: knownValues } = useRuleSuggestions()
  const siteNames = supportedSites?.sites.map((site) => site.name) ?? []
  const fileTypes = useFileTypes()
  const suggestionsFor = (condition: RuleCondition) =>
    withRemovedTypes(fieldSuggestions(condition.field, knownValues, siteNames, presets, fileTypes), condition)
  const folderInput = useRef<HTMLInputElement>(null)
  const { data: downloadOptions } = useDownloadOptions()
  const settingsPostName = downloadOptions?.postFileName.trim() || DEFAULT_POST_FILE_NAME
  const isCatchAll = draft.id === CATCH_ALL_RULE_ID
  const { placeholders, hints: placeholderHints } = folderPlaceholders(draft.conditions)
  // The rule's own placeholders, after Settings' ones in its file name: `{1}`, `{2}`… and `{tag}`.
  const capturedPlaceholders = placeholders.filter((placeholder) => /^\d$/.test(placeholder) || placeholder === "tag")
  const [tab, setTab] = useState<RuleEditorTab>(lastTab)
  const overrides = draft.folderOverrides ?? []
  const update = (changes: Partial<FolderRule>) => onChange({ ...draft, ...changes })
  const setCondition = (index: number, condition: RuleCondition) =>
    update({ conditions: draft.conditions.map((existing, at) => (at === index ? condition : existing)) })
  const setOverrides = (next: FolderOverride[]) =>
    update({ folderOverrides: next.length > 0 ? next : undefined })
  const setOverride = (index: number, branch: FolderOverride) =>
    setOverrides(overrides.map((existing, at) => (at === index ? branch : existing)))
  const moveOverride = (from: number, by: -1 | 1) => {
    const to = from + by
    if (to < 0 || to >= overrides.length) return
    const next = [...overrides]
    const [moved] = next.splice(from, 1)
    next.splice(to, 0, moved)
    setOverrides(next)
  }

  async function chooseFolder() {
    const folder = await pickFolder(text.chooseFolderTitle)
    if (folder) update({ folder })
  }

  return (
    <Card
      className="flex flex-col gap-4 p-4"
      // Escape closes it, unless what has the focus used it (a field's list of suggestions closing).
      onKeyDown={(event) => {
        if (event.key !== "Escape" || event.defaultPrevented) return
        event.preventDefault()
        onClose()
      }}
    >
      {/* The tabs come first, so they stay put whatever the rule's name. */}
      <div className="flex items-center gap-3">
        <SegmentedControl
          label={text.tabs.label}
          options={[
            tabOption("basic", text.tabs.basic, errorTab === "basic" && tab !== "basic"),
            tabOption("advanced", text.tabs.advanced, errorTab === "advanced" && tab !== "advanced"),
          ]}
          value={tab}
          onChange={(picked) => {
            lastTab = picked
            setTab(picked)
          }}
        />
        <p className="min-w-0 flex-1 font-semibold break-words">{draft.name.trim() || text.number(number)}</p>
        <IconButton label={text.close} icon={X} disabled={saving} onClick={onClose} />
      </div>
      {tab === "basic" ? (
        <>
          <Field label={text.name} htmlFor="rule-name">
            <TextInput
              id="rule-name"
              className="max-w-sm"
              placeholder={text.number(number)}
              value={draft.name}
              onChange={(event) => update({ name: event.target.value })}
            />
          </Field>
          {isCatchAll ? (
            <Field label={text.when}>
              <p className="text-fg-secondary">{text.catchAllWhen}</p>
            </Field>
          ) : (
            <Field label={draft.manual ? text.conditions : text.when}>
              <div className="flex flex-col gap-2">
                {draft.conditions.map((condition, index) => (
                  <ConditionRow
                    // Conditions have no ID of their own, and their inputs are controlled, so their place will do.
                    key={index}
                    condition={condition}
                    first={index === 0}
                    suggestions={suggestionsFor(condition)}
                    defaultPresetId={defaultPresetId}
                    onChange={(changed) => setCondition(index, changed)}
                    onRemove={() => update({ conditions: draft.conditions.filter((_, at) => at !== index) })}
                  />
                ))}
                <div>
                  <Button
                    size="sm"
                    variant="ghost"
                    tabIndex={-1}
                    onClick={() => update({ conditions: [...draft.conditions, newCondition("site", defaultPresetId)] })}
                  >
                    <Plus size={14} />
                    {text.addCondition}
                  </Button>
                </div>
              </div>
            </Field>
          )}
          <Field label={text.saveIn} htmlFor="rule-folder">
            <div className="flex flex-col gap-2">
              <div className="flex gap-2">
                <TextInput
                  ref={folderInput}
                  id="rule-folder"
                  className="flex-1 font-mono"
                  value={draft.folder}
                  onChange={(event) => update({ folder: event.target.value })}
                />
                <Button tabIndex={-1} onClick={() => void chooseFolder()}>
                  {text.chooseFolder}
                </Button>
              </div>
              <PlaceholderButtons
                input={folderInput}
                value={draft.folder}
                placeholders={placeholders}
                hints={placeholderHints}
                sites={SITE_PLACEHOLDERS}
                onChange={(folder) => update({ folder })}
              />
            </div>
          </Field>
          <div className="flex flex-col gap-2">
            {overrides.length > 0 && (
              <>
                <div className="flex flex-wrap items-baseline justify-between gap-2">
                  <span className="text-sm font-medium">{text.conditionalFolders}</span>
                  <span className="text-xs text-fg-muted">{text.conditionalFoldersHint}</span>
                </div>
                <div className="flex flex-col gap-2">
                  {overrides.map((branch, index) => (
                    <ConditionalFolderCard
                      key={index}
                      index={index}
                      total={overrides.length}
                      branch={branch}
                      ruleConditions={draft.conditions}
                      defaultPresetId={defaultPresetId}
                      suggestionsFor={suggestionsFor}
                      onChange={(changed) => setOverride(index, changed)}
                      onMove={(by) => moveOverride(index, by)}
                      onRemove={() => setOverrides(overrides.filter((_, at) => at !== index))}
                    />
                  ))}
                </div>
              </>
            )}
            <div>
              <Button
                size="sm"
                variant="ghost"
                tabIndex={-1}
                onClick={() =>
                  setOverrides([
                    ...overrides,
                    { conditions: [newCondition("kind", defaultPresetId)], folder: "" },
                  ])
                }
              >
                <Plus size={14} />
                {text.addConditionalFolder}
              </Button>
            </div>
          </div>
          {!isCatchAll && (
            <Field label={text.fileName} htmlFor="rule-file-name">
              <PostNameInput
                id="rule-file-name"
                value={draft.fileName}
                onChange={(fileName) => update({ fileName })}
                emptyName={settingsPostName}
                placeholder={text.usingDefault}
                extraPlaceholders={capturedPlaceholders}
                extraHints={placeholderHints}
                ruleFolder={draft.folder}
              />
            </Field>
          )}
          <RuleExamples draft={draft} />
        </>
      ) : (
        <>
          <Field label={text.missingValues}>
            <SegmentedControl
              label={text.missingValues}
              options={MISSING_VALUE_CHOICES}
              value={draft.missingValues}
              onChange={(missingValues) => update({ missingValues })}
            />
          </Field>
          {!isCatchAll && <RuleActions draft={draft} presets={presets} onChange={update} />}
        </>
      )}
      {error && <StatusMessage tone="danger" {...error} />}
      <div className="flex items-center gap-3">
        <SaveStatus status={status} />
        <Button variant="ghost" disabled={saving || !canUndo} onClick={onUndo}>
          {text.undo}
        </Button>
      </div>
    </Card>
  )
}

/** A tab, with a red dot and a hover text while a field on it keeps the rule from being saved. */
function tabOption(value: RuleEditorTab, label: string, marked: boolean) {
  return { value, label, marked, hint: marked ? text.tabs.marked : undefined }
}

/** How saving the rule goes, in 12 px: muted while there's nothing to report or it went well (with a green check once
 * saved), in the warning color while the rule isn't finished, in red when it's refused for another reason. */
export function SaveStatus({ status }: { status: RuleSaveStatus }) {
  const words = text.saveStatus
  const shown =
    status.kind === "saving"
      ? { icon: <Loader2 size={14} className="shrink-0 animate-spin" />, label: words.saving, tone: "text-fg-muted" }
      : status.kind === "saved"
        ? { icon: <Check size={14} className="shrink-0 text-success" />, label: words.saved, tone: "text-fg-muted" }
        : status.kind === "unfinished"
          ? {
              icon: <TriangleAlert size={14} className="shrink-0" />,
              label: words.unfinished[status.reason],
              tone: "text-warning",
            }
          : status.kind === "refused"
            ? { icon: <CircleAlert size={14} className="shrink-0" />, label: words.refused, tone: "text-danger" }
            : { icon: null, label: words.idle, tone: "text-fg-muted" }
  return (
    <p role="status" aria-live="polite" className={classes("flex min-w-0 flex-1 items-center gap-1.5 text-xs", shown.tone)}>
      {shown.icon}
      {shown.label}
    </p>
  )
}

/** At the start of a condition's row, after the first: AND or OR, how it joins the one above, which a click switches. */
function JoinButton({ join, onToggle }: { join: ConditionJoin; onToggle: () => void }) {
  return (
    <Tooltip label={text.joinHint[join]}>
      <Button size="sm" tabIndex={-1} aria-label={text.joinHint[join]} className="w-full justify-center" onClick={onToggle}>
        {text.join[join]}
      </Button>
    </Tooltip>
  )
}

interface RuleActionsProps {
  draft: FolderRule
  presets: readonly Preset[]
  onChange: (changes: Partial<FolderRule>) => void
}

/** What a rule does besides picking a folder: the preset matching videos start with, Download Right Away (not for a
 * manual rule, applied once copied links are decided), whether and where archives are unpacked, whether torrents
 * seed once complete (not for a folder another app takes files from), and their Torrent Folder (TSUN-083). A rule that checks
 * the kind or the preset can't pick the preset, so Start As is off for it, or says why it can't stay. */
function RuleActions({ draft, presets, onChange }: RuleActionsProps) {
  const { navigate } = useAppActions()
  const { data: browserStatus } = useBrowserStatus()
  const { data: cookieSources = [] } = useBrowserCookieSources()
  const presetAllowed = canPickPreset(draft.conditions, draft.folderOverrides)
  const presetMissing = draft.presetId !== null && !presets.some((preset) => preset.id === draft.presetId)
  const rightAway: RightAwayChoice = draft.downloadRightAway === null ? "unset" : draft.downloadRightAway ? "on" : "off"
  const chooseTorrentFolder = async () => {
    const folder = await pickFolder(text.chooseTorrentFolderTitle)
    if (folder) onChange({ torrentFolder: folder })
  }
  return (
    <>
      <Field
        label={text.startAs}
        hint={presetAllowed ? undefined : text.startAsUnavailable}
        error={!presetAllowed && draft.presetId !== null ? text.startAsUnavailable : undefined}
        htmlFor="rule-preset"
      >
        <SelectInput
          id="rule-preset"
          className="self-start"
          value={draft.presetId ?? ""}
          disabled={!presetAllowed && draft.presetId === null}
          onChange={(event) => onChange({ presetId: event.target.value || null })}
        >
          <option value="">{text.leaveAsIs}</option>
          {presets.map((preset) => (
            <option key={preset.id} value={preset.id}>
              {preset.name}
            </option>
          ))}
          {presetMissing && <option value={draft.presetId ?? ""}>{text.deletedPreset}</option>}
        </SelectInput>
      </Field>
      {!draft.manual && (
        <>
          <Field label={text.downloadRightAway}>
            <SegmentedControl
              label={text.downloadRightAway}
              options={RIGHT_AWAY_CHOICES}
              value={rightAway}
              onChange={(choice) => onChange({ downloadRightAway: choice === "unset" ? null : choice === "on" })}
            />
          </Field>
          <Field
            label={text.takeBrowserDownloads}
            hint={
              draft.takeBrowser
                ? text.takeBrowserHints[draft.takeBrowser]
                : browserStatus && text.takeBrowserHints.unset(text.takeBrowserChoices[browserStatus.take])
            }
          >
            <SegmentedControl
              label={text.takeBrowserDownloads}
              options={TAKE_BROWSER_CHOICES}
              value={draft.takeBrowser ?? "unset"}
              onChange={(choice) => onChange({ takeBrowser: choice === "unset" ? undefined : choice })}
            />
          </Field>
          <div className="-mt-3">
            <LinkButton
              icon={Settings}
              label={text.openBrowserSettings}
              onClick={() => navigate("settings", "settings-browser")}
            />
          </div>
        </>
      )}
      <Field label={text.unpackArchives}>
        <SegmentedControl
          label={text.unpackArchives}
          options={UNPACKING_CHOICES}
          value={draft.unpack ?? "default"}
          onChange={(choice) => onChange({ unpack: choice === "default" ? null : choice })}
        />
      </Field>
      <Field label={text.inspectRemoteZip} hint={text.inspectRemoteZipHint}>
        <SegmentedControl
          label={text.inspectRemoteZip}
          options={REMOTE_ZIP_CHOICES}
          value={draft.inspectRemoteZip === undefined ? "unset" : draft.inspectRemoteZip ? "inspect" : "whole"}
          onChange={(choice) =>
            onChange({ inspectRemoteZip: choice === "unset" ? undefined : choice === "inspect" })
          }
        />
      </Field>
      <Field label={text.seedTorrents} hint={text.seedTorrentsHint}>
        <SegmentedControl
          label={text.seedTorrents}
          options={SEED_CHOICES}
          value={draft.seed === undefined ? "unset" : draft.seed ? "on" : "off"}
          onChange={(choice) => onChange({ seed: choice === "unset" ? undefined : choice === "on" })}
        />
      </Field>
      <Field label={text.torrentFolder} hint={text.torrentFolderHint} htmlFor="rule-torrent-folder">
        <div className="flex gap-2">
          <TextInput
            id="rule-torrent-folder"
            className="flex-1 font-mono"
            placeholder={text.torrentFolderPlaceholder}
            value={draft.torrentFolder ?? ""}
            onChange={(event) => onChange({ torrentFolder: event.target.value || undefined })}
          />
          <Button tabIndex={-1} onClick={() => void chooseTorrentFolder()}>
            {text.chooseFolder}
          </Button>
        </div>
      </Field>
      {(cookieSources.length > 0 || draft.cookiesFrom !== undefined) && (
        <Field label={text.cookiesFrom} hint={text.cookiesFromHint} htmlFor="rule-cookies-from">
          <CookieSourceSelect
            id="rule-cookies-from"
            className="self-start"
            defaultLabel={strings.cookieSources.leaveAsIs}
            value={draft.cookiesFrom ?? null}
            cookieSources={cookieSources}
            onChange={(next) => onChange({ cookiesFrom: next ?? undefined })}
          />
        </Field>
      )}
    </>
  )
}

interface ConditionRowProps {
  condition: RuleCondition
  /** The first condition has no AND or OR before it. */
  first: boolean
  /** The values its field offers (`fieldSuggestions`); for a kind, a source or a preset, the only ones it takes. */
  suggestions: readonly TagChoice[]
  defaultPresetId: string
  /** Optional subset of rule fields this condition offers; defaults to `RULE_FIELDS`. */
  fields?: readonly RuleField[]
  onChange: (condition: RuleCondition) => void
  onRemove: () => void
}

function ConditionalFolderCard({
  index,
  total,
  branch,
  ruleConditions,
  defaultPresetId,
  suggestionsFor,
  onChange,
  onMove,
  onRemove,
}: {
  index: number
  total: number
  branch: FolderOverride
  ruleConditions: readonly RuleCondition[]
  defaultPresetId: string
  suggestionsFor: (condition: RuleCondition) => readonly TagChoice[]
  onChange: (branch: FolderOverride) => void
  onMove: (by: -1 | 1) => void
  onRemove: () => void
}) {
  const folderInput = useRef<HTMLInputElement>(null)
  const { placeholders, hints } = folderPlaceholders(branch.conditions, ruleConditions)
  const chooseBranchFolder = async () => {
    const folder = await pickFolder(text.chooseFolderTitle)
    if (folder) onChange({ ...branch, folder })
  }
  const setCondition = (at: number, changed: RuleCondition) =>
    onChange({
      ...branch,
      conditions: branch.conditions.map((existing, pos) => (pos === at ? changed : existing)),
    })

  return (
    <div className="flex flex-col gap-2.5 rounded-lg border border-line bg-surface/60 p-3">
      <div className="flex items-center gap-2">
        <span className="flex-1 text-xs font-medium text-fg-secondary">{text.conditionalFolderWhen(index + 1)}</span>
        <IconButton
          label={text.conditionalFolderMoveUp}
          icon={ArrowUp}
          disabled={index === 0}
          onClick={() => onMove(-1)}
        />
        <IconButton
          label={text.conditionalFolderMoveDown}
          icon={ArrowDown}
          disabled={index === total - 1}
          onClick={() => onMove(1)}
        />
        <IconButton label={text.conditionalFolderRemove} icon={Trash2} onClick={onRemove} />
      </div>
      <div className="flex flex-col gap-2">
        {branch.conditions.map((condition, condIndex) => (
          <ConditionRow
            key={condIndex}
            condition={condition}
            first={condIndex === 0}
            suggestions={suggestionsFor(condition)}
            defaultPresetId={defaultPresetId}
            onChange={(changed) => setCondition(condIndex, changed)}
            onRemove={() =>
              onChange({
                ...branch,
                conditions: branch.conditions.filter((_, pos) => pos !== condIndex),
              })
            }
          />
        ))}
        <div>
          <Button
            size="sm"
            variant="ghost"
            tabIndex={-1}
            onClick={() =>
              onChange({
                ...branch,
                conditions: [...branch.conditions, newCondition("kind", defaultPresetId)],
              })
            }
          >
            <Plus size={14} />
            {text.addCondition}
          </Button>
        </div>
      </div>
      <div className="flex flex-col gap-2">
        <div className="flex gap-2">
          <TextInput
            ref={folderInput}
            aria-label={`${text.conditionalFolderWhen(index + 1)} ${text.conditionalFolderSaveIn}`}
            className="flex-1 font-mono"
            placeholder={text.conditionalFolderPlaceholder}
            value={branch.folder}
            onChange={(event) => onChange({ ...branch, folder: event.target.value })}
          />
          <Button tabIndex={-1} onClick={() => void chooseBranchFolder()}>
            {text.chooseFolder}
          </Button>
        </div>
        <PlaceholderButtons
          input={folderInput}
          value={branch.folder}
          placeholders={placeholders}
          hints={hints}
          sites={SITE_PLACEHOLDERS}
          onChange={(folder) => onChange({ ...branch, folder })}
        />
      </div>
    </div>
  )
}

/** The folder's placeholders, then `{tag}` when a condition looks for tags, and `{1}`, `{2}`… for the groups
 * captured by `conditions` (or `fallbackConditions` when a conditional Save In branch inherits the rule's captures). */
function folderPlaceholders(
  conditions: readonly RuleCondition[],
  fallbackConditions: readonly RuleCondition[] = [],
): {
  placeholders: string[]
  hints: Record<string, string>
} {
  const groupCount = capturedGroups(conditions) || capturedGroups(fallbackConditions)
  const groups = Array.from({ length: groupCount }, (_, index) => String(index + 1))
  const hasTags = looksForTags(conditions) || looksForTags(fallbackConditions)
  return {
    placeholders: [...FOLDER_PLACEHOLDERS, ...(hasTags ? ["tag"] : []), ...groups],
    hints: {
      ...text.placeholderHints,
      ...Object.fromEntries(groups.map((group) => [group, text.capturedHint(group)])),
    },
  }
}

/** What to check, how to compare it, and what to compare it to: a list of values as tags, with those its field offers
 * (a kind or a preset only from those), or for Matches one pattern, or a size. Picking another field starts the
 * condition over. */
export function ConditionRow({
  condition,
  first,
  suggestions,
  defaultPresetId,
  fields = RULE_FIELDS,
  onChange,
  onRemove,
}: ConditionRowProps) {
  const { field, operator, value } = condition
  const setValue = (changed: string) => onChange({ ...condition, value: changed })

  return (
    <div className="grid grid-cols-[3.5rem_8rem_9.5rem_minmax(0,1fr)_auto_auto] items-center gap-2">
      {first ? (
        // Keeps the first condition lined up with the ones after it.
        <span />
      ) : (
        <JoinButton
          join={condition.join}
          onToggle={() => onChange({ ...condition, join: condition.join === "all" ? "any" : "all" })}
        />
      )}
      <SelectInput
        aria-label={text.field}
        data-tooltip={text.field}
        value={field}
        onChange={(event) =>
          onChange({ ...newCondition(event.target.value as RuleField, defaultPresetId), join: condition.join })
        }
      >
        {fields.map((option) => (
          <option key={option} value={option}>
            {text.fields[option]}
          </option>
        ))}
      </SelectInput>
      <SelectInput
        aria-label={text.operator}
        data-tooltip={text.operator}
        value={operator}
        onChange={(event) => onChange(withOperator(condition, event.target.value as RuleOperator))}
      >
        {operatorsFor(field).map((option) => (
          <option key={option} value={option}>
            {operatorLabel(field, option)}
          </option>
        ))}
      </SelectInput>
      {field === "size" ? (
        <SizeInput value={value} onChange={setValue} />
      ) : takesTagList(condition) ? (
        <TagInput
          label={text.value}
          values={tagList(value)}
          placeholder={valuesPlaceholder(field)}
          removeLabel={text.removeTag}
          suggestions={suggestions}
          onlySuggestions={isPicked(field)}
          splitOnComma
          onChange={(values) => setValue(values.join("\n"))}
        />
      ) : (
        <TextInput
          aria-label={text.value}
          className="font-mono"
          placeholder={text.placeholders.pattern}
          value={value}
          onChange={(event) => setValue(event.target.value)}
        />
      )}
      {!hasCase(field) ? (
        // Values picked from a list, and sizes, have no case to match.
        <span className="size-8" />
      ) : (
        <IconButton
          label={mindsCase(condition) ? text.ignoreCase : text.matchCase}
          icon={CaseSensitive}
          variant={mindsCase(condition) ? "secondary" : "ghost"}
          className={mindsCase(condition) ? "text-accent" : undefined}
          tabIndex={-1}
          aria-pressed={mindsCase(condition)}
          onClick={() => onChange({ ...condition, caseSensitive: !condition.caseSensitive })}
        />
      )}
      <IconButton label={text.removeCondition} icon={Trash2} tabIndex={-1} onClick={onRemove} />
    </div>
  )
}

/** What a list of values asks for while it's empty, or after its tags. */
function valuesPlaceholder(field: Exclude<RuleField, "size">): string {
  return field === "tags" ? text.placeholders.tagList : text.placeholders[field]
}

/** A Size condition's value: its number, then its unit (KB to TB), kept together as "30 GB". */
function SizeInput({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const { amount, unit } = sizeParts(value)
  return (
    <div className="flex gap-2">
      <TextInput
        aria-label={text.sizeAmount}
        inputMode="decimal"
        className="w-24 text-right tabular-nums"
        placeholder={text.sizeAmount}
        value={amount}
        onChange={(event) => onChange(sizeValue(event.target.value, unit))}
      />
      <SelectInput
        aria-label={text.sizeUnit}
        value={unit}
        onChange={(event) => onChange(sizeValue(amount, event.target.value as SizeUnit))}
      >
        {SIZE_UNITS.map((option) => (
          <option key={option} value={option}>
            {sizeUnitLabel(option)}
          </option>
        ))}
      </SelectInput>
    </div>
  )
}
