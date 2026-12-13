import { FolderPen, FolderTree, Undo2 } from "lucide-react"
import type { FolderRule } from "./bindings/FolderRule"
import type { PendingLink } from "./bindings/PendingLink"
import type { PresetsOverview } from "./bindings/PresetsOverview"
import type { HeadingAction } from "./components/ArrangedList"
import { ruleChoices } from "./ruleChoices"
import { strings } from "./strings"

/** Select value when every eligible video follows matching rules or Videos Start As. */
export const BATCH_DEFAULT_PRESET = ""
/** Select value when eligible videos hold different presets. */
export const BATCH_MIXED_PRESET = "__mixed__"

/** Whether a selected pending link accepts a bulk rule or folder change. */
export function acceptsBatchRuleOrFolder(link: PendingLink): boolean {
  return link.state !== "needsPicking" && !link.preview?.inQueue
}

/** Whether a selected pending link accepts a bulk video preset change. */
export function acceptsBatchPreset(link: PendingLink): boolean {
  return (
    link.state !== "needsPicking" &&
    link.preview !== null &&
    !link.preview.inQueue &&
    !link.preview.video.post &&
    !link.preview.video.files
  )
}

/** Aggregated state of the currently selected pending links for the batch details panel. */
export interface PendingBatchSummary {
  total: number
  eligible: PendingLink[]
  videos: PendingLink[]
  unfetchedProfiles: PendingLink[]
  fetchedProfiles: PendingLink[]
  activePrefetches: PendingLink[]
  hasPickedRule: boolean
  sharedRuleId: string | null
  withPickedRuleCount: number
  hasCustomFolder: boolean
  sharedFolder: string | null
  withCustomFolderCount: number
  presetValue: string
}

/** Summarizes rule, folder, preset, and profile pre-fetch eligibility across `selected`. */
export function summarizePendingBatch(
  selected: readonly PendingLink[],
  rules?: readonly FolderRule[],
  presets?: PresetsOverview,
): PendingBatchSummary {
  const eligible = selected.filter(acceptsBatchRuleOrFolder)
  const videos = selected.filter(acceptsBatchPreset)
  const profiles = selected.filter((link) => link.state === "needsPicking")
  const activePrefetches = profiles.filter((link) => Boolean(link.prefetchState))
  const unfetchedProfiles = profiles.filter((link) => !link.prefetchState && !link.savedListing)
  const fetchedProfiles = profiles.filter((link) => !link.prefetchState && Boolean(link.savedListing))
  const knownRuleIds = rules ? new Set(rules.map((rule) => rule.id)) : null
  const knownPresetIds = presets ? new Set(presets.presets.map((preset) => preset.id)) : null

  const activeRuleIds = eligible.map((link) => {
    const id = link.ruleId
    if (!id) return null
    return knownRuleIds === null || knownRuleIds.has(id) ? id : null
  })
  const nonNullRules = activeRuleIds.filter((id): id is string => id !== null)
  const withPickedRuleCount = nonNullRules.length
  const hasPickedRule = withPickedRuleCount > 0
  const sharedRuleId =
    eligible.length > 0 &&
    withPickedRuleCount === eligible.length &&
    nonNullRules.every((id) => id === nonNullRules[0])
      ? nonNullRules[0]
      : null

  const folders = eligible.map((link) => link.folder ?? null)
  const nonNullFolders = folders.filter((folder): folder is string => folder !== null)
  const withCustomFolderCount = nonNullFolders.length
  const hasCustomFolder = withCustomFolderCount > 0
  const sharedFolder =
    eligible.length > 0 &&
    withCustomFolderCount === eligible.length &&
    nonNullFolders.every((folder) => folder === nonNullFolders[0])
      ? nonNullFolders[0]
      : null

  let presetValue = BATCH_DEFAULT_PRESET
  if (videos.length > 0) {
    const mapped = videos.map((link) => {
      const id = link.presetId
      if (!id) return BATCH_DEFAULT_PRESET
      if (knownPresetIds !== null && !knownPresetIds.has(id)) return BATCH_DEFAULT_PRESET
      return id
    })
    presetValue = mapped.every((value) => value === mapped[0]) ? mapped[0] : BATCH_MIXED_PRESET
  }

  return {
    total: selected.length,
    eligible,
    videos,
    unfetchedProfiles,
    fetchedProfiles,
    activePrefetches,
    hasPickedRule,
    sharedRuleId,
    withPickedRuleCount,
    hasCustomFolder,
    sharedFolder,
    withCustomFolderCount,
    presetValue,
  }
}

/** Inputs for building Pending rule and folder right-click menu actions for one link or a group. */
export interface PendingDestinationMenuOptions {
  links: readonly PendingLink[]
  scope: "item" | "group"
  rules: readonly FolderRule[] | undefined
  ruleLabel: (number: number) => string
  disabled?: boolean
  onChooseRule: (ids: number[], ruleId: string | null) => void
  onChooseFolder: (ids: number[], defaultPath: string | undefined) => void
  onResetFolder: (ids: number[]) => void
}

/** Builds right-click menu actions for applying or clearing rules and folders on eligible Pending links. */
export function pendingDestinationMenuItems({
  links,
  scope,
  rules,
  ruleLabel,
  disabled = false,
  onChooseRule,
  onChooseFolder,
  onResetFolder,
}: PendingDestinationMenuOptions): HeadingAction[] {
  if (disabled) return []
  const summary = summarizePendingBatch(links, rules)
  if (summary.eligible.length === 0) return []
  const ids = summary.eligible.map((link) => link.id)
  const ruleItems = rules && rules.length > 0 ? ruleChoices(rules, ruleLabel, (ruleId) => onChooseRule(ids, ruleId)) : []
  const labels =
    scope === "item"
      ? {
          applyRule: strings.preview.applyRule,
          matchingRules: strings.preview.matchingRules,
          chooseFolder: strings.preview.chooseFolder,
          usualFolder: strings.preview.usualFolder,
        }
      : {
          applyRule: strings.pending.batches.applyRule(ids.length),
          matchingRules: strings.pending.batches.matchingRules(summary.withPickedRuleCount),
          chooseFolder: strings.pending.batches.chooseFolder(ids.length),
          usualFolder: strings.pending.batches.usualFolder(summary.withCustomFolderCount),
        }

  return [
    ...(ruleItems.length > 0 ? [{ label: labels.applyRule, icon: FolderTree, items: ruleItems }] : []),
    ...(summary.hasPickedRule
      ? [{ label: labels.matchingRules, icon: Undo2, onSelect: () => onChooseRule(ids, null) }]
      : []),
    {
      label: labels.chooseFolder,
      icon: FolderPen,
      onSelect: () => onChooseFolder(ids, summary.sharedFolder ?? undefined),
    },
    ...(summary.hasCustomFolder
      ? [{ label: labels.usualFolder, icon: Undo2, onSelect: () => onResetFolder(ids) }]
      : []),
  ]
}
