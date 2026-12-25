import type { AddedTorrents } from "./bindings/AddedTorrents"
import type { FolderRule } from "./bindings/FolderRule"
import type { NetworkStatus } from "./bindings/NetworkStatus"
import type { HandlersStatus } from "./bindings/HandlersStatus"
import type { OpenedBy } from "./bindings/OpenedBy"
import type { Torrent } from "./bindings/Torrent"
import type { TorrentHandlers } from "./bindings/TorrentHandlers"
import type { TorrentLayout } from "./bindings/TorrentLayout"
import type { TorrentFolderSettings } from "./bindings/TorrentFolderSettings"
import type { TorrentFolderStatus } from "./bindings/TorrentFolderStatus"
import type { TorrentOptions } from "./bindings/TorrentOptions"
import type { PeerStatus } from "./bindings/PeerStatus"
import type { TorrentFileProgress } from "./bindings/TorrentFileProgress"
import type { TorrentHealth } from "./bindings/TorrentHealth"
import type { TorrentProgress } from "./bindings/TorrentProgress"
import type { TorrentTracker } from "./bindings/TorrentTracker"
import type { TrackerAnswer } from "./bindings/TrackerAnswer"
import type { ButtonVariant } from "./components/Button"
import type { StatusTone } from "./components/StatusMessage"
import { formatBytes, formatContents, formatDuration, formatSpeed, joinDetails } from "./format"
import { describeHold } from "./holds"
import type { FileType } from "./bindings/FileType"
import { contentType } from "./fileTypes"
import { folderCount, pickedBytes, sharedPickSummary, sharedPickedOf, typeTotals, type CountedFile, type TypeTotal } from "./sharedFiles"
import { formatTorrentLimitField, parseTorrentSpeedLimit } from "./speedLimits"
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

/** File count and size shown inline on Row 1 (`TorrentNameLine`) for Slots & Rings rows. */
export interface TorrentNameContents {
  files: string | null
  size: string | null
}

/** Formats file count and (for unstarted torrents) picked/total size for `TorrentNameLine`. */
export function torrentNameContents(
  torrent: Torrent,
  details: "all" | "tracker",
  unstarted: boolean,
): TorrentNameContents {
  const video = torrent.video
  if (!video || !video.files || video.files.count <= 0) return { files: null, size: null }
  if (!unstarted) {
    return {
      files: details === "all" ? strings.torrents.fileCount(video.files.count) : null,
      size: null,
    }
  }
  const shared = video.sharedFiles ?? []
  const picked = shared.length > 0 ? sharedPickedOf(shared) : null
  const partial = picked !== null && picked.size < shared.length
  const files = partial
    ? strings.torrents.pickedFileCount(picked.size, shared.length)
    : details === "all" || video.files.count > 1
      ? strings.torrents.fileCount(video.files.count)
      : null
  const bytes = partial ? pickedBytes(shared, picked) : video.files.bytes
  const size =
    partial || bytes > 0
      ? formatBytes(bytes)
      : files === null
        ? strings.preview.fileContents(1, null)
        : null
  return { files, size }
}

/** Whether `TorrentNameLine` shows the inline file-type icon and label: only in Rings once the progress ring
 * replaces `TorrentTile`, since the tile already shows the file type while `torrentRing` is null. */
export function torrentNameShowsKind(
  torrent: Torrent,
  progress: TorrentProgress | null,
  details: "all" | "tracker",
): boolean {
  return details === "all" && torrentRing(torrent, progress) !== null
}

/** Whether a torrent has several files to pick from, before it starts: its ticks stay once it has. */
export function picksFiles(torrent: Torrent): boolean {
  return (torrent.video?.sharedFiles?.length ?? 0) > 1 && !hasStarted(torrent)
}

/** Whether a torrent has files to show in the files picker: several of them. Before it starts, they're ticked there
 * (`picksFiles`); after, it shows each one's progress. */
export function showsFiles(torrent: Torrent): boolean {
  return (torrent.video?.sharedFiles?.length ?? 0) > 1
}

/** Whether a torrent has started: it has a folder of its own, and what it downloaded is there. */
export function hasStarted(torrent: Torrent): boolean {
  return torrent.downloadFolder !== null
}

/** Whether the engine downloads a torrent now (checking its files or downloading): the close question counts it. */
export function torrentRuns(torrent: Torrent): boolean {
  return torrent.state === "checking" || torrent.state === "downloading"
}

/** Whether `TorrentEdgeBar` renders a visible 4 px bottom bar for this torrent in the given layout. */
export function torrentHasEdgeBar(
  torrent: Torrent,
  progress: TorrentProgress | null,
  piecesOnly = false,
): boolean {
  if (torrent.state === "downloading" && Boolean(progress?.pieces)) return true
  return !piecesOnly && (torrentRuns(torrent) || torrent.state === "moving")
}

