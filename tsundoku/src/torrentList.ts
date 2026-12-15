import {
  AFTER_GROUPS,
  chosenFolderGroup,
  folderGroup,
  NO_GROUP,
  sameFolder,
  unknownRuleGroup,
  type GroupPlace,
  type SortKey,
} from "./arrange"
import type { Destination } from "./bindings/Destination"
import type { Torrent } from "./bindings/Torrent"
import type { TorrentArrangement } from "./bindings/TorrentArrangement"
import type { TorrentGroup } from "./bindings/TorrentGroup"
import type { TorrentProgress } from "./bindings/TorrentProgress"
import type { TorrentSort } from "./bindings/TorrentSort"
import { pickedBytes, sharedPickedOf } from "./sharedFiles"
import { strings } from "./strings"
import { torrentFolder, torrentStreams, torrentTitle } from "./torrents"

/*
  How the Torrents view groups and sorts the torrents its filter shows, as its toolbar chose (TorrentArrangement, saved
  with the other lists' in settings.json): `arrange.ts` does the sorting and grouping, this says what a torrent's
  values and groups are.
*/

/** The torrents as they're stored, ungrouped and oldest first: how they show until the saved arrangement is read. */
export const DEFAULT_TORRENT_ARRANGEMENT: TorrentArrangement = {
  group: "none",
  byStatus: false,
  sort: "added",
  descending: false,
  layout: "slots",
}

/** The torrents' groupings, in the toolbar's order. */
export const TORRENT_GROUPS: readonly TorrentGroup[] = ["none", "tracker", "destination", "rule"]

/** The torrents' sorts, in the toolbar's order. */
export const TORRENT_SORTS: readonly { value: TorrentSort; label: string }[] = (
  [
    "added",
    "name",
    "size",
    "progress",
    "downloadSpeed",
    "uploadSpeed",
    "ratio",
    "seeds",
    "peers",
    "timeLeft",
    "finished",
  ] as const
).map((sort) => ({ value: sort, label: strings.torrents.sorts[sort] }))

/**
 * Where a torrent comes in its list for a sort, by its latest progress. A value it hasn't comes last whichever the
 * direction: a size before its file list is read; speeds, peers and seeds while it isn't running; time left while it
 * doesn't download or nothing comes; a ratio before it started; when it finished before it has. Progress counts one
 * that hasn't started as nothing downloaded.
 */
export function torrentSortKey(torrent: Torrent, progress: TorrentProgress | null, sort: TorrentSort): SortKey {
  return { value: sortValue(torrent, progress, sort), id: torrent.id }
}

function sortValue(torrent: Torrent, progress: TorrentProgress | null, sort: TorrentSort): string | number | null {
  const live = torrentStreams(torrent) ? progress : null
  switch (sort) {
    case "added":
      return torrent.addedAt
    case "name":
      return torrentTitle(torrent)
    case "size":
      return torrentSize(torrent, progress)
    case "progress":
      return progress && progress.wanted > 0 ? progress.done / progress.wanted : 0
    case "downloadSpeed":
      return live?.downloadSpeed ?? null
    case "uploadSpeed":
      return live?.uploadSpeed ?? null
    case "ratio":
      return progress && progress.wanted > 0 ? progress.uploaded / progress.wanted : null
    case "seeds":
      return live?.seeds ?? null
    case "peers":
      return live?.peers ?? null
    case "timeLeft":
      return torrent.state === "downloading" ? (progress?.secondsLeft ?? null) : null
    case "finished":
      return torrent.finishedAt
  }
}

/** The size of a torrent's files picked: what its download wants once started, else its files ticked; null until its
 * file list is read. */
export function torrentSize(torrent: Torrent, progress: TorrentProgress | null): number | null {
  if (progress && progress.wanted > 0) return progress.wanted
  const video = torrent.video
  if (!video) return null
  const files = video.sharedFiles ?? []
  if (files.length > 0) return pickedBytes(files, sharedPickedOf(files))
  return video.files && video.files.bytes > 0 ? video.files.bytes : null
}

/** Where torrents stand, in the order their groups come: those moving data first, finished last. (A finished torrent
 * whose files go leaves for History.) */
const TORRENT_STATUSES = [
  "downloading",
  "seeding",
  "reading",
  "ready",
  "stopped",
  "needsAttention",
  "finished",
] as const

type TorrentStatus = (typeof TORRENT_STATUSES)[number]

/** Where a torrent stands, as its status's group says: waiting in line, checking its files and moving them out of the
 * Unfinished folder count as downloading, as the Downloading filter has them. */
function torrentStatus(torrent: Torrent): TorrentStatus {
  switch (torrent.state) {
    case "gettingFileList":
      return "reading"
    case "waiting":
    case "checking":
    case "downloading":
    case "moving":
      return "downloading"
    // Only for a moment, before it leaves for History.
    case "filesMissing":
      return "finished"
    default:
      return torrent.state
  }
}

/** The group of where a torrent stands. */
export function torrentStatusGroup(torrent: Torrent): GroupPlace {
  const status = torrentStatus(torrent)
  return { key: status, label: strings.torrents.statusGroups[status], rank: TORRENT_STATUSES.indexOf(status) }
}

/**
 * The group a torrent falls in: its first tracker's site ("No Tracker" after the others for one found through the DHT
 * alone), its folder, or what picks its folder. A torrent downloading in the Unfinished folder counts by the folder its
 * files move into once complete (`moveTo`). Grouped by rule, one that started goes by what the rules say now while they
 * still give it that folder, else under that folder as an unknown rule's. Without a folder known
 * yet (its file list isn't read), it goes under no heading of its own when grouped by status too, else by where it
 * stands, after the others.
 */
export function torrentGroup(
  torrent: Torrent,
  group: Exclude<TorrentGroup, "none">,
  ruleGroupOf: ((destination: Destination) => GroupPlace) | null,
  byStatus: boolean,
): GroupPlace {
  const known = knownGroup(torrent, group, ruleGroupOf)
  if (known) return known
  if (byStatus) return NO_GROUP
  const status = torrentStatusGroup(torrent)
  return { ...status, rank: AFTER_GROUPS + status.rank }
}

function knownGroup(
  torrent: Torrent,
  group: Exclude<TorrentGroup, "none">,
  ruleGroupOf: ((destination: Destination) => GroupPlace) | null,
): GroupPlace | null {
  switch (group) {
    case "tracker": {
      const name = torrent.trackers[0]?.name
      if (name === undefined) return { key: "no-tracker", label: strings.lists.noTracker, rank: 1 }
      return { key: `tracker:${name.toLowerCase()}`, label: name, rank: 0 }
    }
    case "destination": {
      const folder = torrent.extractedTo ?? torrent.moveTo ?? torrentFolder(torrent)
      return folder === null ? null : folderGroup(folder)
    }
    case "rule": {
      if (torrent.folder !== null) return chosenFolderGroup(torrent.folder)
      const { destination } = torrent
      const startedFor = torrent.extractedTo ?? torrent.moveTo ?? torrent.downloadFolder
      if (!destination || !ruleGroupOf) return null
      if (startedFor !== null && !sameFolder(destination.folder, startedFor)) return unknownRuleGroup(startedFor)
      return ruleGroupOf(destination)
    }
  }
}
