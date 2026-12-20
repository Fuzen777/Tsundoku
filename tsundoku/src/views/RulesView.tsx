import { useCallback, useEffect, useRef, useState, type DragEvent, type ReactNode } from "react"
import { useQueryClient } from "@tanstack/react-query"
import { ArrowDown, ArrowUp, Copy, FolderTree, GripVertical, Pencil, Plus, Search } from "lucide-react"
import { confirmWithUser, queryKeys, saveFolderRules, saveSkipRules } from "../api"
import { useChapters, type Chapter } from "../chapters"
import { middleClickClearProps } from "../middleClickClear"
import type { FileType } from "../bindings/FileType"
import type { FolderRule } from "../bindings/FolderRule"
import type { Preset } from "../bindings/Preset"
import type { RuleField } from "../bindings/RuleField"
import type { SkipRule } from "../bindings/SkipRule"
import type { SkipRules } from "../bindings/SkipRules"
import { Button } from "../components/Button"
import { Card } from "../components/Card"
import { EmptyState } from "../components/EmptyState"
import { TextInput } from "../components/Field"
import { HelpMenu, type HelpTopic } from "../components/HelpMenu"
import { IconButton } from "../components/IconButton"
import { Menu, type MenuItem } from "../components/Menu"
import { Page } from "../components/Page"
import { Section } from "../components/Section"
import { SegmentedControl } from "../components/SegmentedControl"
import { StatusMessage } from "../components/StatusMessage"
import { Tooltip } from "../components/Tooltip"
import { classes } from "../components/styles"
import { describeRuleError, type ErrorDescription } from "../errors"
import { joinDetails } from "../format"
import { useAppActions, type RulesTarget } from "../navigation"
import {
  refreshDestinations,
  useBrowserCookieSources,
  useDefaultDownloadFolder,
  useDownloadOptions,
  useFileTypes,
  useFolderRules,
  usePresets,
  useSkipRules,
} from "../queries"
import { scrollWithin } from "../scrollWithin"
import { strings } from "../strings"
import { useOpenDownloadFolder } from "../useOpenDownloadFolder"
import { RuleEditor } from "./rules/RuleEditor"
import { RuleTester } from "./rules/RuleTester"
import { SkipRuleCard, SkipRuleEditor } from "./rules/SkipRuleEditor"
import {
  RULE_FILTERS,
  countRulesByFilter,
  matchesRuleFilter,
  matchesRuleSearch,
  matchesSkipRuleFilter,
  matchesSkipRuleSearch,
  type RuleFilter,
} from "./rules/ruleFilters"
import {
  AUTOSAVE_DELAY_MS,
  insertIndexForNewRule,
  isUnfinishedRule,
  resolveRuleIndexById,
  ruleSaveStatus,
  runAfterClosingEditor,
  sameRule,
  tabOfRuleError,
  withDraft,
  withUndone,
  type Editing,
  type RuleSaveResult,
} from "./rules/ruleEditing"
import {
  BROWSER_LEAVE_FIELDS,
  CATCH_ALL_RULE_ID,
  CLIPBOARD_SKIP_FIELDS,
  RULES_SECTION_IDS,
  copyOfRule,
  describeActions,
  describeConditions,
  describeManualConditions,
  describeOverrideSummary,
  movedRule,
  newRule,
  ruleLabel,
  shownFolder,
} from "./rules/ruleLabels"

const text = strings.rules

type SkipRuleKey = keyof SkipRules

interface EditingSkip {
  which: SkipRuleKey
  draft: SkipRule
  opened: SkipRule
  key: number
}

const DEFAULT_SKIP_RULES: SkipRules = {
  skipClipboard: { enabled: true, conditions: [] },
  leaveBrowser: { enabled: true, conditions: [] },
}

function sameSkipRule(first: SkipRule, second: SkipRule): boolean {
  return JSON.stringify(first) === JSON.stringify(second)
}

/** The element holding the rule editor, which Add Rule from Link… scrolls into view. */
const RULE_EDITOR_ID = "rule-editor"

/** The type a dragged rule carries, so the window's drop of links ignores it (it takes text, links and files). */
const RULE_DRAG_TYPE = "application/x-tsundoku-rule"

/** What saving a rule as it's edited keeps track of: the draft last sent to be saved (as JSON, `null` before any for
 * a new rule), whether that save was refused, and the saves in line, which run one at a time. */
interface Autosave {
  sent: string | null
  refused: boolean
  queue: Promise<unknown>
}

/** The folder rules, in two lists: the automatic ones, where the last that matches decides, then the manual ones, only
 * ever applied by hand (Apply a Rule…). Each is a sentence with its folder. One rule is edited at a time, saved a moment
 * after each change once the core takes it, its save status saying how that goes (a rule not finished yet says why it
 * isn't saved yet; another mistake says so in full): Undo takes it back to how it was when opened (a new rule goes),
 * and closing it (its × or Escape) saves what's left, asking first when the rule can't be saved, as it would then keep
 * its last saved version (a new rule never saved goes). Moving (with
 * its arrows or by dragging its grip, within its list), turning off, moving to the other list and deleting save at
 * once. Duplicate opens a copy as a new rule just below the original, saved like any new one. The
 * catch-all stays first, so every other rule overrides it: it can't be moved, duplicated or deleted, and new rules go
 * at the bottom of their list. The core keeps the manual rules after the others, so each list is a run of the rules. The
 * two lists are the view's chapters in the sidebar, with how many rules each holds. */