/** How many torrents are not finished yet, for the Torrents tab badge. */
export function unfinishedTorrentCount(torrents: readonly Pick<Torrent, "state">[]): number {
  return torrents.filter((torrent) => torrent.state !== "finished").length
}

/** Whether the engine runs a torrent now, downloading or seeding, so its progress streams: not a seed the Pause button
 * holds back, which shows what was kept of it. */
export function torrentStreams(torrent: Torrent): boolean {
  return torrentRuns(torrent) || (torrent.state === "seeding" && !seedingPaused(torrent))
}

/** Why its files were checked again when it started, while it says so: not once they're found missing, which says it
 * already. */
export function filesChangedNotice(torrent: Torrent): string | null {
  if (torrent.problem?.kind === "filesMissing" || torrent.problem?.kind === "filesGone") return null
  return torrent.filesChanged
}

/** Whether Resume Seeding applies: a finished torrent whose archive/files are still on disk. */
export function canResumeSeeding(torrent: Torrent): boolean {
  return torrent.state === "finished" && hasStarted(torrent) && !torrent.archivesCleaned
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
    case "filesGone":
    case "moveFailed":
      return hasStarted(torrent)
    default:
      return false
  }
}

/** Whether Locate Files… applies: a torrent still downloading whose files went (needing attention, some of what it
 * downloaded gone). A finished one whose files go leaves for History, where its own Locate Files… finds them. */
export function canLocateFiles(torrent: Torrent): boolean {
  return torrent.state === "needsAttention" && torrent.problem?.kind === "filesGone"
}

/** Whether Restart applies: a torrent started, whatever it's doing since. */
export function canRestart(torrent: Torrent): boolean {
  return hasStarted(torrent) && torrent.state !== "gettingFileList" && torrent.state !== "ready"
}

/** Whether a started torrent's folder or rule can change now, its files following: not while they move already or
 * its archives unpack, nor once they're missing (Locate Files… then) or a move of them failed (Try Again). One
 * downloading apart only changes where it moves once complete. Before it starts, the destination line picks them. */
export function canMoveFiles(torrent: Torrent): boolean {
  if (!hasStarted(torrent) || torrent.unpacking) return false
  switch (torrent.state) {
    case "waiting":
    case "checking":
    case "downloading":
    case "stopped":
    case "seeding":
    case "finished":
      return true
    case "needsAttention": {
      const kind = torrent.problem?.kind
      return kind !== "filesGone" && kind !== "moveFailed"
    }
    default:
      return false
  }
}

/** What a started torrent is doing, first on its line: "Downloading", "Slow", "Stalled", "No Peers", "Checking
 * Files"… Null for one that hasn't started, or that needs attention (its message says why). A download without peers
 * for as long as Health Colors says is No Peers, before Stalled (nothing moved for a minute) and Slow. */
export function torrentStage(torrent: Torrent, progress: TorrentProgress | null): string | null {
  const stages = strings.torrents.stages
  switch (torrent.state) {
    case "waiting":
      return stages.waiting
    case "checking":
      return stages.checking
    case "downloading":
      if (progress?.health === "noPeers") return stages.noPeers
      if (progress?.stalled) return stages.stalled
      return progress?.health === "slow" ? stages.slow : stages.downloading
    case "stopped":
      return stages.stopped
    case "seeding":
      if (seedingPaused(torrent)) return stages.seedingPaused
      return (progress?.checked ?? null) === null ? stages.seeding : stages.checking
    case "finished":
      return torrent.unpacking ? stages.unpacking : stages.finished
    case "moving":
      return stages.moving
    default:
      return null
  }
}

/** A torrent's color, on its tile and its stage (DESIGN.md → Torrent Health): while it downloads, its health once the
 * core knows it (`TorrentHealth`: green, amber or red), amber at least once it's Stalled (nothing moved for a minute,
 * which may come before Slow when For at Least is longer); the accent while it seeds; green once it's finished (0.2.89,
 * Fuzen's pick: gray read as inactive), unless it's unpacking; none otherwise, a seed being checked or held back by the
 * Pause button included. */
export type TorrentTone = TorrentHealth | "seeding" | "finished"

export function torrentTone(torrent: Torrent, progress: TorrentProgress | null): TorrentTone | null {
  if (torrent.state === "downloading") {
    const health = progress?.health ?? null
    return progress?.stalled && health !== "noPeers" ? "slow" : health
  }
  if (torrent.state === "seeding" && !seedingPaused(torrent) && (progress?.checked ?? null) === null) return "seeding"
  if (torrent.state === "finished" && !torrent.unpacking) return "finished"
  return null
}

/** Whether a torrent waits on someone rather than works (paused, waiting in line, needing attention, or held back by
 * the Pause button): a ring without a tone is then gray rather than the accent (Rings, 0.2.89,
 * as the mock-up had it). */
