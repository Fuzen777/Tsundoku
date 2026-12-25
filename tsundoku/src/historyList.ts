import { FolderInput, FolderOpen, Link, Trash2 } from "lucide-react"
import { folderName, groupPath, type GroupPlace } from "./arrange"
import type { HistoryArrangement } from "./bindings/HistoryArrangement"
import type { HistoryExportFormat } from "./bindings/HistoryExportFormat"
import type { HistoryGroup } from "./bindings/HistoryGroup"
import type { HistoryGroupCount } from "./bindings/HistoryGroupCount"
import type { HistorySize } from "./bindings/HistorySize"
import type { HistorySort } from "./bindings/HistorySort"
import type { HistoryStorageEntry } from "./bindings/HistoryStorageEntry"
import type { HistoryVideo } from "./bindings/HistoryVideo"
import type { Chapter } from "./chapters"
import type { MenuItem } from "./components/Menu"
import { formatBytes, formatFileDate, formatMonth } from "./format"
import { strings } from "./strings"
import { confirmTargetForIds } from "./twoStepConfirm"

/*
  The History view's list: the videos the core reads a page at a time, in the order it gives them, grouped by it (each
  group's videos together, in the groups' order: `history_groups`), as entries a list that draws only what's on screen
  lays out: a heading per group, then a row per video, or a block of pictures in Masonry and Gallery.
*/

/** How the history is arranged until the settings are read, as the core starts it. */
export const DEFAULT_HISTORY_ARRANGEMENT: HistoryArrangement = { group: "none", sort: "downloaded", descending: true }

/** The history's groupings, in the toolbar's order. */
export const HISTORY_GROUPS: readonly HistoryGroup[] = ["none", "site", "destination", "uploader", "month"]

/** The history's sorts, in the toolbar's order. */
export const HISTORY_SORTS: readonly { value: HistorySort; label: string }[] = (
  ["downloaded", "title", "uploader", "site", "duration", "size", "preset"] as const
).map((sort) => ({ value: sort, label: strings.history.sorts[sort] }))

/** One of the history's groups, with where its videos start among the query's, and how many it holds. */
export interface HistoryGroupShown extends GroupPlace {
  start: number
  count: number
}

/** The core's groups as the view shows them, each starting where the ones before it end. */
export function historyGroups(group: HistoryGroup, counts: readonly HistoryGroupCount[]): HistoryGroupShown[] {
  let start = 0
  return counts.map((counted, rank) => {
    const shown = { ...groupPlace(group, counted), rank, start, count: counted.count }
    start += counted.count
    return shown
  })
}

function groupPlace(group: HistoryGroup, { key, label }: HistoryGroupCount): Omit<GroupPlace, "rank"> {
  const named = label ?? ""
  switch (group) {
    case "destination": {
      // A drive's own folder ends with its separator.
      const folder = /^[A-Za-z]:$/.test(named) ? `${named}\\` : named
      return { key: `folder:${key}`, label: folder, folder: true, chapter: folderName(folder) }
    }
    case "uploader":
      return key === null
        ? { key: "no-uploader", label: strings.lists.noUploader }
        : { key: `uploader:${key}`, label: named }
    case "month":
      return { key: `month:${key}`, label: formatMonth(named) }
    case "site":
    case "none":
      return { key: `${group}:${key}`, label: named }
  }
}

/** The groups as the sidebar's chapters, with how many videos each holds. */
export function historyChapters(groups: readonly HistoryGroupShown[]): Chapter[] {
  return groups.map((group) => ({
    id: groupPath("", group.key),
    title: group.chapter ?? group.label,
    hint: group.label,
    count: group.count,
  }))
}

/** One entry of the list: a group's heading (its chapter's ID as `chapter`), a video's row, or a block of pictures. */
export type HistoryEntry =
  | { kind: "heading"; key: string; group: HistoryGroupShown; chapter: string }
  | { kind: "row"; key: string; video: HistoryVideo }
  | { kind: "tiles"; key: string; videos: HistoryVideo[] }

interface EntriesOptions {
  /** The videos read so far: the first of the query's, in its order. */
  videos: readonly HistoryVideo[]
  /** The query's groups, or null ungrouped. */
  groups: readonly HistoryGroupShown[] | null
  /** The folded groups, by chapter ID: their headings without their videos. */
  folded: ReadonlySet<string>
  /** In Masonry and Gallery, how many pictures a block holds (whole lines of them); null for a row each. */
  perBlock: number | null
}

/**
 * The list's entries for the videos read so far. A group's heading comes once its first video is read, and the groups
 * after one not read whole wait until it is, so the list ends where reading has got to and grows as it goes on.
 */