export function RulesView({ target = null }: { target?: RulesTarget | null }) {
  const queryClient = useQueryClient()
  const { navigate } = useAppActions()
  const { data: rules } = useFolderRules()
  const { data: skipRules } = useSkipRules()
  const { data: presetsOverview } = usePresets()
  const { data: options } = useDownloadOptions()
  const { data: defaultFolder } = useDefaultDownloadFolder()
  const fileTypes = useFileTypes()
  const [filter, setFilter] = useState<RuleFilter>(() => target?.filter ?? "all")
  const [search, setSearch] = useState("")
  const [pendingDraft, setPendingDraft] = useState<FolderRule | null>(() => target?.draftRule ?? null)
  const [pendingEditRuleNumber, setPendingEditRuleNumber] = useState<number | null>(() => target?.editRuleNumber ?? null)
  const [pendingEditSkip, setPendingEditSkip] = useState<SkipRuleKey | null>(() => target?.editSkipRule ?? null)
  const [testerLink, setTesterLink] = useState<string | null>(() => target?.testLink ?? null)
  const [testerLinkKey, setTesterLinkKey] = useState<number>(() => (target?.testLink ? 1 : 0))
  const [lastTarget, setLastTarget] = useState<RulesTarget | null>(target)
  const [editorSeq, setEditorSeq] = useState(0)
  const [editing, setEditing] = useState<Editing | null>(null)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<ErrorDescription | null>(null)
  // Saving the rule edited: closing or Undo waiting on it, and what the core refused of it (unless it's only not
  // finished yet, which the save status says).
  const [finishing, setFinishing] = useState(false)
  const [editError, setEditError] = useState<ErrorDescription | null>(null)
  // The rule edited's save status: whether it was edited since it opened, whether a change waits for its moment, a
  // save runs, and how the last one went.
  const [touched, setTouched] = useState(false)
  const [waiting, setWaiting] = useState(false)
  const [autosaving, setAutosaving] = useState(false)
  const [saveResult, setSaveResult] = useState<RuleSaveResult>({ kind: "none" })
  if (target !== lastTarget) {
    setLastTarget(target)
    if (target) {
      setFilter(target.filter)
      setSearch("")
      setPendingDraft(target.draftRule ?? null)
      setPendingEditRuleNumber(target.editRuleNumber ?? null)
      setPendingEditSkip(target.editSkipRule ?? null)
      if (target.testLink) {
        setTesterLink(target.testLink)
        setTesterLinkKey((current) => current + 1)
      }
    }
  }
  if (pendingDraft && rules) {
    const firstManual = rules.findIndex((rule) => rule.manual)
    const index = pendingDraft.manual ? rules.length : firstManual < 0 ? rules.length : firstManual
    const nextKeySeq = editorSeq + 1
    setPendingDraft(null)
    setEditorSeq(nextKeySeq)
    setError(null)
    setEditError(null)
    setTouched(false)
    setWaiting(false)
    setSaveResult({ kind: "none" })
    setEditing({ index, draft: pendingDraft, isNew: true, opened: null, key: -nextKeySeq })
  }
  if (pendingEditRuleNumber !== null && rules) {
    const index = pendingEditRuleNumber - 1
    const existing = rules[index]
    setPendingEditRuleNumber(null)
    if (existing) {
      const nextKeySeq = editorSeq + 1
      setEditorSeq(nextKeySeq)
      setError(null)
      setEditError(null)
      setTouched(false)
      setWaiting(false)
      setSaveResult({ kind: "none" })
      setEditing({ index, draft: existing, isNew: false, opened: existing, key: -nextKeySeq })
    }
  }
  const lastSkipTargetKey = useRef<number | null>(null)
  // The rule edited as last rendered, for saves that run later; what saving it has done; the next editor's key.
  const latest = useRef<Editing | null>(null)
  const autosave = useRef<Autosave>({ sent: null, refused: false, queue: Promise.resolve() })
  const nextKey = useRef(0)
  const lastDraftKey = useRef<number | null>(null)
  const revealTarget = useRef<string | null>(null)
  const [editingSkip, setEditingSkip] = useState<EditingSkip | null>(null)
  const [skipFinishing, setSkipFinishing] = useState(false)
  const [skipEditError, setSkipEditError] = useState<ErrorDescription | null>(null)
  const [skipTouched, setSkipTouched] = useState(false)
  const [skipWaiting, setSkipWaiting] = useState(false)
  const [skipAutosaving, setSkipAutosaving] = useState(false)
  const [skipSaveResult, setSkipSaveResult] = useState<RuleSaveResult>({ kind: "none" })
  const latestSkip = useRef<EditingSkip | null>(null)
  const skipAutosave = useRef<Autosave>({ sent: null, refused: false, queue: Promise.resolve() })
  if (pendingEditSkip !== null && skipRules) {
    const current = skipRules[pendingEditSkip]
    const nextKeySeq = editorSeq + 1
    setPendingEditSkip(null)
    setEditorSeq(nextKeySeq)
    setError(null)
    setSkipEditError(null)
    setSkipTouched(false)
    setSkipWaiting(false)
    setSkipSaveResult({ kind: "none" })
    setEditingSkip({ which: pendingEditSkip, draft: current, opened: current, key: -nextKeySeq })
  }
  // While a rule is dragged: its place, and where it would go (before the rule at `before`, or at the end).
  const [dragged, setDragged] = useState<number | null>(null)
  const [dropBefore, setDropBefore] = useState<number | null>(null)
  const openFolder = useOpenDownloadFolder()
  const trimmedSearch = search.trim()
  const isFiltered = filter !== "all" || trimmedSearch !== ""
  const clearFilter = () => {
    setFilter("all")
    setSearch("")
  }
  const presets = presetsOverview?.presets ?? []
  const chapterList = rulesChapters(rules, skipRules ?? DEFAULT_SKIP_RULES, {
    filter,
    search: trimmedSearch,
    presets,
    fileTypes,
    editing,
    editingSkip,
  })
  const { scrollRef, markShown } = useChapters({ view: "rules", chapters: chapterList })

  /** Takes a list the core saved: the view, the preview card and Pending (which say which rule decides) follow it. */
  const applySaved = useCallback(
    (saved: FolderRule[]) => {
      queryClient.setQueryData(queryKeys.folderRules, saved)
      refreshDestinations(queryClient)
      void queryClient.invalidateQueries({ queryKey: queryKeys.rulePreset })
      void queryClient.invalidateQueries({ queryKey: queryKeys.ruleRightAway })
      void queryClient.invalidateQueries({ queryKey: queryKeys.ruleTakeBrowser })
      void queryClient.invalidateQueries({ queryKey: queryKeys.ruleUnpacking })
    },
    [queryClient],
  )

  const applySavedSkip = useCallback(
    (saved: SkipRules) => {
      queryClient.setQueryData(queryKeys.skipRules, saved)
      void queryClient.invalidateQueries({ queryKey: queryKeys.ruleSkipClipboard })
      void queryClient.invalidateQueries({ queryKey: queryKeys.ruleTakeBrowser })
    },
    [queryClient],
  )

  const inSkipLine = useCallback((save: () => Promise<boolean>) => {
    const done = skipAutosave.current.queue.then(save)
    skipAutosave.current.queue = done.catch(() => undefined)
    return done
  }, [])

  const saveEditedSkip = useCallback(
    () =>
      inSkipLine(async () => {
        const current = latestSkip.current
        if (!current) return true
        setSkipWaiting(false)
        const draft = JSON.stringify(current.draft)
        if (draft === skipAutosave.current.sent) return !skipAutosave.current.refused
        skipAutosave.current.sent = draft
        const before = queryClient.getQueryData<SkipRules>(queryKeys.skipRules) ?? DEFAULT_SKIP_RULES
        setSkipAutosaving(true)
        try {
          const saved = await saveSkipRules({ ...before, [current.which]: current.draft })
          applySavedSkip(saved)
          skipAutosave.current.refused = false
          setSkipEditError(null)
          setSkipSaveResult({ kind: "saved" })
          return true
        } catch (caught) {
          skipAutosave.current.refused = true
          setSkipEditError(isUnfinishedRule(caught) ? null : describeRuleError(caught))
          setSkipSaveResult({ kind: "refused", error: caught })
          return false
        } finally {
          setSkipAutosaving(false)
        }
      }),
    [applySavedSkip, inSkipLine, queryClient],
  )

  /** Puts a save in line after those already there, answering whether it worked. */
  const inLine = useCallback((save: () => Promise<boolean>) => {
    const done = autosave.current.queue.then(save)
    autosave.current.queue = done.catch(() => undefined)
    return done
  }, [])

  /** Saves the rule edited as it is when its turn comes, unless that's what was last sent, answering whether it's saved.
   * A refusal shows in full when it's a mistake rather than a rule not finished yet. A new rule saved takes its ID and
   * its place in the saved list. */
  const saveEdited = useCallback(
    () =>
      inLine(async () => {
        const current = latest.current
        if (!current) return true
        setWaiting(false)
        const draft = JSON.stringify(current.draft)
        if (draft === autosave.current.sent) return !autosave.current.refused
        autosave.current.sent = draft
        const before = queryClient.getQueryData<FolderRule[]>(queryKeys.folderRules) ?? []
        setAutosaving(true)
        try {
          const saved = await saveFolderRules(withDraft(before, current))
          applySaved(saved)
          autosave.current.refused = false
          setEditError(null)
          setSaveResult({ kind: "saved" })
          if (current.isNew) {
            const index = saved.findIndex((rule) => !before.some((old) => old.id === rule.id))
            const placed = (edited: Editing | null) =>
              edited && edited.key === current.key && index >= 0
                ? { ...edited, isNew: false, index, draft: { ...edited.draft, id: saved[index].id } }
                : edited
            latest.current = placed(latest.current)
            setEditing(placed)
          }
          return true
        } catch (caught) {
          autosave.current.refused = true
          setEditError(isUnfinishedRule(caught) ? null : describeRuleError(caught))
          setSaveResult({ kind: "refused", error: caught })
          return false
        } finally {
          setAutosaving(false)
        }
      }),
    [applySaved, inLine, queryClient],
  )

  useEffect(() => {
    latest.current = editing
  }, [editing])

  // A moment after each change, the draft is saved.
  useEffect(() => {
    if (!editing || JSON.stringify(editing.draft) === autosave.current.sent) return
    const timer = window.setTimeout(() => void saveEdited(), AUTOSAVE_DELAY_MS)
    return () => window.clearTimeout(timer)
  }, [editing, saveEdited])

  // Leaving the view saves a change still waiting for its moment.
  useEffect(
    () => () => {
      const current = latest.current
      if (current && JSON.stringify(current.draft) !== autosave.current.sent) void saveEdited()
    },
    [saveEdited],
  )

  useEffect(() => {
    latestSkip.current = editingSkip
  }, [editingSkip])

  useEffect(() => {
    if (!editingSkip || JSON.stringify(editingSkip.draft) === skipAutosave.current.sent) return
    const timer = window.setTimeout(() => void saveEditedSkip(), AUTOSAVE_DELAY_MS)
    return () => window.clearTimeout(timer)
  }, [editingSkip, saveEditedSkip])

  useEffect(
    () => () => {
      const current = latestSkip.current
      if (current && JSON.stringify(current.draft) !== skipAutosave.current.sent) void saveEditedSkip()
    },
    [saveEditedSkip],
  )

  // Scroll a rule or built-in section tested in RuleTester into view once clearing the filter reveals it, or the editor
  // of a rule opened from another view (Add Rule from Link… / Create Rule…).
  useEffect(() => {
    if (!editing || editing.key >= 0 || lastDraftKey.current === editing.key) return
    lastDraftKey.current = editing.key
    autosave.current = {
      ...autosave.current,
      sent: editing.isNew ? null : JSON.stringify(editing.draft),
      refused: false,
    }
    const row = document.getElementById(RULE_EDITOR_ID)
    if (row) scrollWithin(row, "start", "smooth")
  }, [editing])

  useEffect(() => {
    if (!editingSkip || editingSkip.key >= 0 || lastSkipTargetKey.current === editingSkip.key) return
    lastSkipTargetKey.current = editingSkip.key
    skipAutosave.current = {
      ...skipAutosave.current,
      sent: JSON.stringify(editingSkip.draft),
      refused: false,
    }
    const section = document.getElementById(RULES_SECTION_IDS[editingSkip.which])
    if (section) scrollWithin(section, "start", "smooth")
  }, [editingSkip])

  useEffect(() => {
    const targetId = revealTarget.current
    if (targetId === null) return
    const row = document.getElementById(targetId)
    if (!row) return
    revealTarget.current = null
    scrollWithin(row, targetId === RULE_EDITOR_ID ? "start" : "center", "smooth")
  }, [isFiltered, rules, skipRules, editing?.key, editingSkip?.key])

  if (!rules) return <Page title={strings.nav.rules} scrollRef={scrollRef} onScroll={markShown} />
  const activeSkipRules = skipRules ?? DEFAULT_SKIP_RULES
  const downloadFolder = options?.folder ?? defaultFolder ?? ""
  const mutating = saving || finishing || skipFinishing
  const isEditing = editing !== null || editingSkip !== null
  const rowMutateDisabled = mutating || isEditing
  const editOpenDisabled = mutating
  // The core keeps the catch-all first, so rules below it are the ones that move, and the manual rules last.
  const firstMovable = rules[0]?.id === CATCH_ALL_RULE_ID ? 1 : 0
  const firstManual = rules.findIndex((rule) => rule.manual)
  const manualStart = firstManual < 0 ? rules.length : firstManual
  // Where the list a rule is in starts (past the catch-all) and ends (past its last rule): a rule moves within its list.
  const listStart = (index: number) => (index < manualStart ? firstMovable : manualStart)
  const listEnd = (index: number) => (index < manualStart ? manualStart : rules.length)
  // A new rule shows where it will go, so the rules after it are numbered one further.
  const numberOf = (index: number) => index + 1 + (editing?.isNew && index >= editing.index ? 1 : 0)

  async function store(list: FolderRule[]): Promise<boolean> {
    setError(null)
    setSaving(true)
    try {
      applySaved(await saveFolderRules(list))
      return true
    } catch (caught) {
      setError(describeRuleError(caught))
      return false
    } finally {
      setSaving(false)
    }
  }

  async function storeSkip(next: SkipRules): Promise<boolean> {
    setError(null)
    setSaving(true)
    try {
      applySavedSkip(await saveSkipRules(next))
      return true
    } catch (caught) {
      setError(describeRuleError(caught))
      return false
    } finally {
      setSaving(false)
    }
  }

  function startEditingSkip(which: SkipRuleKey, ruleOverride?: SkipRule) {
    const current = ruleOverride ?? activeSkipRules[which]
    setError(null)
    setSkipEditError(null)
    setSkipTouched(false)
    setSkipWaiting(false)
    setSkipSaveResult({ kind: "none" })
    skipAutosave.current = { ...skipAutosave.current, sent: JSON.stringify(current), refused: false }
    setEditingSkip({ which, draft: current, opened: current, key: nextKey.current++ })
  }

  function toggleSkip(which: SkipRuleKey) {
    const current = activeSkipRules[which]
    void storeSkip({ ...activeSkipRules, [which]: { ...current, enabled: !current.enabled } })
  }

  async function closeEditingSkip(): Promise<boolean> {
    if (!latestSkip.current) return true
    if (skipFinishing) return false
    setSkipFinishing(true)
    const saved = await saveEditedSkip()
    setSkipFinishing(false)
    const current = latestSkip.current
    if (!current) return true
    if (!saved && skipTouched) {
      const confirmed = await confirmWithUser({
        title: text.closeUnsaved.title,
        message: text.closeUnsaved.message,
        confirmLabel: text.closeUnsaved.confirm,
        cancelLabel: text.closeUnsaved.cancel,
      })
      if (!confirmed || latestSkip.current?.key !== current.key) return false
    }
    skipAutosave.current.sent = JSON.stringify(current.draft)
    latestSkip.current = null
    setSkipEditError(null)
    setEditingSkip(null)
    return true
  }

  async function undoEditingSkip() {
    setSkipFinishing(true)
    await inSkipLine(async () => {
      const current = latestSkip.current
      if (!current) return true
      setSkipWaiting(false)
      skipAutosave.current.sent = JSON.stringify(current.draft)
      const before = queryClient.getQueryData<SkipRules>(queryKeys.skipRules) ?? DEFAULT_SKIP_RULES
      setSkipAutosaving(true)
      try {
        applySavedSkip(await saveSkipRules({ ...before, [current.which]: current.opened }))
      } catch (caught) {
        setSkipEditError(describeRuleError(caught))
        setSkipSaveResult({ kind: "refused", error: caught })
        return false
      } finally {
        setSkipAutosaving(false)
      }
      skipAutosave.current.refused = false
      setSkipEditError(null)
      setSkipSaveResult({ kind: "saved" })
      const opened = current.opened
      skipAutosave.current.sent = JSON.stringify(opened)
      setEditingSkip((edited) => (edited && edited.key === current.key ? { ...edited, draft: opened } : edited))
      return true
    })
    setSkipFinishing(false)
  }

  function startEditing(index: number, rule: FolderRule, isNew: boolean) {
    setError(null)
    setEditError(null)
    setTouched(false)
    setWaiting(false)
    setSaveResult({ kind: "none" })
    autosave.current = { ...autosave.current, sent: isNew ? null : JSON.stringify(rule), refused: false }
    setEditing({ index, draft: rule, isNew, opened: isNew ? null : rule, key: nextKey.current++ })
  }

  function moveBefore(from: number, before: number) {
    const list = rules && movedRule(rules, from, before)
    if (list) void store(list)
  }

  function endDrag() {
    setDragged(null)
    setDropBefore(null)
  }

  /** Over a rule's row: the rule dragged would go before it, or after it past its middle, within the dragged rule's own
   * list, never above the catch-all. */
  function dragOver(event: DragEvent<HTMLDivElement>, index: number) {
    if (dragged === null || isFiltered) return
    event.preventDefault()
    event.dataTransfer.dropEffect = "move"
    const box = event.currentTarget.getBoundingClientRect()
    const before = event.clientY > box.top + box.height / 2 ? index + 1 : index
    setDropBefore(Math.min(Math.max(before, listStart(dragged)), listEnd(dragged)))
  }

  /** A drop anywhere in the list, rows and the gaps between them, puts the rule where the line shows. */
  function drop(event: DragEvent<HTMLDivElement>) {
    if (dragged === null || isFiltered) return
    event.preventDefault()
    if (dropBefore !== null) moveBefore(dragged, dropBefore)
    endDrag()
  }

  function toggle(index: number) {
    if (!rules) return
    void store(rules.map((rule, at) => (at === index ? { ...rule, enabled: !rule.enabled } : rule)))
  }

  /** Moves a rule to the other list: the core puts a rule made manual first among the manual ones, on, and one made
   * automatic last among the automatic ones. */
  function setManual(index: number, manual: boolean) {
    if (!rules) return
    void store(rules.map((rule, at) => (at === index ? { ...rule, manual, enabled: rule.enabled || manual } : rule)))
  }

  async function remove(index: number) {
    const confirmed = await confirmWithUser({
      title: text.deleteTitle,
      message: text.deleteMessage(ruleLabel(rules, index + 1)),
      confirmLabel: text.delete,
      cancelLabel: strings.dialogs.cancel,
    })
    if (confirmed && rules) await store(rules.filter((_, at) => at !== index))
  }

  /** Closing (its × or Escape): saves what's left to save, then closes the editor. When the rule can't be saved as it
   * is, it asks first: closing then drops the draft, the rule keeping its last saved version, or a new rule never saved
   * going. A rule just added and never edited goes without a word. */
  async function closeEditing(): Promise<boolean> {
    if (!latest.current) return true
    if (finishing) return false
    setFinishing(true)
    const saved = await saveEdited()
    setFinishing(false)
    // A new rule saved meanwhile has its ID and place now.
    const current = latest.current
    if (!current) return true
    if (!saved && (touched || !current.isNew)) {
      const confirmed = await confirmWithUser({
        title: text.closeUnsaved.title,
        message: current.isNew ? text.closeUnsaved.newMessage : text.closeUnsaved.message,
        confirmLabel: text.closeUnsaved.confirm,
        cancelLabel: text.closeUnsaved.cancel,
      })
      if (!confirmed || latest.current?.key !== current.key) return false
    }
    // What's dropped isn't saved when the view is left.
    autosave.current.sent = JSON.stringify(current.draft)
    latest.current = null
    setEditError(null)
    setEditing(null)
    return true
  }

  async function closeOpenEditor(): Promise<boolean> {
    if (latest.current) return closeEditing()
    if (latestSkip.current) return closeEditingSkip()
    return true
  }

  async function switchToEditRule(ruleId: string) {
    if (mutating) return
    await runAfterClosingEditor(closeOpenEditor, () => {
      const latestRules = queryClient.getQueryData<FolderRule[]>(queryKeys.folderRules) ?? rules ?? []
      const index = resolveRuleIndexById(latestRules, ruleId)
      if (index < 0) return
      revealTarget.current = RULE_EDITOR_ID
      startEditing(index, latestRules[index], false)
    })
  }

  async function switchToDuplicateRule(ruleId: string) {
    if (mutating) return
    await runAfterClosingEditor(closeOpenEditor, () => {
      const latestRules = queryClient.getQueryData<FolderRule[]>(queryKeys.folderRules) ?? rules ?? []
      const index = resolveRuleIndexById(latestRules, ruleId)
      if (index < 0) return
      revealTarget.current = RULE_EDITOR_ID
      startEditing(index + 1, copyOfRule(latestRules[index]), true)
    })
  }

  async function switchToAddRule(draftRule: FolderRule, clearFilters = false) {
    if (mutating) return
    await runAfterClosingEditor(closeOpenEditor, () => {
      const latestRules = queryClient.getQueryData<FolderRule[]>(queryKeys.folderRules) ?? rules ?? []
      const insertAt = insertIndexForNewRule(latestRules, draftRule.manual)
      revealTarget.current = RULE_EDITOR_ID
      if (clearFilters) clearFilter()
      startEditing(insertAt, draftRule, true)
    })
  }

  async function switchToEditSkip(which: SkipRuleKey) {
    if (mutating) return
    await runAfterClosingEditor(closeOpenEditor, () => {
      const latestSkipRules = queryClient.getQueryData<SkipRules>(queryKeys.skipRules) ?? activeSkipRules
      revealTarget.current = RULES_SECTION_IDS[which]
      startEditingSkip(which, latestSkipRules[which])
    })
  }

  /** Undo: once the saves in line are done, takes the rule back to how it was when opened and saves that, the editor
   * staying open; a new rule is removed instead, and its editor closes. Editing again and undoing again goes back to
   * the same place. */
  async function undoEditing() {
    setFinishing(true)
    await inLine(async () => {
      const current = latest.current
      if (!current) return true
      // A change waiting for its moment is dropped rather than saved.
      setWaiting(false)
      autosave.current.sent = JSON.stringify(current.draft)
      const before = queryClient.getQueryData<FolderRule[]>(queryKeys.folderRules) ?? []
      setAutosaving(true)
      try {
        // A new rule never saved has nothing to take back.
        if (!current.isNew) applySaved(await saveFolderRules(withUndone(before, current)))
      } catch (caught) {
        setEditError(describeRuleError(caught))
        setSaveResult({ kind: "refused", error: caught })
        return false
      } finally {
        setAutosaving(false)
      }
      autosave.current.refused = false
      setEditError(null)
      setSaveResult({ kind: "saved" })
      if (current.opened === null) {
        latest.current = null
        setEditing(null)
      } else {
        const opened = current.opened
        autosave.current.sent = JSON.stringify(opened)
        setEditing((edited) => (edited && edited.key === current.key ? { ...edited, draft: opened } : edited))
      }
      return true
    })
    setFinishing(false)
  }

  const editor = (current: Editing) => (
    <div key={current.key} id={RULE_EDITOR_ID} className="scroll-m-4">
      <RuleEditor
        draft={current.draft}
        number={current.index + 1}
        presets={presets}
        defaultPresetId={presetsOverview?.defaultId ?? ""}
        saving={finishing}
        error={editError}
        status={ruleSaveStatus({ touched, busy: waiting || autosaving, result: saveResult })}
        errorTab={saveResult.kind === "refused" ? tabOfRuleError(saveResult.error) : null}
        canUndo={current.opened === null || !sameRule(current.draft, current.opened)}
        // The rule's place, and its ID once a new one is saved, are the state's, which a save may have just changed.
        onChange={(draft) => {
          // A change back to what was last sent has nothing to wait for.
          const id = latest.current?.key === current.key ? latest.current.draft.id : draft.id
          setTouched(true)
          setWaiting(JSON.stringify({ ...draft, id }) !== autosave.current.sent)
          setEditing((edited) =>
            edited && edited.key === current.key ? { ...edited, draft: { ...draft, id: edited.draft.id } } : edited,
          )
        }}
        onUndo={() => void undoEditing()}
        onClose={() => void closeEditing()}
      />
    </div>
  )

  // Where the list of the rule being dragged ends: the line shows after its last rule, never before the other list's.
  const draggedEnd = dragged === null ? 0 : listEnd(dragged)
  const rowOf = (rule: FolderRule, index: number): ReactNode =>
    editing && !editing.isNew && editing.index === index ? (
      editor(editing)
    ) : (
      <RuleRow
        key={rule.id}
        rule={rule}
        number={numberOf(index)}
        presets={presets}
        fileTypes={fileTypes}
        downloadFolder={downloadFolder}
        folder={rule.folder ? shownFolder(rule.folder, downloadFolder) : null}
        disabled={rowMutateDisabled}
        editDisabled={editOpenDisabled}
        canMoveUp={!isFiltered && index > listStart(index)}
        canMoveDown={!isFiltered && index >= firstMovable && index < listEnd(index) - 1}
        onEdit={() => void switchToEditRule(rule.id)}
        onDuplicate={() => void switchToDuplicateRule(rule.id)}
        onMove={(by) => moveBefore(index, by < 0 ? index - 1 : index + 2)}
        draggable={!rowMutateDisabled && !isFiltered && index >= firstMovable}
        dropMark={
          dragged === null || dropBefore === null || movedRule(rules, dragged, dropBefore) === null
            ? null
            : dropBefore === index && index < draggedEnd
              ? "before"
              : dropBefore === index + 1 && index === draggedEnd - 1
                ? "after"
                : null
        }
        onDragStart={(event) => {
          event.dataTransfer.effectAllowed = "move"
          event.dataTransfer.setData(RULE_DRAG_TYPE, rule.id)
          setDragged(index)
        }}
        onDragEnd={endDrag}
        onDragOver={(event) => dragOver(event, index)}
        onToggle={() => toggle(index)}
        onSetManual={(manual) => setManual(index, manual)}
        onDelete={() => void remove(index)}
      />
    )
  const matchesEntry = (rule: FolderRule, index: number) =>
    (editing !== null && !editing.isNew && editing.index === index) ||
    (matchesRuleFilter(rule, filter) &&
      matchesRuleSearch(rule, trimmedSearch, { presets, fileTypes, number: numberOf(index) }))
  const visibleAutomatic = rules
    .slice(0, manualStart)
    .flatMap((rule, at) => (matchesEntry(rule, at) ? [{ rule, index: at }] : []))
  const visibleManual = rules
    .slice(manualStart)
    .flatMap((rule, at) => (matchesEntry(rule, manualStart + at) ? [{ rule, index: manualStart + at }] : []))
  const automaticRows = visibleAutomatic.map(({ rule, index }) => rowOf(rule, index))
  const manualRows = visibleManual.map(({ rule, index }) => rowOf(rule, index))
  // A new rule's editor goes where it will be saved, in its own visible list.
  if (editing?.isNew) {
    if (editing.draft.manual) {
      const insertAt = visibleManual.findIndex((entry) => entry.index >= editing.index)
      manualRows.splice(insertAt < 0 ? manualRows.length : insertAt, 0, editor(editing))
    } else {
      const insertAt = visibleAutomatic.findIndex((entry) => entry.index >= editing.index)
      automaticRows.splice(insertAt < 0 ? automaticRows.length : insertAt, 0, editor(editing))
    }
  }
  const shownRuleCount = visibleAutomatic.length + visibleManual.length
  const filterCounts = countRulesByFilter(rules, trimmedSearch, { presets, fileTypes })
  const showAutomaticSection = !isFiltered || automaticRows.length > 0
  const showManualSection = !isFiltered || manualRows.length > 0 || (filter === "manual" && !trimmedSearch)
  const showSkipClipboardSection =
    editingSkip?.which === "skipClipboard" ||
    (matchesSkipRuleFilter(filter, "clipboard") &&
      matchesSkipRuleSearch(
        activeSkipRules.skipClipboard,
        text.skipRules.skipClipboard.title,
        text.skipRules.skipClipboard.description,
        trimmedSearch,
        fileTypes,
      ))
  const showLeaveBrowserSection =
    editingSkip?.which === "leaveBrowser" ||
    (matchesSkipRuleFilter(filter, "browser") &&
      matchesSkipRuleSearch(
        activeSkipRules.leaveBrowser,
        text.skipRules.leaveBrowser.title,
        text.skipRules.leaveBrowser.description,
        trimmedSearch,
        fileTypes,
      ))
  const showNoMatches =
    isFiltered &&
    !showAutomaticSection &&
    !showManualSection &&
    !showSkipClipboardSection &&
    !showLeaveBrowserSection

  const skipSection = (which: SkipRuleKey, sectionId: string, fields: readonly RuleField[]) => {
    const copy = text.skipRules[which]
    const rule = activeSkipRules[which]
    const currentEdit = editingSkip?.which === which ? editingSkip : null
    return (
      <div id={sectionId} data-chapter={sectionId} className="mt-3 scroll-mt-4">
        <Section title={copy.title}>
          {currentEdit ? (
            <SkipRuleEditor
              key={currentEdit.key}
              title={copy.title}
              description={copy.description}
              draft={currentEdit.draft}
              fields={fields}
              defaultPresetId={presetsOverview?.defaultId ?? ""}
              presets={presets}
              saving={skipFinishing}
              error={skipEditError}
              status={ruleSaveStatus({ touched: skipTouched, busy: skipWaiting || skipAutosaving, result: skipSaveResult })}
              canUndo={!sameSkipRule(currentEdit.draft, currentEdit.opened)}
              onChange={(draft) => {
                setSkipTouched(true)
                setSkipWaiting(JSON.stringify(draft) !== skipAutosave.current.sent)
                setEditingSkip((edited) => (edited && edited.key === currentEdit.key ? { ...edited, draft } : edited))
              }}
              onUndo={() => void undoEditingSkip()}
              onClose={() => void closeEditingSkip()}
            />
          ) : (
            <SkipRuleCard
              title={copy.title}
              description={copy.description}
              inactiveNote={copy.inactive}
              rule={rule}
              presets={presets}
              fileTypes={fileTypes}
              disabled={rowMutateDisabled}
              editDisabled={editOpenDisabled}
              onEdit={() => void switchToEditSkip(which)}
              onToggle={() => toggleSkip(which)}
            />
          )}
        </Section>
      </div>
    )
  }

  return (
    <Page
      title={strings.nav.rules}
      scrollRef={scrollRef}
      onScroll={markShown}
      actions={
        <>
          <HelpMenu label={text.help.label} topics={helpTopics(downloadFolder)} />
          <Button size="sm" disabled={editOpenDisabled} onClick={() => void switchToAddRule(newRule())}>
            <Plus size={14} />
            {text.addRule}
          </Button>
        </>
      }
    >
      <div
        className="flex flex-col gap-3"
        onDragOver={(event) => {
          if (dragged !== null) event.preventDefault()
        }}
        onDrop={drop}
      >
        {/* The rules fill the width; the sentences explaining them keep to a width that reads well. */}
        <p className="max-w-3xl text-fg-secondary">{text.intro}</p>
        <RuleTester
          initialLink={testerLink}
          initialLinkKey={testerLinkKey}
          onRevealRule={(ruleNumber) => {
            revealTarget.current = `rule-${ruleNumber}`
            clearFilter()
          }}
          onRevealSection={(sectionId) => {
            revealTarget.current = sectionId
            clearFilter()
          }}
          onAddRule={
            editOpenDisabled ? undefined : (rule) => void switchToAddRule(rule, true)
          }
        />
        {(rules.length > 0 || isFiltered) && (
          <div className="flex flex-col gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <div className="relative min-w-48 flex-1">
                <Search
                  size={14}
                  className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-fg-muted"
                />
                <TextInput
                  type="search"
                  aria-label={text.searchPlaceholder}
                  placeholder={text.searchPlaceholder}
                  value={search}
                  onChange={(event) => setSearch(event.target.value)}
                  {...middleClickClearProps(() => setSearch(""), { active: search.length > 0 })}
                  className="w-full pl-8"
                />
              </div>
              <SegmentedControl<RuleFilter>
                label={text.filters.label}
                value={filter}
                onChange={setFilter}
                middleClickClear={{ active: filter !== "all", onClear: () => setFilter("all") }}
                options={RULE_FILTERS.map((option) => ({
                  value: option,
                  label: text.filters.count(text.filters[option], filterCounts[option]),
                  hint: text.filters.hints[option],
                }))}
              />
            </div>
            {isFiltered && (
              <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-fg-muted">
                <p>
                  {text.showingCount(shownRuleCount, rules.length)}
                  {strings.separator}
                  {text.reorderDisabledHint}
                </p>
                <Button size="sm" variant="ghost" onClick={clearFilter}>
                  {text.clearFilter}
                </Button>
              </div>
            )}
          </div>
        )}
        {error && !editing && <StatusMessage tone="danger" {...error} />}
        {showNoMatches ? (
          <div className="py-8">
            <EmptyState
              icon={Search}
              title={text.noMatchesTitle}
              body={
                trimmedSearch
                  ? text.noMatchesBody
                  : text.noMatchesForFilter[filter === "all" ? "torrents" : filter]
              }
            >
              <Button size="sm" variant="secondary" onClick={clearFilter}>
                {text.clearFilter}
              </Button>
            </EmptyState>
          </div>
        ) : (
          <>
            {showAutomaticSection && (
              <div id={RULES_SECTION_IDS.automatic} data-chapter={RULES_SECTION_IDS.automatic} className="mt-3 scroll-mt-4">
                <Section title={text.sections.automatic}>
                  <div className="flex flex-col gap-3">
                    {automaticRows}
                    {rules.length === 0 && !editing && (
                      <div className="py-8">
                        <EmptyState icon={FolderTree} title={text.emptyTitle} body={text.emptyBody} />
                      </div>
                    )}
                  </div>
                </Section>
              </div>
            )}
            {showManualSection && (
              <div id={RULES_SECTION_IDS.manual} data-chapter={RULES_SECTION_IDS.manual} className="mt-3 scroll-mt-4">
                <Section
                  title={text.sections.manual}
                  actions={
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={editOpenDisabled}
                      onClick={() => void switchToAddRule(newRule(true))}
                    >
                      <Plus size={14} />
                      {text.addManualRule}
                    </Button>
                  }
                >
                  <div className="flex flex-col gap-3">
                    <p className="max-w-3xl text-fg-secondary">{text.manualIntro}</p>
                    {manualRows}
                    {manualRows.length === 0 && <p className="text-xs text-fg-muted">{text.noManualRules}</p>}
                  </div>
                </Section>
              </div>
            )}
            {showSkipClipboardSection && skipSection("skipClipboard", RULES_SECTION_IDS.skipClipboard, CLIPBOARD_SKIP_FIELDS)}
            {showLeaveBrowserSection && skipSection("leaveBrowser", RULES_SECTION_IDS.leaveBrowser, BROWSER_LEAVE_FIELDS)}
          </>
        )}
        {downloadFolder && (
          <div className="flex items-center gap-3">
            <p className="min-w-0 flex-1 truncate text-xs text-fg-muted" data-tooltip={downloadFolder}>
              {text.otherwise(downloadFolder)}
            </p>
            <Button size="sm" variant="ghost" onClick={() => void openFolder.open()}>
              {strings.settings.openDownloadFolder}
            </Button>
            <Button size="sm" variant="ghost" onClick={() => navigate("settings", "settings-downloads")}>
              {text.changeDownloadFolder}
            </Button>
          </div>
        )}
        {openFolder.error !== null && (
          <StatusMessage tone="danger" message={strings.settings.downloadFolderOpenFailed} detail={openFolder.error} />
        )}
      </div>
    </Page>
  )
}