export function torrentIdle(torrent: Torrent): boolean {
  return (
    torrent.state === "stopped" ||
    torrent.state === "waiting" ||
    torrent.state === "needsAttention" ||
    torrent.hold?.kind === "paused"
  )
}

/** A seed the title bar's Pause button holds back: it shares nothing until seeding is resumed. */
export function seedingPaused(torrent: Torrent): boolean {
  return torrent.state === "seeding" && torrent.hold?.kind === "paused"
}

/** Why a torrent waits, as a sentence: what holds a waiting one back, or the Pause button holding one back from
 * downloading, being read or seeding. Null when nothing does. */
export function torrentHold(torrent: Torrent): string | null {
  const hold = torrent.hold
  if (hold?.kind === "paused") {
    switch (torrent.state) {
      case "waiting":
      case "gettingFileList":
      case "seeding":
        return strings.torrents.paused[torrent.state]
      default:
        return null
    }
  }
  return torrent.state === "waiting" && hold ? describeHold(hold) : null
}

/** What a torrent holds, as a file type's ID (Settings → File Types), as the rules' Kind sees it (`contentType`): the
 * type of most of its files picked, or Mixed; by its name for a torrent of one file (which lists none). Null before
 * its file list is read. */
export function torrentKind(torrent: Torrent, types: readonly FileType[]): string | null {
  const video = torrent.video
  if (!video) return null
  return contentType(types, { ...video, title: torrent.name ?? video.title }, null)
}

/** A stat its tone is about, tinted with it. */
export type TorrentCulprit = "downloadSpeed" | "peers"

/** A started torrent's stats as its row's slots show them, each in its own place, so the same stat sits at the same
 * spot on every row: null where one doesn't apply, its slot left empty. */
export interface TorrentSlots {
  stage: string | null
  /** After the stage: how far it is downloaded, checked or moved, "62%". */
  percent: string | null
  /** "3.1 GB of 5.0 GB" while some is missing, else the size of its files picked. */
  size: string | null
  downloadSpeed: string | null
  uploadSpeed: string | null
  /** "12 / 38", the peers with the whole torrent of those connected, while it downloads; "4 peers" while it seeds. */
  peers: string | null
  /** "0.04", or "0.62 of 1.00" while it seeds toward a ratio. */
  ratio: string | null
  /** While it downloads, at its speed ("∞" while nothing comes); while it seeds toward a time, until then. */
  timeLeft: string | null
  /** After the slots: where it moves to, or that it seeds until stopped. */
  note: string | null
  /** The stats its tone is about: the speed when it's slow, the peers and the speed when it has none. */
  culprits: readonly TorrentCulprit[]
}

export function torrentSlots(torrent: Torrent, progress: TorrentProgress | null): TorrentSlots {
  const text = strings.torrents
  const slots: TorrentSlots = {
    stage: torrentStage(torrent, progress),
    percent: null,
    size: null,
    downloadSpeed: null,
    uploadSpeed: null,
    peers: null,
    ratio: null,
    timeLeft: null,
    note: null,
    culprits: [],
  }
  if (!progress) return slots
  const tone = torrentTone(torrent, progress)
  const percent = (fraction: number) => text.slots.percent(Math.floor(Math.min(Math.max(fraction, 0), 1) * 100))
  const whole = formatBytes(progress.wanted)
  const done = progress.done < progress.wanted ? text.progress(formatBytes(progress.done), whole) : whole
  const ratio = formatRatio(progress)
  const downloaded = progress.wanted > 0 ? progress.done / progress.wanted : 0
  switch (torrent.state) {
    case "downloading":
      return {
        ...slots,
        percent: percent(downloaded),
        size: done,
        downloadSpeed: formatSpeed(progress.downloadSpeed),
        uploadSpeed: formatSpeed(progress.uploadSpeed),
        peers: text.slots.seedsOfPeers(progress.seeds, progress.peers),
        ratio,
        timeLeft: progress.secondsLeft === null ? text.slots.noTimeLeft : formatDuration(progress.secondsLeft),
        culprits: tone === "noPeers" ? ["downloadSpeed", "peers"] : tone === "slow" ? ["downloadSpeed"] : [],
      }
    case "checking":
      return { ...slots, percent: progress.checked === null ? null : percent(progress.checked), size: done, ratio }
    case "seeding": {
      if (progress.checked !== null) return { ...slots, percent: percent(progress.checked), size: whole, ratio }
      const target = progress.seedingTarget
      return {
        ...slots,
        size: whole,
        uploadSpeed: formatSpeed(progress.uploadSpeed),
        peers: text.slots.peerCount(progress.peers),
        ratio:
          target?.kind === "ratioOrTime" && ratio !== null
            ? text.slots.ofGoal(ratio, (target.ratioHundredths / 100).toFixed(2))
            : ratio,
        timeLeft: target?.kind === "ratioOrTime" ? formatDuration(target.secondsLeft) : null,
        note: target?.kind === "untilStopped" ? text.untilStopped : null,
      }
    }
    case "finished":
    case "filesMissing":
      return { ...slots, size: whole, ratio }
    case "moving":
      return {
        ...slots,
        percent: progress.wanted > 0 && torrent.moved !== null ? percent(torrent.moved / progress.wanted) : null,
        size: whole,
        note: torrent.moveTo === null ? null : text.movingTo(torrent.moveTo),
      }
    default:
      // Waiting in line again, paused, or needing attention.
      return { ...slots, percent: percent(downloaded), size: done, ratio }
  }
}

