import {
  CircleStop,
  Download,
  FolderPen,
  FolderTree,
  Pause,
  Play,
  RefreshCw,
  Trash2,
  Undo2,
} from "lucide-react"
import type { FolderRule } from "./bindings/FolderRule"
import type { Torrent } from "./bindings/Torrent"
import type { HeadingAction } from "./components/ArrangedList"
import { ruleChoices } from "./ruleChoices"
import { strings } from "./strings"
import {
  canMoveFiles,
  canResumeSeeding,
  canStop,
  canTryAgain,
  hasStarted,
  isUnfinished,
  torrentTitle,
} from "./torrents"
import { confirmTargetForIds } from "./twoStepConfirm"

/** Whether a torrent matches the search box by name, trackers, destination/download folder, or inner file paths. */
export function matchesTorrentSearch(torrent: Torrent, query: string): boolean {
  const needle = query.trim().toLowerCase()
  if (!needle) return true
  const candidates: string[] = [torrentTitle(torrent)]
  if (torrent.video?.title) candidates.push(torrent.video.title)
  for (const tracker of torrent.trackers) {
    if (tracker.name) candidates.push(tracker.name)
  }
  for (const folder of [
    torrent.extractedTo,
    torrent.moveTo,
    torrent.downloadFolder,
    torrent.folder,
    torrent.destination?.folder,
  ]) {
    if (folder) candidates.push(folder)
  }
  for (const file of torrent.video?.sharedFiles ?? []) {
    if (file.path) candidates.push(file.path)
  }
  return candidates.some((candidate) => candidate.toLowerCase().includes(needle))
}

/** Whether a torrent accepts a rule or folder assignment right now (unstarted non-corrupt, or started movable). */
export function acceptsTorrentPlacement(torrent: Torrent): boolean {
  if (hasStarted(torrent)) return canMoveFiles(torrent)
  return torrent.problem?.kind !== "notATorrentFile"
}

/** Whether a torrent can be started or marked to start once read. */
export function canStartTorrent(torrent: Torrent): boolean {
  if (torrent.state === "gettingFileList") return !torrent.startWhenRead
  if (torrent.state !== "ready") return false
  const shared = torrent.video?.sharedFiles
  if (shared && shared.length > 0) return shared.some((file) => file.picked)
  return true
}

/** Aggregated eligibility and shared placement state across a batch of torrents. */
export interface TorrentBatchSummary {
  total: number
  allIds: number[]
  eligiblePlacement: Torrent[]
  hasPickedRule: boolean
  sharedRuleId: string | null
  withPickedRuleCount: number
  hasCustomFolder: boolean
  sharedFolder: string | null
  withCustomFolderCount: number
  startable: Torrent[]
  pausable: Torrent[]
  resumable: Torrent[]
  seedingStoppable: Torrent[]
  seedingResumable: Torrent[]
  retryable: Torrent[]
  started: Torrent[]
}

/** Summarizes placement eligibility, rule/folder uniformity, and applicable lifecycle actions across `selected`. */
export function summarizeTorrentBatch(
  selected: readonly Torrent[],
  rules?: readonly FolderRule[],
): TorrentBatchSummary {
  const eligiblePlacement = selected.filter(acceptsTorrentPlacement)
  const knownRuleIds = rules ? new Set(rules.map((rule) => rule.id)) : null

  const activeRuleIds = eligiblePlacement.map((torrent) => {
    const id = torrent.ruleId
    if (!id) return null
    return knownRuleIds === null || knownRuleIds.has(id) ? id : null
  })
  const nonNullRules = activeRuleIds.filter((id): id is string => id !== null)
  const withPickedRuleCount = nonNullRules.length
  const hasPickedRule = withPickedRuleCount > 0
  const sharedRuleId =
    eligiblePlacement.length > 0 &&
    withPickedRuleCount === eligiblePlacement.length &&
    nonNullRules.every((id) => id === nonNullRules[0])
      ? nonNullRules[0]
      : null

  const folders = eligiblePlacement.map((torrent) => torrent.folder ?? null)
  const nonNullFolders = folders.filter((folder): folder is string => folder !== null)
  const withCustomFolderCount = nonNullFolders.length
  const hasCustomFolder = withCustomFolderCount > 0
  const sharedFolder =
    eligiblePlacement.length > 0 &&
    withCustomFolderCount === eligiblePlacement.length &&
    nonNullFolders.every((folder) => folder === nonNullFolders[0])
      ? nonNullFolders[0]
      : null

  return {
    total: selected.length,
    allIds: selected.map((torrent) => torrent.id),
    eligiblePlacement,
    hasPickedRule,
    sharedRuleId,
    withPickedRuleCount,
    hasCustomFolder,
    sharedFolder,
    withCustomFolderCount,
    startable: selected.filter(canStartTorrent),
    pausable: selected.filter(canStop),
    resumable: selected.filter((torrent) => torrent.state === "stopped"),
    seedingStoppable: selected.filter((torrent) => torrent.state === "seeding"),
    seedingResumable: selected.filter(canResumeSeeding),
    retryable: selected.filter(canTryAgain),
    started: selected.filter(hasStarted),
  }
}