/** The view's rendered rule sections as the sidebar lists them, each with its visible count. */
function rulesChapters(
  rules: readonly FolderRule[] | undefined,
  skipRules: SkipRules,
  filtering: {
    filter: RuleFilter
    search: string
    presets: readonly Preset[]
    fileTypes: readonly FileType[]
    editing: Editing | null
    editingSkip: EditingSkip | null
  },
): Chapter[] {
  if (!rules) {
    return [
      { id: RULES_SECTION_IDS.automatic, title: text.sections.automatic, count: undefined },
      { id: RULES_SECTION_IDS.manual, title: text.sections.manual, count: undefined },
      { id: RULES_SECTION_IDS.skipClipboard, title: text.sections.skipClipboard, count: undefined },
      { id: RULES_SECTION_IDS.leaveBrowser, title: text.sections.leaveBrowser, count: undefined },
    ]
  }
  const { filter, search, presets, fileTypes, editing, editingSkip } = filtering
  const isFiltered = filter !== "all" || search !== ""
  let automatic = 0
  let manual = 0
  rules.forEach((rule, index) => {
    const number = index + 1 + (editing?.isNew && index >= editing.index ? 1 : 0)
    const shown =
      (editing !== null && !editing.isNew && editing.index === index) ||
      (matchesRuleFilter(rule, filter) && matchesRuleSearch(rule, search, { presets, fileTypes, number }))
    if (!shown) return
    if (rule.manual) manual += 1
    else automatic += 1
  })
  const chapters: Chapter[] = []
  if (!isFiltered || automatic > 0) {
    chapters.push({ id: RULES_SECTION_IDS.automatic, title: text.sections.automatic, count: automatic })
  }
  if (!isFiltered || manual > 0 || (filter === "manual" && !search)) {
    chapters.push({ id: RULES_SECTION_IDS.manual, title: text.sections.manual, count: manual })
  }
  if (
    editingSkip?.which === "skipClipboard" ||
    (matchesSkipRuleFilter(filter, "clipboard") &&
      matchesSkipRuleSearch(
        skipRules.skipClipboard,
        text.skipRules.skipClipboard.title,
        text.skipRules.skipClipboard.description,
        search,
        fileTypes,
      ))
  ) {
    chapters.push({ id: RULES_SECTION_IDS.skipClipboard, title: text.sections.skipClipboard, count: undefined })
  }
  if (
    editingSkip?.which === "leaveBrowser" ||
    (matchesSkipRuleFilter(filter, "browser") &&
      matchesSkipRuleSearch(
        skipRules.leaveBrowser,
        text.skipRules.leaveBrowser.title,
        text.skipRules.leaveBrowser.description,
        search,
        fileTypes,
      ))
  ) {
    chapters.push({ id: RULES_SECTION_IDS.leaveBrowser, title: text.sections.leaveBrowser, count: undefined })
  }
  return chapters
}

