import type { AddedTorrents } from "./bindings/AddedTorrents"
import type { Torrent } from "./bindings/Torrent"
import type { TorrentProgress } from "./bindings/TorrentProgress"
import { formatBytes, formatContents, formatDuration, formatSpeed } from "./format"
import { sharedPickSummary } from "./sharedFiles"
import { strings } from "./strings"

/** How much of an info hash names a magnet link that has no name. */
const HASH_SHOWN = 8

/** A torrent's name as its row shows it: its own, else "Magnet Link e4f19cf6" by the start of its hash. */
export function torrentTitle(torrent: Torrent): string {
  return torrent.name ?? strings.torrents.magnetLink((torrent.infoHash ?? "").slice(0, HASH_SHOWN))
}

/** While a magnet link's file list is read: "Looking for peers… 0:12", the time so far at `now`, or "Waiting to be
 * read" while it waits its turn (`readingSince` null). */
export function readingStatus(readingSince: number | null, now: number): string {
  if (readingSince === null) return strings.torrents.waiting
  return strings.torrents.lookingForPeers(formatDuration(Math.max(0, now - readingSince) / 1000))
}

/** What a read torrent holds: "3 files, 1.2 GB", or "2 of 3 files, 800 MB" when some are unticked. Null until read. */
export function torrentContents(torrent: Torrent): string | null {
  const video = torrent.video
  if (!video) return null
  return sharedPickSummary(video) ?? formatContents(video)
}

/** Whether a torrent has several files to pick from, before it starts: its ticks stay once it has. */
export function picksFiles(torrent: Torrent): boolean {
  return (torrent.video?.sharedFiles?.length ?? 0) > 1 && !hasStarted(torrent)
}

/** Whether a torrent has started: it has a folder of its own, and what it downloaded is there. */
export function hasStarted(torrent: Torrent): boolean {
  return torrent.downloadFolder !== null
}

/** Whether the engine runs a torrent now (checking its files or downloading), so its progress streams. */
export function torrentRuns(torrent: Torrent): boolean {
  return torrent.state === "checking" || torrent.state === "downloading"
}

/** Whether Stop applies: a torrent running, or waiting in line. */
export function canStop(torrent: Torrent): boolean {
  return torrentRuns(torrent) || torrent.state === "waiting"
}

/** Whether trying again may work: a magnet link whose peers didn't answer or whose read failed (its file list is read
 * again), or a download that stopped on an error or a tracker's refusal (it goes on); not a file that isn't a torrent. */
export function canTryAgain(torrent: Torrent): boolean {
  if (torrent.state !== "needsAttention") return false
  switch (torrent.problem?.kind) {
    case "noPeers":
    case "engine":
      return torrent.link !== null || hasStarted(torrent)
    case "trackerRefused":
    case "download":
      return hasStarted(torrent)
    default:
      return false
  }
}

/** What a started torrent is doing, first on its line: "Downloading", "Stalled", "Checking Files"… Null for one that
 * hasn't started, or that needs attention (its message says why). */
export function torrentStage(torrent: Torrent, progress: TorrentProgress | null): string | null {
  const stages = strings.torrents.stages
  switch (torrent.state) {
    case "waiting":
      return stages.waiting
    case "checking":
      return stages.checking
    case "downloading":
      return progress?.stalled ? stages.stalled : stages.downloading
    case "stopped":
      return stages.stopped
    case "finished":
      return stages.finished
    default:
      return null
  }
}

/** What it uploaded over what it downloaded, as "0.25"; null before it downloaded anything. */
export function formatRatio(progress: TorrentProgress): string | null {
  if (progress.downloaded <= 0) return null
  return (progress.uploaded / progress.downloaded).toFixed(2)
}

/** How far its bar is filled, from 0 to 1: the files picked downloaded, or how far they're checked while the engine
 * checks them. Undefined without progress, for a bar that slides. */
export function torrentFraction(torrent: Torrent, progress: TorrentProgress | null): number | undefined {
  if (!progress) return undefined
  if (torrent.state === "checking") return progress.checked ?? undefined
  return progress.wanted > 0 ? progress.done / progress.wanted : 0
}

/** A started torrent's line after its stage: how much is done, its speeds, peers and time left while it downloads, and
 * its ratio. Empty before it starts. */
export function torrentDetails(torrent: Torrent, progress: TorrentProgress | null): (string | null)[] {
  if (!progress) return []
  const text = strings.torrents
  const ratio = formatRatio(progress)
  const ratioShown = ratio === null ? null : text.ratio(ratio)
  const done = text.progress(formatBytes(progress.done), formatBytes(progress.wanted))
  switch (torrent.state) {
    case "finished":
      return [formatBytes(progress.wanted), ratioShown]
    case "checking":
      return [progress.checked === null ? null : text.checked(Math.floor(progress.checked * 100)), done]
    case "downloading":
      return [
        done,
        text.downloadSpeed(formatSpeed(progress.downloadSpeed)),
        text.uploadSpeed(formatSpeed(progress.uploadSpeed)),
        text.peers(progress.peers, progress.seeds),
        ratioShown,
        progress.secondsLeft === null ? null : text.timeLeft(formatDuration(progress.secondsLeft)),
      ]
    default:
      return [done, ratioShown]
  }
}

/** What the toast says of torrents added while another view is open, or null when nothing was added or found. */
export function addedMessage(added: AddedTorrents): string | null {
  if (added.added > 0) return strings.addBar.toTorrents(added.added)
  if (added.alreadyHere > 0) return strings.addBar.inTorrentsAlready(added.alreadyHere)
  return null
}

/** Two outcomes of adding torrents together, such as a drop's several .torrent files. */
export function addedTogether(first: AddedTorrents, second: AddedTorrents): AddedTorrents {
  return { added: first.added + second.added, alreadyHere: first.alreadyHere + second.alreadyHere }
}

export const NOTHING_ADDED: AddedTorrents = { added: 0, alreadyHere: 0 }