/** What Remove does to torrents unless asked otherwise, as each one stands: an unfinished one goes with its files, any
 * other keeps them. */
export interface TorrentRemoval {
  /** Those removed with their files, and those whose files stay (Undo puts them back). */
  withFiles: number[]
  keepingFiles: number[]
  /** What's done with the files of those that started: none has any, all keep them, all lose them, or only the
   * unfinished ones do. */
  files: "none" | "keep" | "delete" | "mixed"
  /** What its second click says. */
  confirmLabel: string
  /** Names the torrents and which lose their files, so one that completes between the two clicks asks again. */
  confirmTarget: string
}

export function torrentRemoval(torrents: readonly Torrent[]): TorrentRemoval {
  const unfinished = torrents.filter(isUnfinished)
  const others = torrents.filter((torrent) => !isUnfinished(torrent))
  const withFiles = unfinished.map((torrent) => torrent.id)
  const files =
    unfinished.length === 0
      ? others.some(hasStarted)
        ? "keep"
        : "none"
      : others.some(hasStarted)
        ? "mixed"
        : "delete"
  const text = strings.torrents
  return {
    withFiles,
    keepingFiles: others.map((torrent) => torrent.id),
    files,
    confirmLabel:
      unfinished.length === 0
        ? text.confirmRemove(torrents.length)
        : others.length === 0
          ? text.confirmRemoveWithFiles(torrents.length)
          : text.confirmRemoveWithUnfinishedFiles(torrents.length, unfinished.length),
    confirmTarget: `${confirmTargetForIds(torrents.map((torrent) => torrent.id))}|${confirmTargetForIds(withFiles)}`,
  }
}

export interface TorrentBatchMenuOptions {
  torrents: readonly Torrent[]
  rules: readonly FolderRule[] | undefined
  ruleLabel: (number: number) => string
  disabled?: boolean
  /** True while Settings → Torrents → Torrent Folder isn't chosen: Start is disabled with a tooltip. */
  startBlocked?: boolean
  onStart: (ids: number[]) => void
  onPause: (ids: number[]) => void
  onResume: (ids: number[]) => void
  onStopSeeding: (ids: number[]) => void
  onResumeSeeding: (ids: number[]) => void
  onTryAgain: (ids: number[]) => void
  onChooseRule: (ids: number[], ruleId: string | null) => void
  onChooseFolder: (ids: number[], defaultPath: string | undefined) => void
  onResetFolder: (ids: number[]) => void
  /** Remove as each torrent stands (`torrentRemoval`). */
  onRemove: (removal: TorrentRemoval) => void
  onRemoveKeepingFiles: (ids: number[]) => void
  onRemoveWithFiles: (torrents: Torrent[]) => void
}

/**
 * Builds batch actions for a group heading (`GroupedList` inline icons + menu) or multi-select row `ContextMenu`:
 * applicable lifecycle transitions, torrent-prioritized `Apply a Rule…` / folder changes, and removals.
 */