/** A cell of a downloading torrent's piece map (`TorrentProgress::pieces`): its pieces all had, some, none, one at
 * least that no peer connected has, or only pieces of files left out. */
export type PieceKind = "had" | "some" | "missing" | "unavailable" | "leftOut"

const PIECE_KINDS: Record<string, PieceKind> = { h: "had", p: "some", m: "missing", u: "unavailable", "-": "leftOut" }

/** A run of cells of the same kind, drawn as one stretch of the bar. */
export interface PieceRun {
  kind: PieceKind
  length: number
}

/** The piece map's cells as runs, in order; a letter it doesn't know counts as missing. */
export function pieceRuns(map: string): PieceRun[] {
  const runs: PieceRun[] = []
  for (const letter of map) {
    const kind = PIECE_KINDS[letter] ?? "missing"
    const last = runs.at(-1)
    if (last?.kind === kind) last.length += 1
    else runs.push({ kind, length: 1 })
  }
  return runs
}

/** What a started torrent's ring shows (Rings): how far it is, from 0 to 1, and the text inside it. */
export interface TorrentRingValue {
  value: number
  /** Its percent; its ratio while it seeds (the ring then fills toward its target ratio, full without one); none once
   * it's finished (a check). */
  center: string | null
}

/** A started torrent's ring: downloaded, checked or moved as far as its bar is, or seeded toward its ratio. Null before
 * it starts. */
export function torrentRing(torrent: Torrent, progress: TorrentProgress | null): TorrentRingValue | null {
  if (!hasStarted(torrent) || !progress) return null
  const clamped = (fraction: number) => Math.min(Math.max(fraction, 0), 1)
  if (torrent.state === "finished") return { value: 1, center: null }
  if (torrent.state === "seeding" && progress.checked === null) {
    const target = progress.seedingTarget
    const goal = target?.kind === "ratioOrTime" ? target.ratioHundredths / 100 : null
    return {
      value: goal !== null && progress.wanted > 0 ? clamped(progress.uploaded / progress.wanted / goal) : 1,
      center: formatRatio(progress),
    }
  }
  const fraction = clamped(progress.checked ?? torrentFraction(torrent, progress) ?? 0)
  return { value: fraction, center: strings.torrents.slots.percent(Math.floor(fraction * 100)) }
}

/** What it uploaded in all over the size of its files picked, as "0.25", so a torrent whose files were already there
 * has one too; null without a size. */
export function formatRatio(progress: TorrentProgress): string | null {
  if (progress.wanted <= 0) return null
  return (progress.uploaded / progress.wanted).toFixed(2)
}

/** How far its bar is filled, from 0 to 1: the files picked downloaded, or how far they're checked while the engine
 * checks them. Undefined without progress, for a bar that slides. */
