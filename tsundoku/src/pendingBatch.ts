import { Download, FolderPen, FolderTree, Link, RefreshCw, Trash2, Undo2, X, type LucideIcon } from "lucide-react"
import type { FolderRule } from "./bindings/FolderRule"
import type { PackagesOverview } from "./bindings/PackagesOverview"
import type { PendingLink } from "./bindings/PendingLink"
import type { PresetsOverview } from "./bindings/PresetsOverview"
import type { HeadingAction } from "./components/ArrangedList"
import { packageMenuItems } from "./packages"
import { pendingBatches, type PendingBatchKind } from "./pendingLinks"
import { ruleChoices } from "./ruleChoices"
import { strings } from "./strings"
import { confirmTargetForIds } from "./twoStepConfirm"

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
  hasPackage: boolean
  sharedPackageId: number | null
  withPackageCount: number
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
  const unfetchedProfiles = profiles.filter((link) => !link.prefetchState && !link.loadMoreState && !link.savedListing)
  const fetchedProfiles = profiles.filter(
    (link) => !link.prefetchState && !link.loadMoreState && Boolean(link.savedListing),
  )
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

  const packageIds = eligible.map((link) => link.packageId ?? null)
  const nonNullPackageIds = packageIds.filter((id): id is number => id !== null)
  const withPackageCount = nonNullPackageIds.length
  const hasPackage = withPackageCount > 0
  const sharedPackageId =
    eligible.length > 0 &&
    withPackageCount === eligible.length &&
    nonNullPackageIds.every((id) => id === nonNullPackageIds[0])
      ? nonNullPackageIds[0]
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
    hasPackage,
    sharedPackageId,
    withPackageCount,
    presetValue,
  }
}

/** Inputs for building Pending rule, folder, and package right-click menu actions for one link or a group. */
export interface PendingDestinationMenuOptions {
  links: readonly PendingLink[]
  scope: "item" | "group"
  rules: readonly FolderRule[] | undefined
  ruleLabel: (number: number) => string
  packages?: PackagesOverview
  disabled?: boolean
  onChooseRule: (ids: number[], ruleId: string | null) => void
  onChooseFolder: (ids: number[], defaultPath: string | undefined) => void
  onResetFolder: (ids: number[]) => void
  onSelectPackage?: (ids: number[], packageId: number | null) => void
  onNewPackage?: (links: readonly PendingLink[]) => void
}

/** Builds right-click menu actions for applying or clearing rules, folders, and packages on eligible Pending links. */
export function pendingDestinationMenuItems({
  links,
  scope,
  rules,
  ruleLabel,
  packages,
  disabled = false,
  onChooseRule,
  onChooseFolder,
  onResetFolder,
  onSelectPackage,
  onNewPackage,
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
          addPackage: strings.packages.addToPackage,
          removePackage: strings.packages.removeFromPackage,
        }
      : {
          applyRule: strings.pending.batches.applyRule(ids.length),
          matchingRules: strings.pending.batches.matchingRules(summary.withPickedRuleCount),
          chooseFolder: strings.pending.batches.chooseFolder(ids.length),
          usualFolder: strings.pending.batches.usualFolder(summary.withCustomFolderCount),
          addPackage: strings.packages.addGroupToPackage(ids.length),
          removePackage: strings.packages.removeGroupFromPackage(summary.withPackageCount),
        }

  const pkgActions: HeadingAction[] =
    packages && onSelectPackage && onNewPackage
      ? (packageMenuItems({
          packages,
          currentPackageId: summary.sharedPackageId,
          hasAnyPackage: summary.hasPackage,
          addLabel: labels.addPackage,
          removeLabel: labels.removePackage,
          onSelectPackage: (packageId) => onSelectPackage(ids, packageId),
          onNewPackage: () => onNewPackage(summary.eligible),
          onRemoveFromPackage: () => onSelectPackage(ids, null),
        }) as HeadingAction[])
      : []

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
    ...pkgActions,
  ]
}

const PENDING_BATCH_ICONS: Record<PendingBatchKind, LucideIcon> = {
  start: Download,
  downloadAgain: Download,
  prefetch: RefreshCw,
  refetch: RefreshCw,
  tryAgain: RefreshCw,
  copyLinks: Link,
  remove: Trash2,
}