/** What each of the rule editor's fields means, in the editor's order, under the field's own label. */
function helpTopics(downloadFolder: string): HelpTopic[] {
  const help = text.help
  return [
    { title: text.name, paragraphs: [help.name] },
    { title: text.when, paragraphs: help.when },
    { title: text.saveIn, paragraphs: help.saveIn(downloadFolder) },
    { title: text.fileName, paragraphs: help.fileName },
    { title: text.missingValues, paragraphs: help.missingValues },
    { title: text.startAs, paragraphs: help.startAs },
    { title: text.downloadRightAway, paragraphs: [help.downloadRightAway] },
    { title: text.takeBrowserDownloads, paragraphs: [help.takeBrowserDownloads] },
    { title: text.unpackArchives, paragraphs: help.unpackArchives },
    { title: text.sections.manual, paragraphs: help.manual },
    { title: text.sections.skipClipboard, paragraphs: [help.skipClipboard] },
    { title: text.sections.leaveBrowser, paragraphs: [help.leaveBrowser] },
  ]
}

interface RuleRowProps {
  rule: FolderRule
  number: number
  presets: readonly Preset[]
  fileTypes: readonly FileType[]
  downloadFolder: string
  /** The rule's folder as it will be used, if it picks one. */
  folder: string | null
  /** While another rule is edited or the list is saving. */
  disabled: boolean
  /** Disables only Edit and Duplicate while a save/close is actively in flight. */
  editDisabled: boolean
  canMoveUp: boolean
  canMoveDown: boolean
  onEdit: () => void
  onDuplicate: () => void
  onMove: (by: -1 | 1) => void
  /** Whether its grip can be dragged to move it. */
  draggable: boolean
  /** Where the rule being dragged would go, by this row. */
  dropMark: "before" | "after" | null
  onDragStart: (event: DragEvent<HTMLElement>) => void
  onDragEnd: () => void
  onDragOver: (event: DragEvent<HTMLDivElement>) => void
  onToggle: () => void
  /** Moves it to the manual rules, or back to the automatic ones. */
  onSetManual: (manual: boolean) => void
  onDelete: () => void
}

