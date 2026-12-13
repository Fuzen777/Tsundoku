import type { PreviewItem } from "./bindings/PreviewItem"
import type { PreviewSource } from "./bindings/PreviewSource"
import type { Torrent } from "./bindings/Torrent"
import type { TorrentFileProgress } from "./bindings/TorrentFileProgress"

export type ImageZoom = number | "fit"

const MIN_ZOOM = 0.25
const MAX_ZOOM = 4
const ZOOM_STEP = 0.25

export function clampImageZoom(zoom: number): number {
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round(zoom * 100) / 100))
}

export function stepImageZoom(current: ImageZoom, delta: 1 | -1): number {
  const base = current === "fit" ? 1 : current
  return clampImageZoom(base + delta * ZOOM_STEP)
}

export function adjacentItem(items: readonly PreviewItem[], currentIndex: number, delta: -1 | 1): PreviewItem | null {
  const next = currentIndex + delta
  if (next < 0 || next >= items.length) return null
  return items[next] ?? null
}

/** Whether a torrent as a whole can be opened/previewed (`finished` or `seeding`, not unpacked-missing or moving). */
export function canOpenOrPreviewTorrent(torrent: Torrent): boolean {
  return torrent.state === "finished" || torrent.state === "seeding"
}

/** Whether an individual file inside a started torrent is downloaded completely enough to open or preview. */
export function canOpenOrPreviewTorrentFile(torrent: Torrent, file: TorrentFileProgress): boolean {
  if (!file.picked) return false
  if (torrent.state === "finished" || torrent.state === "seeding") return true
  return file.done !== null && file.done >= file.size
}

export function samePreviewSource(a: PreviewSource | null, b: PreviewSource | null): boolean {
  if (!a || !b || a.kind !== b.kind) return false
  return a.kind === "download"
    ? b.kind === "download" && a.downloadId === b.downloadId && a.position === b.position
    : b.kind === "torrent" && a.torrentId === b.torrentId && a.fileIndex === b.fileIndex
}