/** Inputs for building the full Pending batch menu shared by group headings and multi-select item context menus. */
export interface PendingBatchMenuOptions {
  links: readonly PendingLink[]
  rules: readonly FolderRule[] | undefined
  ruleLabel: (number: number) => string
  packages?: PackagesOverview
  disabled?: boolean
  canStart: boolean
  onStart: (links: PendingLink[]) => void
  onDownloadAgain: (links: PendingLink[]) => void
  onPrefetch: (ids: number[], forceRefresh: boolean) => void
  onCancelPrefetch?: (ids: number[]) => void
  onTryAgain: (ids: number[]) => void
  onChooseRule: (ids: number[], ruleId: string | null) => void
  onChooseFolder: (ids: number[], defaultPath: string | undefined) => void
  onResetFolder: (ids: number[]) => void
  onSelectPackage?: (ids: number[], packageId: number | null) => void
  onNewPackage?: (links: readonly PendingLink[]) => void
  onCopyLinks: (links: PendingLink[]) => void
  onRemove: (ids: number[]) => void
}

/**
 * Builds the ordered list of batch actions for a Pending group heading or multi-selected links context menu.
 */
export function pendingBatchMenuItems({
  links,
  rules,
  ruleLabel,
  packages,
  disabled = false,
  canStart,
  onStart,
  onDownloadAgain,
  onPrefetch,
  onCancelPrefetch,
  onTryAgain,
  onChooseRule,
  onChooseFolder,
  onResetFolder,
  onSelectPackage,
  onNewPackage,
  onCopyLinks,
  onRemove,
}: PendingBatchMenuOptions): HeadingAction[] {
  const batches = pendingBatches(links)
  const batchActions: HeadingAction[] = batches.map(({ kind, links: these, inline }) => {
    const ids = these.map((link) => link.id)
    const handlers: Record<PendingBatchKind, () => void> = {
      start: () => onStart(these),
      downloadAgain: () => onDownloadAgain(these),
      prefetch: () => onPrefetch(ids, false),
      refetch: () => onPrefetch(ids, true),
      tryAgain: () => onTryAgain(ids),
      copyLinks: () => onCopyLinks(these),
      remove: () => onRemove(ids),
    }
    return {
      label: strings.pending.batches[kind](these.length),
      icon: PENDING_BATCH_ICONS[kind],
      inline,
      danger: kind === "remove",
      confirmLabel: kind === "remove" ? strings.pending.confirmRemove(these.length) : undefined,
      confirmTarget: kind === "remove" ? confirmTargetForIds(ids) : undefined,
      disabled: kind === "remove" ? disabled : (kind === "start" || kind === "downloadAgain") && (disabled || !canStart),
      onSelect: handlers[kind],
    }
  })

  const activePrefetchIds = links.filter((link) => Boolean(link.prefetchState)).map((link) => link.id)
  if (activePrefetchIds.length > 0 && onCancelPrefetch) {
    const cancelAction: HeadingAction = {
      label: strings.pending.batches.cancelPrefetch(activePrefetchIds.length),
      icon: X,
      disabled,
      onSelect: () => onCancelPrefetch(activePrefetchIds),
    }
    const lastFetchIndex = batchActions.findLastIndex(
      (action) =>
        action.icon === RefreshCw &&
        (action.label.startsWith("Pre-Fetch") || action.label.startsWith("Re-Fetch")),
    )
    const insertPrefetchAt = lastFetchIndex === -1 ? 0 : lastFetchIndex + 1
    batchActions.splice(insertPrefetchAt, 0, cancelAction)
  }

  const destinationActions = pendingDestinationMenuItems({
    links,
    scope: "group",
    rules,
    ruleLabel,
    packages,
    disabled,
    onChooseRule,
    onChooseFolder,
    onResetFolder,
    onSelectPackage,
    onNewPackage,
  })
  const insertAt = batchActions.findIndex((action) => action.icon === Link || action.icon === Trash2)
  return insertAt === -1
    ? [...batchActions, ...destinationActions]
    : [...batchActions.slice(0, insertAt), ...destinationActions, ...batchActions.slice(insertAt)]
}
