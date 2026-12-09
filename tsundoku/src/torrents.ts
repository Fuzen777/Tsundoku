import type { AddedTorrents } from "./bindings/AddedTorrents"
import type { Torrent } from "./bindings/Torrent"
import { formatContents, formatDuration } from "./format"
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

/** Whether a torrent has several files to pick from. */
export function picksFiles(torrent: Torrent): boolean {
  return (torrent.video?.sharedFiles?.length ?? 0) > 1
}

/** Whether reading a torrent's file list again may work: a magnet link whose peers didn't answer, or whose read
 * failed, but not a file that isn't a torrent. */
export function canTryAgain(torrent: Torrent): boolean {
  const kind = torrent.problem?.kind
  return torrent.state === "needsAttention" && torrent.link !== null && (kind === "noPeers" || kind === "engine")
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
