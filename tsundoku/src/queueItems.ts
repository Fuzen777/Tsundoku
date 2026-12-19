import { createContext, useContext } from "react"
import {
  confirmWithUser,
  copyText,
  getDownloadDetails,
  pickFolder,
  removeFinishedDownload,
  restoreClearedDownloads,
  setQueueFolder,
  setQueuePackages,
} from "./api"
import { downloadMoves } from "./bandwidth"
import type { DownloadProgress } from "./bindings/DownloadProgress"
import type { PackagesOverview } from "./bindings/PackagesOverview"
import type { QueueItem } from "./bindings/QueueItem"
import type { ContextMenuItem } from "./components/ContextMenu"
import { describeDownloadError, describeHistoryError, type ErrorDescription } from "./errors"
import { formatBytes, formatDuration, formatSpeed } from "./format"
import { packageMenuItems } from "./packages"
import { strings } from "./strings"
import { useOfferUndo } from "./undo"

/*
  What a download in the Downloads view says and does, shared by its row (components/QueueRow.tsx) and its picture in
  Masonry and Gallery (components/QueueTiles.tsx).
*/

/** How the Downloads view shows its downloads, for every row, picture and source's heading in it. */
export interface QueueLook {
  /** Grouped by status: each heading says where its downloads stand, so they don't say it again. */
  byStatus: boolean
  /** Opens the rename dialog for a download in Downloads. */
  onRename?: (item: QueueItem) => void
  /** Opens the Update Download Link (relink) dialog for a paused or failed single-file download. */
  onRelink?: (item: QueueItem) => void
  /** Opens the New Package dialog pre-filled for this download and assigns it once created. */
  onNewPackage?: (item: QueueItem) => void
}

export const QueueLookContext = createContext<QueueLook>({ byStatus: false })

/** How the Downloads view shows its downloads. */
export function useQueueLook(): QueueLook {
  return useContext(QueueLookContext)
}

/** The stages that only say a download is downloading, which the Downloading heading says already. */
const DOWNLOADING_STAGES: ReadonlySet<string> = new Set([
  strings.queue.stages.downloading,
  strings.queue.stages.downloadingVideo,
  strings.queue.stages.downloadingAudio,
])

/** What a download says it's doing (`stage`), or null when its status's heading already says it: "Waiting" under
 * Waiting, "Downloading", "Downloading Video" and "Downloading Audio" under Downloading, but "Merging" and a check
 * window's download under Waiting still show. */
export function shownStage(stage: string, item: QueueItem, look: QueueLook): string | null {
  if (!look.byStatus) return stage
  const repeated =
    stage === strings.queue.groups[item.state] || (item.state === "running" && DOWNLOADING_STAGES.has(stage))
  return repeated ? null : stage
}

/** What a download's actions run through: each one's error is shown on it, and removing it offers to undo. */
export function useItemActions(item: QueueItem, setError: (error: ErrorDescription | null) => void) {
  const offerUndo = useOfferUndo()
  const act = (action: (id: number) => Promise<void>, describe = describeDownloadError) => {
    setError(null)
    action(item.id).catch((error: unknown) => setError(describe(error)))
  }
  /** Remove from Queue, then an offer for a few seconds to put it back where it was. */
  const removeWithUndo = async (id: number) => {
    await removeFinishedDownload(id)
    offerUndo({
      message: strings.queue.removed(item.video.title),
      undo: restoreClearedDownloads,
      describeError: describeDownloadError,
    })
  }
  const actOnFile = (action: (downloadId: number) => Promise<void>) => {
    if (!item.result) return
    setError(null)
    action(item.result.downloadId).catch((error: unknown) => setError(describeHistoryError(error)))
  }
  return { act, removeWithUndo, actOnFile }
}

/** Puts a failed download's details on the clipboard, as Copy Details does. Rejects with a DownloadError. */
export async function copyDownloadDetails(id: number, error: ErrorDescription): Promise<void> {
  await copyText(await getDownloadDetails(id, { message: error.message, detail: error.detail ?? null }))
}

/** Change Folder…: asks for a folder, then saves the download there. */
export async function changeFolder(id: number, item: QueueItem): Promise<void> {
  const folder = await pickFolder(strings.queue.changeFolderTitle)
  if (folder) await moveToFolder(id, item, folder)
}

/** Saves the download in `folder`, or the usual one, asking first when a stopped one would lose what it downloaded. */
export async function moveToFolder(id: number, item: QueueItem, folder: string | null): Promise<void> {
  const startsOver = item.state === "stopped"
  if (
    startsOver &&
    !(await confirmWithUser({
      title: strings.queue.changeFolderStoppedTitle,
      message: strings.queue.changeFolderStoppedMessage,
      confirmLabel: strings.queue.changeFolderConfirm,
      cancelLabel: strings.dialogs.cancel,
    }))
  ) {
    return
  }
  await setQueueFolder(id, folder)
}

