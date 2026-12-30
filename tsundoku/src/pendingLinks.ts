import type { PendingLink } from "./bindings/PendingLink"
import type { VideoInfo } from "./bindings/VideoInfo"
import { isReadOnlyRemoteArchive } from "./remoteZip"

/**
 * The pending links the Pending view shows and the sidebar counts: all but copied links, links from dropped files and
 * links a page's Click'n'Load button sent still being read, which may turn out to be nothing to download and leave.
 * Those are only counted, as being checked.
 */
export function shownPendingLinks(links: readonly PendingLink[]): PendingLink[] {
  return links.filter((link) => !isBeingChecked(link))
}

/**
 * The count shown on the top-bar Pending tab badge: visible pending links excluding failed items,
 * links remembered as Removed Before (`TSUN-114`), and links Downloaded Before (`TSUN-217`), which
 * stay visible inside Pending.
 */
export function pendingBadgeCount(links: readonly PendingLink[]): number {
  return shownPendingLinks(links).filter(
    (link) => link.state !== "failed" && !link.removedBefore && !link.preview?.lastDownload,
  ).length
}

/** A link caught from the clipboard, read from a dropped file or sent by a page that isn't read yet. */
export function isBeingChecked(link: PendingLink): boolean {
  return (link.caught || link.fromFile || link.fromPage) && (link.state === "waiting" || link.state === "reading")
}

/** How many links are being checked, by where they came from. */
export function checkingCounts(links: readonly PendingLink[]): { copied: number; fromFiles: number; fromPages: number } {
  const checking = links.filter(isBeingChecked)
  return {
    copied: checking.filter((link) => link.caught).length,
    fromFiles: checking.filter((link) => link.fromFile).length,
    fromPages: checking.filter((link) => link.fromPage).length,
  }
}

/** Whether every file of a post or a selectable folder is unticked, which leaves nothing to start. */
export function nothingPickedIn(video: VideoInfo): boolean {
  const files = video.postFiles ?? []
  const sharedFiles = video.sharedFiles ?? []
  const selectableShared = !isReadOnlyRemoteArchive(video)
  return (
    (files.length > 0 && files.every((file) => !file.picked)) ||
    (selectableShared && sharedFiles.length > 0 && sharedFiles.every((file) => !file.picked))
  )
}

/** Whether a link's Start (or Download Again) shows, as its row's button does: read or not, but not one that needs
 * picking, a password, or reading again, is in Downloads already, waits to start once read, or has nothing ticked. */
export function startsFromTile(link: PendingLink): boolean {
  const video = link.preview?.video
  return (
    link.state !== "needsPicking" &&
    link.state !== "failed" &&
    link.state !== "needsPassword" &&
    !link.preview?.inQueue &&
    !link.startWhenRead &&
    !(video && nothingPickedIn(video))
  )
}

/** Whether double-clicking a pending link opens its listing picker (Needs Attention). */
export function opensPickerOnDoubleClick(link: PendingLink): boolean {
  return link.state === "needsPicking"
}

/** Whether Start All takes the link: not one that couldn't be read, needs a password or picking, is in the queue,
 * was downloaded before, or was removed before (`TSUN-114`). */
export function startsWithAll(link: PendingLink): boolean {
  return (
    link.state !== "failed" &&
    link.state !== "needsPassword" &&
    link.state !== "needsPicking" &&
    !link.removedBefore &&
    !link.preview?.inQueue &&
    !link.preview?.lastDownload &&
    !link.startWhenRead
  )
}

/** What a group's heading can do to its links at once: Start (those Start All takes), Download Again (those downloaded
 * before that can start), Pre-Fetch / Re-Fetch (Needs Attention profiles), Try Again (those that couldn't be read,
 * sign-ins included), Copy Links and Remove (all). */
export type PendingBatchKind = "start" | "downloadAgain" | "prefetch" | "refetch" | "tryAgain" | "copyLinks" | "remove"

/** One of a heading's actions, with the links it acts on, and whether it's one of the group's obvious ones, shown as
 * an icon after the heading (`inline`) rather than only in its right-click menu. */
export interface PendingBatch {
  kind: PendingBatchKind
  links: PendingLink[]
  inline: boolean
}

/** The obvious actions, which take one click from a heading: Start, Try Again and Remove. Download Again replaces or
 * adds to what was downloaded, and Pre-Fetch/Re-Fetch start background listing loads, so they wait in the menu with Copy
 * Links: under Downloaded Before, the icon is Remove. */
const INLINE_BATCHES: ReadonlySet<PendingBatchKind> = new Set(["start", "tryAgain", "remove"])

/** What a group's heading offers for its links, in its menu's order, each only when some of them fit it. */
export function pendingBatches(links: readonly PendingLink[]): PendingBatch[] {
  const fitting: Record<PendingBatchKind, PendingLink[]> = {
    start: links.filter(startsWithAll),
    downloadAgain: links.filter((link) => !!link.preview?.lastDownload && startsFromTile(link)),
    prefetch: links.filter(
      (link) => link.state === "needsPicking" && !link.prefetchState && !link.loadMoreState && !link.savedListing,
    ),
    refetch: links.filter(
      (link) =>
        link.state === "needsPicking" && !link.prefetchState && !link.loadMoreState && Boolean(link.savedListing),
    ),
    tryAgain: links.filter((link) => link.state === "failed"),
    copyLinks: [...links],
    remove: [...links],
  }
  return (Object.keys(fitting) as PendingBatchKind[]).flatMap((kind) =>
    fitting[kind].length > 0 ? [{ kind, links: fitting[kind], inline: INLINE_BATCHES.has(kind) }] : [],
  )
}