export function torrentBatchActions({
  torrents,
  rules,
  ruleLabel,
  disabled = false,
  startBlocked = false,
  onStart,
  onPause,
  onResume,
  onStopSeeding,
  onResumeSeeding,
  onTryAgain,
  onChooseRule,
  onChooseFolder,
  onResetFolder,
  onRemove,
  onRemoveKeepingFiles,
  onRemoveWithFiles,
}: TorrentBatchMenuOptions): HeadingAction[] {
  if (torrents.length === 0) return []
  const summary = summarizeTorrentBatch(torrents, rules)
  const text = strings.torrents.batches
  const idsOf = (subset: readonly Torrent[]) => subset.map((torrent) => torrent.id)

  const lifecycle: HeadingAction[] = [
    ...(summary.startable.length > 0
      ? [
          {
            label: text.start(summary.startable.length),
            icon: Download,
            inline: true as const,
            disabled: disabled || startBlocked,
            tooltip: !disabled && startBlocked ? strings.torrents.startNeedsRoot : undefined,
            onSelect: () => onStart(idsOf(summary.startable)),
          },
        ]
      : []),
    ...(summary.pausable.length > 0
      ? [
          {
            label: text.pause(summary.pausable.length),
            icon: Pause,
            inline: true as const,
            disabled,
            onSelect: () => onPause(idsOf(summary.pausable)),
          },
        ]
      : []),
    ...(summary.resumable.length > 0
      ? [
          {
            label: text.resume(summary.resumable.length),
            icon: Play,
            inline: true as const,
            disabled,
            onSelect: () => onResume(idsOf(summary.resumable)),
          },
        ]
      : []),
    ...(summary.seedingStoppable.length > 0
      ? [
          {
            label: text.stopSeeding(summary.seedingStoppable.length),
            icon: CircleStop,
            inline: true as const,
            disabled,
            onSelect: () => onStopSeeding(idsOf(summary.seedingStoppable)),
          },
        ]
      : []),
    ...(summary.seedingResumable.length > 0
      ? [
          {
            label: text.resumeSeeding(summary.seedingResumable.length),
            icon: Play,
            disabled,
            onSelect: () => onResumeSeeding(idsOf(summary.seedingResumable)),
          },
        ]
      : []),
    ...(summary.retryable.length > 0
      ? [
          {
            label: text.tryAgain(summary.retryable.length),
            icon: RefreshCw,
            inline: true as const,
            disabled,
            onSelect: () => onTryAgain(idsOf(summary.retryable)),
          },
        ]
      : []),
  ]

  const eligibleIds = idsOf(summary.eligiblePlacement)
  const ruleItems =
    rules && rules.length > 0 && eligibleIds.length > 0
      ? ruleChoices(rules, ruleLabel, (ruleId) => onChooseRule(eligibleIds, ruleId), {
          prioritizeTorrents: true,
        })
      : []

  const placement: HeadingAction[] =
    eligibleIds.length > 0 && !disabled
      ? [
          ...(ruleItems.length > 0
            ? [{ label: text.applyRule(eligibleIds.length), icon: FolderTree, items: ruleItems }]
            : []),
          ...(summary.hasPickedRule
            ? [
                {
                  label: text.matchingRules(summary.withPickedRuleCount),
                  icon: Undo2,
                  onSelect: () => onChooseRule(eligibleIds, null),
                },
              ]
            : []),
          {
            label: text.chooseFolder(eligibleIds.length),
            icon: FolderPen,
            onSelect: () => onChooseFolder(eligibleIds, summary.sharedFolder ?? undefined),
          },
          ...(summary.hasCustomFolder
            ? [
                {
                  label: text.usualFolder(summary.withCustomFolderCount),
                  icon: Undo2,
                  onSelect: () => onResetFolder(eligibleIds),
                },
              ]
            : []),
        ]
      : []

  const allIds = summary.allIds
  const removal = torrentRemoval(torrents)
  const removeLabels = {
    none: text.remove,
    keep: text.removeKeepingFiles,
    delete: text.removeWithFiles,
    mixed: text.removeWithUnfinishedFiles,
  }
  const removals: HeadingAction[] = [
    {
      label: removeLabels[removal.files](allIds.length),
      icon: Trash2,
      inline: true,
      danger: true,
      confirmLabel: removal.confirmLabel,
      confirmTarget: removal.confirmTarget,
      disabled,
      onSelect: () => onRemove(removal),
    },
    ...(removal.withFiles.length > 0 && !disabled
      ? [
          {
            label: text.removeKeepingFiles(allIds.length),
            icon: Trash2,
            danger: true,
            confirmLabel: strings.torrents.confirmRemove(allIds.length),
            confirmTarget: confirmTargetForIds(allIds),
            onSelect: () => onRemoveKeepingFiles(allIds),
          },
        ]
      : []),
    ...((removal.files === "keep" || removal.files === "mixed") && !disabled
      ? [
          {
            label: text.removeWithFiles(allIds.length),
            icon: Trash2,
            danger: true,
            onSelect: () => onRemoveWithFiles([...torrents]),
          },
        ]
      : []),
  ]

  return [...lifecycle, ...placement, ...removals]
}
