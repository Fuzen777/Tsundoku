import type { DownloadProgress } from "./bindings/DownloadProgress"
import type { QueueItem } from "./bindings/QueueItem"
import type { Torrent } from "./bindings/Torrent"
import type { TorrentProgress } from "./bindings/TorrentProgress"
import { formatSpeed } from "./format"
import { strings } from "./strings"
import { torrentStreams } from "./torrents"

/** What Tsundoku moves now, in bytes a second, as the title bar shows it left of the Pause button (`BandwidthMeter`):
 * each part `null` while nothing of it runs. */
export interface Bandwidth {
  /** The downloads running, and a file the check window saves: the speed each says (one that says none counts 0). */
  downloads: number | null
  /** The torrents downloading or seeding. */
  torrents: { down: number; up: number } | null
}

/** Whether a download shows its progress: while it runs, or while the check window saves its file. */
export function downloadMoves(item: QueueItem): boolean {
  return item.state === "running" || (item.state === "waiting" && item.hold?.kind === "windowDownload")
}

/** The downloads' speed together, from each one's latest progress (`progressOf`); `null` while none runs. */
export function downloadsSpeed(
  items: readonly QueueItem[],
  progressOf: (item: QueueItem) => DownloadProgress | null,
): number | null {
  let moving = false
  let speed = 0
  for (const item of items) {
    if (!downloadMoves(item)) continue
    moving = true
    speed += progressOf(item)?.speed ?? 0
  }
  return moving ? Math.round(speed) : null
}

/** The torrents' speeds together, down and up, from each one's latest progress (`progressOf`); `null` while none
 * downloads or seeds (a seed the Pause button holds back doesn't). */
export function torrentsSpeed(
  torrents: readonly Torrent[],
  progressOf: (torrent: Torrent) => TorrentProgress | null,
): { down: number; up: number } | null {
  let moving = false
  let down = 0
  let up = 0
  for (const torrent of torrents) {
    if (!torrentStreams(torrent)) continue
    moving = true
    const progress = progressOf(torrent)
    down += progress?.downloadSpeed ?? 0
    up += progress?.uploadSpeed ?? 0
  }
  return moving ? { down, up } : null
}

/** Everything together, down and up; `null` while nothing runs, so the title bar shows nothing. */
export function bandwidthTotals({ downloads, torrents }: Bandwidth): { down: number; up: number } | null {
  if (downloads === null && torrents === null) return null
  return { down: (downloads ?? 0) + (torrents?.down ?? 0), up: torrents?.up ?? 0 }
}

/** Its tooltip: what it is, then each part that runs. */
export function bandwidthLabel({ downloads, torrents }: Bandwidth): string {
  const text = strings.bandwidth
  return [
    text.title,
    downloads !== null && text.downloads(formatSpeed(downloads)),
    torrents !== null && text.torrents(formatSpeed(torrents.down), formatSpeed(torrents.up)),
  ]
    .filter(Boolean)
    .join("\n")
}