export function torrentFraction(torrent: Torrent, progress: TorrentProgress | null): number | undefined {
  if (!progress) return undefined
  if (torrent.state === "checking") return progress.checked ?? undefined
  if (torrent.state === "moving") return progress.wanted > 0 ? (torrent.moved ?? 0) / progress.wanted : undefined
  return progress.wanted > 0 ? progress.done / progress.wanted : 0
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

/** The Torrents view's filters, in the sidebar's order. */
export const TORRENT_FILTERS = [
  "all",
  "ready",
  "downloading",
  "seeding",
  "active",
  "stalled",
  "stopped",
  "finished",
  "needsAttention",
] as const

export type TorrentFilter = (typeof TORRENT_FILTERS)[number]

export function isTorrentFilter(id: string): id is TorrentFilter {
  return (TORRENT_FILTERS as readonly string[]).includes(id)
}

/** Whether a torrent fits a filter, by its latest progress for Active (data moving now, either way, downloading or
 * seeding) and Stalled (running, nothing moved for a minute). Downloading is every torrent started and not stopped,
 * seeding, finished or failed: waiting in line, checking its files, downloading, or moving them into its folder. */
export function fitsFilter(torrent: Torrent, progress: TorrentProgress | null, filter: TorrentFilter): boolean {
  switch (filter) {
    case "all":
      return true
    case "ready":
      return torrent.state === "ready"
    case "downloading":
      return torrent.state === "waiting" || torrentRuns(torrent) || torrent.state === "moving"
    case "seeding":
      return torrent.state === "seeding"
    case "active":
      return torrentStreams(torrent) && progress !== null && (progress.downloadSpeed > 0 || progress.uploadSpeed > 0)
    case "stalled":
      return torrent.state === "downloading" && progress?.stalled === true
    case "stopped":
      return torrent.state === "stopped"
    case "finished":
      return torrent.state === "finished"
    case "needsAttention":
      return torrent.state === "needsAttention"
  }
}

/** How many torrents fit each filter, each with its latest progress. */
export function filterCounts(
  torrents: readonly Torrent[],
  progressOf: (torrent: Torrent) => TorrentProgress | null,
): Record<TorrentFilter, number> {
  const counts = Object.fromEntries(TORRENT_FILTERS.map((filter) => [filter, 0])) as Record<TorrentFilter, number>
  for (const torrent of torrents) {
    const progress = progressOf(torrent)
    for (const filter of TORRENT_FILTERS) if (fitsFilter(torrent, progress, filter)) counts[filter] += 1
  }
  return counts
}

/** How much of a file is downloaded, as its details show it: "45%", Left Out for a file not picked, or a dash while
 * it isn't known. */
export function fileProgressText(file: TorrentFileProgress): string {
  const text = strings.torrents.details
  if (!file.picked) return text.notPicked
  if (file.done === null) return text.notKnown
  return text.percent(file.size > 0 ? Math.floor((file.done / file.size) * 100) : 100)
}

/** A file's progress as the files picker shows it: its words (`fileProgressText`), and how far it is for its bar, null
 * for a file left out or while that isn't known. */
export function fileProgress(file: TorrentFileProgress): { text: string; fraction: number | null } {
  return {
    text: fileProgressText(file),
    fraction: file.picked && file.done !== null ? (file.size > 0 ? file.done / file.size : 1) : null,
  }
}

/** What the details panel says a torrent holds, at a glance (`torrentContentsSummary`). */
export interface TorrentContentsSummary {
  /** "24 files · 8.4 GB · 3 folders", or "12 of 24 files · 3.1 GB of 8.4 GB" while some are left out. */
  line: string
  /** What the whole torrent holds, ticked or not: "24 files · 8.4 GB · 3 folders" (the files picker's header, over
   * its own count of the files ticked). */
  whole: string
  /** Each type's files, in the type boxes' order. */
  types: TypeTotal[]
  /** It started: each type says how much of it is downloaded. */
  started: boolean
}

/** What a torrent holds: its files picked of all of them, their size and how many folders they're in, then each type's
 * files with their size and, once it started, how much of them is downloaded. Before it starts, by its file list and its
 * ticks as they change (`Torrent.video`); after, by its details' files (`TorrentDetails.files`), which say how much of
 * each is downloaded, as do a one-file torrent's, whose file list lists none. Null while neither has a file. */
export function torrentContentsSummary(
  torrent: Torrent,
  detailed: readonly TorrentFileProgress[] | null,
  fileTypes: readonly FileType[],
): TorrentContentsSummary | null {
  const started = hasStarted(torrent)
  const listed = torrent.video?.sharedFiles ?? []
  const files: readonly CountedFile[] =
    (started || listed.length === 0) && detailed && detailed.length > 0 ? detailed : listed
  if (files.length === 0) return null
  const text = strings.torrents.details
  const types = typeTotals(files, fileTypes)
  const count = files.length
  const picked = files.filter((file) => file.picked).length
  const bytes = types.reduce((sum, type) => sum + type.bytes, 0)
  const pickedBytes = types.reduce((sum, type) => sum + type.pickedBytes, 0)
  const folders = folderCount(files)
  return {
    line: joinDetails([
      text.contentsFiles(picked, count),
      text.contentsSize(formatBytes(pickedBytes), picked < count ? formatBytes(bytes) : null),
      folders > 0 && text.folders(folders),
    ]),
    whole: joinDetails([text.contentsFiles(count, count), formatBytes(bytes), folders > 0 && text.folders(folders)]),
    types,
    started,
  }
}

/** How much of a type's files picked is downloaded, "45%", once a torrent started: Left Out when none is picked, a
 * dash while it isn't known. */
export function typeProgressText(total: TypeTotal): string {
  const text = strings.torrents.details
  if (total.picked === 0) return text.notPicked
  if (total.doneBytes === null) return text.notKnown
  return text.percent(total.pickedBytes > 0 ? Math.floor((total.doneBytes / total.pickedBytes) * 100) : 100)
}

/** A tracker's last answer, in words. */
export function trackerAnswerText(answer: TrackerAnswer): string {
  const text = strings.torrents.details
  switch (answer.kind) {
    case "notYet":
      return text.trackerNotYet
    case "working":
      return text.trackerWorking(answer.peers)
    case "refused":
      return text.trackerRefused(answer.message)
    case "unreachable":
      return text.trackerUnreachable(answer.message)
  }
}

/** What Copy Tracker URL and Copy Tracker Name copy of a torrent's trackers: every address, and their names each once,
 * in the torrent's order, one per line. */
export function trackerCopies(trackers: readonly TorrentTracker[]): { urls: string[]; names: string[] } {
  return {
    urls: trackers.map((tracker) => tracker.url),
    names: [...new Set(trackers.map((tracker) => tracker.name))],
  }
}

/** A tracker's name by its address, among a torrent's trackers: the address itself for one it doesn't list. */
export function trackerName(trackers: readonly TorrentTracker[], url: string): string {
  return trackers.find((tracker) => tracker.url === url)?.name ?? url
}

/** The folder a torrent's content ends up in, as the details panel shows it: extracted destination for split pure-archive
 * torrents, else the one it started in, else the one picked for it, else the rules'. */
export function torrentFolder(torrent: Torrent): string | null {
  return torrent.extractedTo ?? torrent.downloadFolder ?? torrent.folder ?? torrent.destination?.folder ?? null
}

/** A torrent's file's full path: its folder's, then its path in the torrent ("/" between its parts). */
export function torrentFilePath(folder: string, path: string): string {
  return [folder.replace(/[\\/]+$/, ""), ...path.split("/").filter(Boolean)].join("\\")
}

/** A ratio in hundredths as Settings → Torrents shows it: "1.00". */
export function ratioField(hundredths: number): string {
  return (hundredths / 100).toFixed(2)
}

/** A ratio typed in Settings → Torrents ("1.5", or "1,5" as French keyboards type it), in hundredths; null for anything
 * but a number above 0. */
export function parseRatioField(text: string): number | null {
  const value = numberTyped(text)
  return value === null ? null : Math.max(1, Math.round(value * 100))
}

/** A time in minutes as Settings → Torrents shows it, in hours: "24", "0.5". */
export function hoursField(minutes: number): string {
  return String(Math.round((minutes / 60) * 100) / 100)
}

/** Hours typed in Settings → Torrents, in minutes (a test can type 0.05 for 3); null for anything but a number above 0. */
export function parseHoursField(text: string): number | null {
  const value = numberTyped(text)
  return value === null ? null : Math.max(1, Math.round(value * 60))
}

/** A speed limit in bytes a second as Settings → Torrents shows it (`512K`, `10M`, `1.5G`), empty for none. */
export function speedLimitField(bytes: number | null): string {
  return formatTorrentLimitField(bytes)
}

/** A speed limit typed in Settings → Torrents (in KiB/s by default, or with K, M, or G): its bytes a second, `none`
 * when empty or 0, or null for anything else. */
export function parseSpeedLimitField(text: string): number | "none" | null {
  const parsed = parseTorrentSpeedLimit(text)
  if (parsed.kind === "empty") return "none"
  return parsed.kind === "valid" ? parsed.bytes : null
}

/** Health Colors' speed as Settings → Torrents shows it, in KB/s. */
export function slowBelowField(bytes: number): string {
  return String(Math.round(bytes / 1024))
}

/** Health Colors' speed typed, in KB/s: its bytes a second, or null for anything but a number above 0. */
export function parseSlowBelowField(text: string): number | null {
  const value = numberTyped(text)
  return value === null ? null : Math.max(1, Math.round(value * 1024))
}

/** Health Colors' For at Least choices, in seconds (from `FEWEST_SLOW_SECONDS` to `MOST_SLOW_SECONDS` in the
 * core). */
export const SLOW_FOR_CHOICES: readonly number[] = [30, 60, 120, 300, 600]

/** The lowest port Settings → Torrents takes (`LOWEST_TORRENT_PORT` in the core). */
const LOWEST_PORT = 1024

/** The fewest and the most peers per torrent Settings → Torrents takes (`FEWEST_PEERS_PER_TORRENT` and
 * `MOST_PEERS_PER_TORRENT` in the core). */
const FEWEST_PEERS = 2
const MOST_PEERS = 1000

/** Most Peers per Torrent as Settings → Torrents shows it, empty for the engine's own. */
export function peersField(peers: number | null): string {
  return peers === null ? "" : String(peers)
}

/** Most Peers per Torrent typed in Settings → Torrents: `engine` when empty, else a whole number from 2 to 1000, or
 * null for anything else. */
export function parsePeersField(text: string): number | "engine" | null {
  const trimmed = text.trim()
  if (trimmed === "") return "engine"
  if (!/^\d+$/.test(trimmed)) return null
  const peers = Number(trimmed)
  return peers >= FEWEST_PEERS && peers <= MOST_PEERS ? peers : null
}

/** A port typed in Settings → Torrents; null for anything but a whole number from 1024 to 65535. */
export function parsePortField(text: string): number | null {
  const trimmed = text.trim()
  if (!/^\d+$/.test(trimmed)) return null
  const port = Number(trimmed)
  return port >= LOWEST_PORT && port <= 65535 ? port : null
}

/** One line of what Settings → Torrents says of the engine's network. */
export interface NetworkLine {
  tone: StatusTone
  message: string
  detail?: string
}

/** What Settings → Torrents says of who opens magnet links or .torrent files: Tsundoku as a success, another app or
 * another copy as a warning while the switch asks for Tsundoku, anything else as a plain line. */
export function openedByLine(
  what: "magnet" | "torrentFiles",
  openedBy: OpenedBy,
  switchedOn: boolean,
): { tone: StatusTone; message: string; detail?: string } {
  const text = strings.settings.openedBy(what)
  const notUs: StatusTone = switchedOn ? "warning" : "neutral"
  switch (openedBy.kind) {
    case "thisCopy":
      return { tone: "success", message: text.thisCopy }
    case "otherCopy":
      return { tone: notUs, message: text.otherCopy, detail: openedBy.path }
    case "otherApp":
      return { tone: notUs, message: text.otherApp(openedBy.name) }
    case "windowsAsks":
      return { tone: "neutral", message: text.windowsAsks }
    case "nobody":
      return { tone: "neutral", message: text.nobody }
  }
}

/** Whether Settings → Torrents offers Windows' Default Apps settings: a switch is on and Tsundoku doesn't open them. */
export function offersDefaultApps(status: HandlersStatus, handlers: TorrentHandlers): boolean {
  return (
    (handlers.magnet && status.magnet.kind !== "thisCopy") ||
    (handlers.torrentFiles && status.torrentFiles.kind !== "thisCopy")
  )
}

/** The folder .torrent files are taken from, as Settings → Torrents shows it: the one picked, else the one the core
 * gives (the Downloads folder), empty while neither is known. */
export function shownTorrentFolder(settings: TorrentFolderSettings, status: TorrentFolderStatus | undefined): string {
  return settings.folder ?? status?.folder ?? ""
}

/** Whether Settings → Torrents says the folder can't be found: only while files are taken from it. */
export function torrentFolderMissing(status: TorrentFolderStatus | undefined): boolean {
  return status?.state === "missing"
}

/** What Settings → Torrents says of the engine's network under its port, a line each: where it listens, the router's
 * answer, and whether a peer from outside connected in. Only what the engine knows. */
export function networkLines(status: NetworkStatus, port: number, proxy: string | null = null): NetworkLine[] {
  const text = strings.settings.network
  if (status.kind === "notRunning") return [{ tone: "neutral", message: text.notRunning }]
  if (status.kind === "proxied") {
    const lines: NetworkLine[] = [{ tone: "neutral", message: text.proxied(proxy ?? "") }]
    if (status.connected) lines.push({ tone: "success", message: text.proxyConnected })
    else if (status.error !== null) lines.push({ tone: "danger", message: text.proxyFailed, detail: status.error })
    else lines.push({ tone: "neutral", message: text.proxyNotConnected })
    return lines
  }
  const lines: NetworkLine[] = []
  const listening = status.listening
  switch (listening.kind) {
    case "opening":
      lines.push({ tone: "neutral", message: text.opening(port) })
      break
    case "listening":
      lines.push({ tone: "success", message: text.listening(port) })
      break
    case "elsewhere":
      lines.push({ tone: "warning", message: text.elsewhere(port, listening.port, listening.taken) })
      break
    case "failed":
      lines.push({ tone: "danger", message: text.failed(port, listening.taken), detail: listening.error })
      break
  }
  const forwarding = status.forwarding
  switch (forwarding.kind) {
    case "off":
      lines.push({ tone: "neutral", message: text.forwardingOff })
      break
    case "noAnswer":
      lines.push({ tone: "neutral", message: text.noAnswer })
      break
    case "forwarded": {
      const by = text.mappers[forwarding.by]
      const own = listening.kind === "elsewhere" ? listening.port : port
      lines.push({
        tone: "success",
        message: forwarding.port === own ? text.forwarded(by) : text.forwardedAs(forwarding.port, by),
      })
      break
    }
    case "failed":
      lines.push({ tone: "warning", message: text.notForwarded(text.mappers[forwarding.by]), detail: forwarding.error })
      break
  }
  if (status.connectedInV4) {
    lines.push({ tone: "success", message: text.connectedIn(status.connectedInV6 ? "IPv4 and IPv6" : "IPv4") })
  } else if (status.connectedInV6) {
    lines.push({ tone: "success", message: text.connectedInV6Only })
  } else {
    lines.push({ tone: "neutral", message: text.notConnectedInYet })
  }
  return lines
}

/** Whether the engine looks peers up through the DHT, as Settings → Torrents has it: never through a proxy. */
export function dhtOn(options: Pick<TorrentOptions, "dht" | "proxy">): boolean {
  return options.dht && options.proxy === null
}

/** A proxy's address as Settings → Torrents says it: "host:port", an IPv6 address in brackets. */
export function proxyAddress(host: string, port: number): string {
  return `${host.includes(":") ? `[${host}]` : host}:${port}`
}

/** A proxy's port typed in Settings → Torrents; null for anything but a whole number from 1 to 65535. */
export function parseProxyPortField(text: string): number | null {
  const trimmed = text.trim()
  if (!/^\d+$/.test(trimmed)) return null
  const port = Number(trimmed)
  return port >= 1 && port <= 65535 ? port : null
}

/** A proxy's host typed in Settings → Torrents: trimmed, `none` when empty (no proxy), null with a space inside. */
export function parseProxyHostField(text: string): string | "none" | null {
  const trimmed = text.trim()
  if (trimmed === "") return "none"
  return /\s/.test(trimmed) ? null : trimmed
}

/** A number above 0 typed with a point or a comma; null for anything else. */
function numberTyped(text: string): number | null {
  const trimmed = text.trim().replace(",", ".")
  const value = trimmed === "" ? Number.NaN : Number(trimmed)
  return Number.isFinite(value) && value > 0 ? value : null
}

/** The peers, the fastest first. */
export function peersBySpeed(peers: readonly PeerStatus[]): PeerStatus[] {
  return [...peers].sort(
    (first, second) =>
      second.downloadSpeed + second.uploadSpeed - (first.downloadSpeed + first.uploadSpeed) ||
      first.address.localeCompare(second.address),
  )
}

/** Compact row Size formatting: `"3.1 / 5.0 GB"` (omitting duplicate units) while incomplete, else `"5.0 GB"`. */
export function compactTorrentSize(torrent: Torrent, progress: TorrentProgress | null): string | null {
  if (!progress) return null
  const whole = formatBytes(progress.wanted)
  if (
    progress.done < progress.wanted &&
    torrent.state !== "seeding" &&
    torrent.state !== "finished" &&
    torrent.state !== "filesMissing" &&
    torrent.state !== "moving"
  ) {
    const doneText = formatBytes(progress.done)
    const splitUnit = (value: string): [string, string] => {
      const space = value.lastIndexOf(" ")
      return space === -1 ? [value, ""] : [value.slice(0, space), value.slice(space + 1)]
    }
    const [doneNum, doneUnit] = splitUnit(doneText)
    const [, wholeUnit] = splitUnit(whole)
    return strings.torrents.compactProgress(
      doneUnit !== "" && doneUnit === wholeUnit ? doneNum : doneText,
      whole,
    )
  }
  return whole
}

/** Destination folder and source shown in Compact row hover tooltips and inline folder/rule button tooltips. */
export interface TorrentDestinationInfo {
  folder: string
  source: string | null
  tooltip: string
}

/** Resolves a torrent's effective destination folder, source label, and two-line hover tooltip. */
export function torrentDestinationInfo(
  torrent: Torrent,
  rules: readonly FolderRule[] | undefined,
  ruleLabel: (number: number) => string,
): TorrentDestinationInfo | null {
  if (torrent.moveTo !== null && torrent.downloadFolder !== null) {
    const source = strings.torrents.movesTo(torrent.moveTo)
    const line1 = strings.preview.savesIn(torrent.downloadFolder)
    return { folder: torrent.downloadFolder, source, tooltip: `${line1}\n${source}` }
  }
  const folder = torrentFolder(torrent)
  if (!folder) return null
  const sources = strings.preview.destinationSources
  let source: string | null = null
  if (torrent.folder) {
    source = sources.chosen
  } else if (torrent.ruleId) {
    const index = rules?.findIndex((rule) => rule.id === torrent.ruleId) ?? -1
    if (index >= 0) source = sources.pickedRule(ruleLabel(index + 1))
  } else if (torrent.destination) {
    const destSource = torrent.destination.source
    switch (destSource.kind) {
      case "rule":
        source = sources.rule(ruleLabel(destSource.number))
        break
      case "preset":
        source = sources.preset
        break
      case "downloadFolder":
        source = sources.downloadFolder
        break
      case "chosen":
        source = sources.chosen
        break
      case "package":
        source = sources.package(destSource.name)
        break
    }
  }
  const line1 = strings.preview.savesIn(folder)
  return { folder, source, tooltip: source ? `${line1}\n${source}` : line1 }
}

/** In Compact mode, primary row action icons omit their `secondary` bordered box to fit cleanly in 40px rows. */
export function torrentRowButtonVariant(
  layout: TorrentLayout,
  variant: ButtonVariant | undefined,
): ButtonVariant | undefined {
  return layout === "compact" ? "ghost" : variant
}
