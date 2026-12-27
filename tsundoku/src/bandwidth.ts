import type { DownloadProgress } from "./bindings/DownloadProgress"
import type { DownloadSettings } from "./bindings/DownloadSettings"
import type { QueueItem } from "./bindings/QueueItem"
import type { Torrent } from "./bindings/Torrent"
import type { TorrentOptions } from "./bindings/TorrentOptions"
import type { TorrentProgress } from "./bindings/TorrentProgress"
import { formatSpeed } from "./format"
import { formatIecSpeed, parseDownloadRateLimit } from "./speedLimits"
import { strings } from "./strings"
import { torrentStreams } from "./torrents"

/** What Tsundoku moves now, in bytes a second, as the title bar shows it left of the Pause button (`BandwidthMeter`):
 * each part `null` while nothing of it runs. */
export interface Bandwidth {
  /** The downloads running, and a file the check window saves: the speed each says (one that says none counts 0). */
  downloads: number | null
  /** The torrents downloading or seeding: everything they send and receive, the peer protocol and trackers too, or
   * their files' data alone while Exact Bandwidth is on. */
  torrents: { down: number; up: number } | null
  /** Everything Tsundoku sends and receives, downloads and torrents included, as Exact Bandwidth's service measures it.
   * `null` or left out while it's off or doesn't answer. */
  everything?: { down: number; up: number } | null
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
 * downloads or seeds (a seed the Pause button holds back doesn't). `dataOnly`, while Exact Bandwidth is on: the files'
 * data alone, since the engine estimates the network's own overhead, which the service leaves out. */
export function torrentsSpeed(
  torrents: readonly Torrent[],
  progressOf: (torrent: Torrent) => TorrentProgress | null,
  dataOnly = false,
): { down: number; up: number } | null {
  let moving = false
  let down = 0
  let up = 0
  for (const torrent of torrents) {
    if (!torrentStreams(torrent)) continue
    moving = true
    const progress = progressOf(torrent)
    // Everything on the wire, as a network monitor counts it; never less than the files' data alone.
    down += Math.max(dataOnly ? 0 : (progress?.wireDownloadSpeed ?? 0), progress?.downloadSpeed ?? 0)
    up += Math.max(dataOnly ? 0 : (progress?.wireUploadSpeed ?? 0), progress?.uploadSpeed ?? 0)
  }
  return moving ? { down, up } : null
}

/** Everything together, down and up: exactly while Exact Bandwidth is on, else the downloads' and torrents' own figures.
 * `null` while nothing runs or moves, so the title bar shows nothing. */
export function bandwidthTotals({ downloads, torrents, everything }: Bandwidth): { down: number; up: number } | null {
  const moves = Boolean(everything && (everything.down > 0 || everything.up > 0))
  if (downloads === null && torrents === null && !moves) return null
  if (everything) return { down: everything.down, up: everything.up }
  return { down: (downloads ?? 0) + (torrents?.down ?? 0), up: torrents?.up ?? 0 }
}

/** Active speed limits in bytes a second for Downloads and Torrents, `null` when unlimited. */
export interface ActiveSpeedLimits {
  downloads: number | null
  torrentDown: number | null
  torrentUp: number | null
}

/** Resolves the currently configured speed limits for Downloads and Torrents. */
export function activeSpeedLimits(
  downloads?: Pick<DownloadSettings, "rateLimit">,
  torrents?: Pick<TorrentOptions, "downloadLimit" | "uploadLimit">,
): ActiveSpeedLimits {
  const parsedDownloads = downloads?.rateLimit ? parseDownloadRateLimit(downloads.rateLimit) : null
  return {
    downloads: parsedDownloads?.kind === "valid" ? parsedDownloads.bytes : null,
    torrentDown: torrents?.downloadLimit && torrents.downloadLimit > 0 ? torrents.downloadLimit : null,
    torrentUp: torrents?.uploadLimit && torrents.uploadLimit > 0 ? torrents.uploadLimit : null,
  }
}

export function hasAnySpeedLimit(limits: ActiveSpeedLimits): boolean {
  return limits.downloads !== null || limits.torrentDown !== null || limits.torrentUp !== null
}

export function hasDownloadSpeedLimit(limits: ActiveSpeedLimits): boolean {
  return limits.downloads !== null || limits.torrentDown !== null
}

export function hasUploadSpeedLimit(limits: ActiveSpeedLimits): boolean {
  return limits.torrentUp !== null
}

function activeLimitParts(limits: ActiveSpeedLimits): string[] {
  const text = strings.bandwidth
  return [
    limits.downloads !== null && text.downloadsLimit(formatIecSpeed(limits.downloads)),
    limits.torrentDown !== null && text.torrentsDownLimit(formatIecSpeed(limits.torrentDown)),
    limits.torrentUp !== null && text.torrentsUpLimit(formatIecSpeed(limits.torrentUp)),
  ].filter((part): part is string => Boolean(part))
}

/** Its tooltip: live speeds when active (or title when idle), active limits if any, and that clicking adjusts them. */
export function bandwidthLabel(bandwidth: Bandwidth, limits?: ActiveSpeedLimits): string {
  const text = strings.bandwidth
  const totals = bandwidthTotals(bandwidth)
  const limitParts = limits ? activeLimitParts(limits) : []
  if (totals !== null) {
    return [
      text.title,
      Boolean(bandwidth.everything) && text.everything(formatSpeed(totals.down), formatSpeed(totals.up)),
      bandwidth.downloads !== null && text.downloads(formatSpeed(bandwidth.downloads)),
      bandwidth.torrents !== null &&
        text.torrents(formatSpeed(bandwidth.torrents.down), formatSpeed(bandwidth.torrents.up)),
      limitParts.length > 0 && text.activeLimits(limitParts),
      text.clickToAdjust,
    ]
      .filter(Boolean)
      .join("\n")
  }
  return [text.idleTitle, limitParts.length > 0 && text.activeLimits(limitParts), text.clickToAdjust]
    .filter(Boolean)
    .join("\n")
}