/** Assigns `packageId` (or removes when `null`) to `item`, confirming first if a paused download restarts. */
export async function moveQueueItemToPackage(item: QueueItem, packageId: number | null): Promise<void> {
  if (
    item.state === "stopped" &&
    !(await confirmWithUser({
      title: strings.queue.changeFolderStoppedTitle,
      message: strings.queue.changeFolderStoppedMessage,
      confirmLabel: strings.queue.changeFolderConfirm,
      cancelLabel: strings.dialogs.cancel,
    }))
  ) {
    return
  }
  await setQueuePackages([item.id], packageId)
}

/** Builds right-click `Add to Package…` / `Remove from Package` actions for one download in Downloads. */
export function queuePackageMenuItems(
  item: QueueItem,
  packages: PackagesOverview | undefined,
  onNewPackage: ((item: QueueItem) => void) | undefined,
  onRun: (action: () => Promise<void>) => void,
): ContextMenuItem[] {
  const canAssign = item.state === "waiting" || item.state === "stopped" || item.state === "failed"
  if (canAssign) {
    return packageMenuItems({
      packages,
      currentPackageId: item.packageId,
      hasAnyPackage: item.packageId !== null,
      onSelectPackage: (packageId) => onRun(() => moveQueueItemToPackage(item, packageId)),
      onNewPackage: () => onNewPackage?.(item),
      onRemoveFromPackage: () => onRun(() => moveQueueItemToPackage(item, null)),
    })
  }
  if (item.state === "done" && item.packageId !== null) {
    return [
      {
        label: strings.packages.removeFromPackage,
        onSelect: () => onRun(() => setQueuePackages([item.id], null).then(() => undefined)),
      },
    ]
  }
  return []
}

/** Whether a progress snapshot represents real transferred data rather than an unstarted or countdown state. */
export function hasMeaningfulProgress(progress: DownloadProgress | null | undefined): progress is DownloadProgress {
  if (!progress || progress.stage === "countdown") return false
  return (
    (progress.fraction !== null && progress.fraction > 0) ||
    (progress.downloadedBytes !== null && progress.downloadedBytes > 0) ||
    (progress.filesDone != null && progress.filesDone > 0)
  )
}

/** Resolves the progress shown for an item: live stream while moving, saved snapshot while paused/waiting cleanly. */
export function resolveDownloadProgress(
  item: QueueItem,
  live: DownloadProgress | undefined,
): DownloadProgress | null {
  if (downloadMoves(item)) return live ?? item.progress
  if (item.state === "stopped" || item.state === "waiting") {
    return hasMeaningfulProgress(item.progress) ? item.progress : null
  }
  return null
}

/** What the item is doing: its state, or while it runs, the stage yt-dlp is at. */
export function stageLabel(item: QueueItem, progress: DownloadProgress | null): string {
  const stages = strings.queue.stages
  return item.state === "running" ? stages[progress?.stage ?? "starting"] : stages[item.state]
}

/** Size, speed and time left while downloading; frozen bytes/% when paused cleanly; the file's size once done. */
export function sizeDetails(item: QueueItem, progress: DownloadProgress | null): (string | null)[] {
  if (item.state === "done") {
    return [item.result?.fileSize ? formatBytes(item.result.fileSize) : null]
  }
  if (!progress) return []
  const filesPart =
    progress.filesDone != null && progress.filesTotal != null && progress.filesTotal > 1
      ? strings.queue.filesProgress(progress.filesDone, progress.filesTotal)
      : null
  if (!downloadMoves(item)) {
    if (!hasMeaningfulProgress(progress)) return []
    const bytesPart =
      progress.totalBytes !== null
        ? strings.queue.progress(formatBytes(progress.downloadedBytes ?? 0), formatBytes(progress.totalBytes))
        : progress.downloadedBytes
          ? formatBytes(progress.downloadedBytes)
          : null
    const percentPart =
      progress.fraction !== null && progress.fraction > 0
        ? `${Math.round(Math.min(Math.max(progress.fraction, 0), 1) * 100)}%`
        : null
    return [filesPart, bytesPart, percentPart]
  }
  if (progress.stage === "countdown") {
    return [progress.eta === null ? null : strings.queue.timeLeft(formatDuration(progress.eta))]
  }
  if (progress.totalBytes === null) {
    return [
      ...(filesPart ? [filesPart] : []),
      progress.downloadedBytes ? formatBytes(progress.downloadedBytes) : null,
      progress.speed ? formatSpeed(progress.speed) : null,
    ]
  }
  return [
    ...(filesPart ? [filesPart] : []),
    strings.queue.progress(formatBytes(progress.downloadedBytes ?? 0), formatBytes(progress.totalBytes)),
    progress.speed ? formatSpeed(progress.speed) : null,
    progress.eta !== null && progress.fraction !== 1 ? strings.queue.timeLeft(formatDuration(progress.eta)) : null,
  ]
}

/** Whether an event happened on a button, field, link, menu or log, which keep their own clicks: a double-click there
 * doesn't open the download's file. */
export function onAControl(target: EventTarget): boolean {
  return target instanceof Element && target.closest("button, a, input, textarea, select, pre, [role='menu']") !== null
}