/** A rule as a sentence, its folder and what else it does, with a grip to drag it, its number, moving, Edit, Duplicate
 * and a menu. The catch-all says it's always first, and can't be moved, duplicated or deleted. A manual rule names its
 * conditions without "When", and is never off. A line above or below shows where a dragged rule would go. */
function RuleRow({
  rule,
  number,
  presets,
  fileTypes,
  downloadFolder,
  folder,
  disabled,
  editDisabled,
  canMoveUp,
  canMoveDown,
  onEdit,
  onDuplicate,
  onMove,
  draggable,
  dropMark,
  onDragStart,
  onDragEnd,
  onDragOver,
  onToggle,
  onSetManual,
  onDelete,
}: RuleRowProps) {
  const { data: cookieSources = [] } = useBrowserCookieSources()
  const isCatchAll = rule.id === CATCH_ALL_RULE_ID
  const sentence = isCatchAll
    ? text.sentence.everythingElse
    : rule.manual
      ? describeManualConditions(rule.conditions, presets, fileTypes)
      : describeConditions(rule.conditions, presets, fileTypes)
  const actions = describeActions(rule, presets, cookieSources)
  const overrideSummaries = (rule.folderOverrides ?? []).map((override) =>
    describeOverrideSummary(override, rule.folder, downloadFolder, presets, fileTypes),
  )
  const toggleItem: MenuItem = { label: rule.enabled ? text.turnOff : text.turnOn, onSelect: onToggle }
  const deleteItem: MenuItem = { label: text.delete, onSelect: onDelete, danger: true }
  const menuItems: MenuItem[] = isCatchAll
    ? [toggleItem]
    : rule.manual
      ? [{ label: text.moveToAutomatic, onSelect: () => onSetManual(false) }, deleteItem]
      : [toggleItem, { label: text.moveToManual, onSelect: () => onSetManual(true) }, deleteItem]
  return (
    <div data-rule-row className="relative" onDragOver={onDragOver}>
      {dropMark && (
        <span
          className={classes(
            "pointer-events-none absolute inset-x-0 h-0.5 rounded-full bg-accent",
            dropMark === "before" ? "-top-[7px]" : "-bottom-[7px]",
          )}
        />
      )}
      <Card id={`rule-${number}`} className="flex scroll-mt-4 items-center gap-3 py-3 pr-4 pl-2">
        {isCatchAll ? (
          <span className="w-4 shrink-0" />
        ) : (
          <Tooltip label={text.dragToMove}>
            <span
              role="img"
              aria-label={text.dragToMove}
              draggable={draggable}
              onDragStart={(event) => {
                // Drags the whole row, held where the grip was taken.
                const row = event.currentTarget.closest<HTMLElement>("[data-rule-row]")
                if (row) {
                  const box = row.getBoundingClientRect()
                  event.dataTransfer.setDragImage(row, event.clientX - box.left, event.clientY - box.top)
                }
                onDragStart(event)
              }}
              onDragEnd={onDragEnd}
              className={classes(
                "flex w-4 shrink-0 justify-center text-fg-muted",
                draggable ? "cursor-grab hover:text-fg-secondary active:cursor-grabbing" : "opacity-40",
              )}
            >
              <GripVertical size={16} />
            </span>
          </Tooltip>
        )}
        <span
          className={classes(
            "flex size-6 shrink-0 items-center justify-center rounded-full bg-input text-xs font-semibold tabular-nums",
            !rule.enabled && "text-fg-muted",
          )}
          data-tooltip={text.number(number)}
        >
          {number}
        </span>
        <div className={classes("flex min-w-0 flex-1 flex-col gap-0.5", !rule.enabled && "opacity-60")}>
          {rule.name.trim() && <p className="font-semibold break-words">{rule.name.trim()}</p>}
          {sentence && <p className="break-words">{sentence}</p>}
          {folder && (
            <p className="truncate font-mono text-xs text-fg-secondary" data-tooltip={folder}>
              {folder}
            </p>
          )}
          {overrideSummaries.map((summary, index) => {
            const line = text.conditionalBranchSummary(summary.condition, summary.folder)
            return (
              <p key={index} className="truncate text-xs text-fg-secondary" data-tooltip={line}>
                {line}
              </p>
            )
          })}
          {actions.length > 0 && <p className="text-xs text-fg-secondary">{joinDetails(actions)}</p>}
        </div>
        {isCatchAll && (
          <span
            className="shrink-0 rounded-full border border-line px-1.5 text-xs text-fg-secondary"
            data-tooltip={text.alwaysFirstHint}
          >
            {text.alwaysFirst}
          </span>
        )}
        {!rule.enabled && (
          <span className="shrink-0 rounded-full border border-line px-1.5 text-xs text-fg-secondary">{text.off}</span>
        )}
        <div className="flex shrink-0 items-center gap-1">
          <IconButton label={text.moveUp} icon={ArrowUp} disabled={disabled || !canMoveUp} onClick={() => onMove(-1)} />
          <IconButton
            label={text.moveDown}
            icon={ArrowDown}
            disabled={disabled || !canMoveDown}
            onClick={() => onMove(1)}
          />
          <IconButton label={text.edit} icon={Pencil} disabled={editDisabled} onClick={onEdit} />
          {isCatchAll ? (
            // Keeps the buttons lined up with the other rows'.
            <span className="size-8" />
          ) : (
            <IconButton label={text.duplicate} icon={Copy} disabled={editDisabled} onClick={onDuplicate} />
          )}
          {disabled ? (
            // Keeps the row's layout while the menu is hidden.
            <span className="size-8" />
          ) : (
            <Menu label={text.moreActions} items={menuItems} />
          )}
        </div>
      </Card>
    </div>
  )
}
