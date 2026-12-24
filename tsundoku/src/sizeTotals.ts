import { createContext, useContext } from "react"
import type { DownloadProgress } from "./bindings/DownloadProgress"
import type { PendingLink } from "./bindings/PendingLink"
import type { PostFile } from "./bindings/PostFile"
import type { QueueItem } from "./bindings/QueueItem"
import type { SharedFile } from "./bindings/SharedFile"
import type { Torrent } from "./bindings/Torrent"
import type { VideoInfo } from "./bindings/VideoInfo"
import { formatBytes } from "./format"
import { strings } from "./strings"

/** The size of a list's items together: the bytes of those whose size is known, how many those are, and how many in
 * all. */
export interface SizeTotal {
  bytes: number
  known: number
  total: number
}

/** Adds up the sizes `sizeOf` knows (`null` for one it doesn't). */
export function sumSizes<Item>(items: readonly Item[], sizeOf: (item: Item) => number | null): SizeTotal {
  let bytes = 0
  let known = 0
  for (const item of items) {
    const size = sizeOf(item)
    if (size === null) continue
    bytes += size
    known += 1
  }
  return { bytes, known, total: items.length }
}

/** A total as a heading shows it: `1.4 GB`, `1.4 GB+` while some sizes aren't known, or nothing when none is. */
export function formatSizeTotal(total: SizeTotal): string | null {
  if (total.known === 0) return null
  const shown = formatBytes(total.bytes)
  return total.known < total.total ? strings.sizeTotals.partial(shown) : shown
}

/** What the total's hover text says while some sizes aren't known, else `null`. */
export function sizeTotalTooltip(total: SizeTotal): string | null {
  if (total.known === 0 || total.known === total.total) return null
  return strings.sizeTotals.breakdown(formatBytes(total.bytes), total.known, total.total)
}

/** The picked shared files' sizes together, when every one picked has a size. */
function pickedSharedBytes(files: readonly SharedFile[] | undefined): number | null {
  const picked = files?.filter((file) => file.picked) ?? []
  if (picked.length === 0 || picked.some((file) => !(file.size > 0))) return null
  return picked.reduce((sum, file) => sum + file.size, 0)
}

/** The picked files of a post's sizes together, when every one picked has a size. */
function pickedPostBytes(files: readonly PostFile[] | undefined): number | null {
  const picked = files?.filter((file) => file.picked) ?? []
  if (picked.length === 0 || picked.some((file) => !file.size)) return null
  return picked.reduce((sum, file) => sum + (file.size ?? 0), 0)
}

/** What a link read as weighs, as far as its reading tells: the files picked from a folder or a post, a direct file's
 * size, else nothing (a video's size is known only once it downloads). */
export function videoBytes(video: VideoInfo): number | null {
  if (video.direct?.sizeUnknown) return null
  return (
    pickedSharedBytes(video.sharedFiles) ??
    (video.direct?.archiveSize && video.direct.archiveSize > 0 ? video.direct.archiveSize : null) ??
    pickedPostBytes(video.postFiles) ??
    (video.files && video.files.bytes > 0 ? video.files.bytes : null)
  )
}

/** A download's size: its file once done, the size its download gives, else what its link read as. */
export function queueItemBytes(item: QueueItem, live: DownloadProgress | null = item.progress): number | null {
  const done = item.result?.fileSize
  if (done !== null && done !== undefined && done > 0) return done
  const total = live?.totalBytes
  if (total !== null && total !== undefined && total > 0) return total
  return videoBytes(item.video)
}

/** A pending link's size, once read. */
export function pendingLinkBytes(link: PendingLink): number | null {
  return link.state === "failed" || !link.preview ? null : videoBytes(link.preview.video)
}

/** A torrent's size: what it downloads once started, else its picked files once its list is read. */
export function torrentBytes(torrent: Torrent): number | null {
  const wanted = torrent.progress?.wanted
  if (wanted !== undefined && wanted > 0) return wanted
  return torrent.video ? videoBytes(torrent.video) : null
}

/** How the open list weighs its items, for every heading in it (`SizeTotalLabel`); `null` while totals are off. */
export const SizeOfContext = createContext<((item: never) => number | null) | null>(null)

/** The list's `SizeOfContext`, typed for its items. */
export function useSizeOf<Item>(): ((item: Item) => number | null) | null {
  return useContext(SizeOfContext) as ((item: Item) => number | null) | null
}