export function historyEntries({ videos, groups, folded, perBlock }: EntriesOptions): HistoryEntry[] {
  const entries: HistoryEntry[] = []
  const add = (part: readonly HistoryVideo[], groupKey: string) => {
    if (perBlock === null) {
      for (const video of part) entries.push({ kind: "row", key: `video:${video.id}`, video })
      return
    }
    if (perBlock === Number.POSITIVE_INFINITY) {
      if (part.length > 0) {
        entries.push({ kind: "tiles", key: `tiles:${groupKey}:masonry`, videos: [...part] })
      }
      return
    }
    for (let at = 0; at < part.length; at += perBlock) {
      // Named by its place, so the last block keeps its key (and its height) as it fills.
      const key = `tiles:${groupKey}:${at / perBlock}:${perBlock}`
      entries.push({ kind: "tiles", key, videos: part.slice(at, at + perBlock) })
    }
  }
  if (!groups) {
    add(videos, "")
    return entries
  }
  for (const group of groups) {
    if (videos.length <= group.start) break
    const chapter = groupPath("", group.key)
    entries.push({ kind: "heading", key: `heading:${chapter}`, group, chapter })
    const end = group.start + group.count
    if (!folded.has(chapter)) add(videos.slice(group.start, Math.min(end, videos.length)), group.key)
    if (videos.length < end) break
  }
  return entries
}

/** Inputs for building the multi-select right-click menu in History. */
export interface HistoryBatchMenuOptions {
  selectedIds: ReadonlySet<number>
  loadedVideos: readonly HistoryVideo[]
  disabled?: boolean
  onShowInFolder: (ids: number[]) => void
  onCopyLinks: (urls: string[]) => void
  onMoveFiles: (ids: number[]) => void
  onForget: (ids: number[]) => void
}

/** Builds right-click batch actions for multi-selected items in History. */
export function historyBatchMenuItems({
  selectedIds,
  loadedVideos,
  disabled = false,
  onShowInFolder,
  onCopyLinks,
  onMoveFiles,
  onForget,
}: HistoryBatchMenuOptions): MenuItem[] {
  const count = selectedIds.size
  if (count === 0 || disabled) return []
  const ids = [...selectedIds]
  const loadedById = new Map(loadedVideos.map((video) => [video.id, video]))
  const allLoaded = ids.every((id) => loadedById.has(id))
  return [
    {
      label: strings.history.batch.showInFolder(count),
      icon: FolderOpen,
      onSelect: () => onShowInFolder(ids),
    },
    ...(allLoaded
      ? [
          {
            label: strings.history.batch.copyLinks(count),
            icon: Link,
            onSelect: () => onCopyLinks(loadedVideos.filter((video) => selectedIds.has(video.id)).map((video) => video.url)),
          },
        ]
      : []),
    {
      label: strings.history.batch.moveFiles(count),
      icon: FolderInput,
      onSelect: () => onMoveFiles(ids),
    },
    {
      label: strings.history.batch.forget(count),
      icon: Trash2,
      danger: true,
      confirmLabel: strings.history.confirmForgetMany(count),
      confirmTarget: confirmTargetForIds([...ids].sort((a, b) => a - b)),
      onSelect: () => onForget(ids),
    },
  ]
}

/** Label on History's header Export button: `Export Selected (N)` while rows are ticked, else `Export`. */
export function historyExportButtonLabel(selectedCount: number): string {
  return selectedCount > 0 ? strings.history.export.selectedLabel(selectedCount) : strings.history.export.label
}

/** Default file name suggested by the History export save dialog (`tsundoku-history-YYYY-MM-DD.<ext>`). */
export function historyExportFilename(format: HistoryExportFormat, now = new Date()): string {
  return `tsundoku-history-${formatFileDate(now)}.${format}`
}

/** Dual-size readout shown beside History's item count (`TSUN-093`): hides total when nothing is missing. */
export function formatHistorySizeSummary(size: Pick<HistorySize, "bytes" | "totalBytes" | "files" | "missing">): string {
  if (size.missing === 0) {
    return size.files === 0 ? strings.history.noFilesOnDisk : strings.history.sizeOnDisk(formatBytes(size.bytes))
  }
  const total = formatBytes(size.totalBytes)
  return size.files === 0
    ? strings.history.noFilesOnDiskAndTotal(total)
    : strings.history.sizeOnDiskAndTotal(formatBytes(size.bytes), total)
}

/** Clamped [0, 100] bar percentages for a Storage Insights row relative to the largest bucket's total bytes. */
export function storageBarPercents(
  entry: Pick<HistoryStorageEntry, "onDiskBytes" | "totalBytes">,
  maxTotalBytes: number,
): { onDiskPercent: number; totalPercent: number } {
  if (maxTotalBytes <= 0) return { onDiskPercent: 0, totalPercent: 0 }
  const clamp = (value: number) => Math.max(0, Math.min(100, (value / maxTotalBytes) * 100))
  const totalPercent = clamp(Math.max(entry.totalBytes, entry.onDiskBytes))
  const onDiskPercent = clamp(entry.onDiskBytes)
  return { onDiskPercent, totalPercent }
}
