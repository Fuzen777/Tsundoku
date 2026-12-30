import { hashKey, type QueryClient } from "@tanstack/react-query"
import { useEffect, useState } from "react"
import {
  confirmWithUser,
  getBackgroundOptions,
  onCloseRequested,
  onDownloadProgress,
  onExactBandwidthSpeeds,
  onPackagesChanged,
  onPendingChanged,
  onPendingLoadMore,
  onQueueChanged,
  onTorrentProgress,
  onTorrentsChanged,
  onWatchedChanged,
  onWatchedProgress,
  queryKeys,
} from "./api"
import { downloadMoves, downloadsSpeed, torrentsSpeed, type Bandwidth } from "./bandwidth"
import type { DownloadProgress } from "./bindings/DownloadProgress"
import type { ExactBandwidthSpeeds } from "./bindings/ExactBandwidthSpeeds"
import type { ListArrangements } from "./bindings/ListArrangements"
import type { ListingProgress } from "./bindings/ListingProgress"
import type { QueueItem } from "./bindings/QueueItem"
import type { Torrent } from "./bindings/Torrent"
import type { TorrentProgress } from "./bindings/TorrentProgress"
import type { WatchedSettings } from "./bindings/WatchedSettings"
import type { WatchedShow } from "./bindings/WatchedShow"
import type { WatchedSource } from "./bindings/WatchedSource"
import { forgetPickersBut } from "./keptPickers"
import { createLiveStore } from "./liveStore"
import { dispatchPendingLoadMoreEvent } from "./pendingLoadMore"
import { changeListArrangements } from "./queries"
import { presentWatched, setHoldEnabled } from "./heldChecks"
import { syncCheckWave } from "./watchedCheckWave"
import { resolveDownloadProgress } from "./queueItems"
import { combinedFraction } from "./queueSources"
import { strings } from "./strings"
import { torrentRuns, torrentStreams } from "./torrents"
import { checkFoundItems } from "./watchedSources"

/*
  Keeps the UI's copy of the download queue, the pending links, the torrents and the watched sources current from the
  core's events: queue-changed, pending-changed, torrents-changed and watched-changed replace them in React Query (a
  check that finds something also turns Watched to All New Items), and download-progress and torrent-progress update
  each running item's progress several times a second, outside it.
*/

const progress = createLiveStore<number, DownloadProgress>()
/** Each torrent downloading's progress, by its ID, every second. */
const torrentProgress = createLiveStore<number, TorrentProgress>()
/** Each watched source's live check progress while checking. */
const watchedProgress = createLiveStore<number, ListingProgress>()

/** How long a download that just finished counts as just finished: its row's flash, and a little more. */
const JUST_FINISHED_MS = 1500
/** The downloads that finished in the last moment, while the app watched: their rows flash (`justFinished`). */
const justFinishedIds = new Set<number>()

/** Whether a download finished a moment ago, for its row or picture to flash once as it's drawn (DESIGN.md → Motion).
 * A row drawn again in another group (Done) flashes there. */
export function justFinished(id: number): boolean {
  return justFinishedIds.has(id)
}

/** Starts listening to the queue's events, and decides what closing the window does: with the tray on, it hides;
 * otherwise, it asks first while downloads run, torrents downloading included. Called once, before the first render
 * (main.tsx). */
export function trackQueue(queryClient: QueryClient): void {
  let doneIds = new Set<number>()
  void onQueueChanged((items) => {
    // Those done now that weren't in the copy the UI had: none when it had none yet.
    const before = queryClient.getQueryData<QueueItem[]>(queryKeys.queue)
    if (before) {
      const doneBefore = new Set(before.filter((item) => item.state === "done").map((item) => item.id))
      for (const item of items) {
        if (item.state !== "done" || doneBefore.has(item.id)) continue
        justFinishedIds.add(item.id)
        setTimeout(() => justFinishedIds.delete(item.id), JUST_FINISHED_MS)
      }
    }
    queryClient.setQueryData(queryKeys.queue, items)
    // A pending link or a watched item may now be downloaded already or queued.
    void queryClient.invalidateQueries({ queryKey: queryKeys.pending })
    void queryClient.invalidateQueries({ queryKey: queryKeys.watched })
    void queryClient.invalidateQueries({ queryKey: queryKeys.packages })
    // A download that finished is in the history now. Only then is the history read again, since an open History
    // reads every page it has shown.
    const done = new Set(items.filter((item) => item.state === "done").map((item) => item.id))
    const finished = [...done].some((id) => !doneIds.has(id))
    doneIds = done
    if (finished) {
      void queryClient.invalidateQueries({ queryKey: queryKeys.history })
      void queryClient.invalidateQueries({ queryKey: queryKeys.historyFilters })
      void queryClient.invalidateQueries({ queryKey: queryKeys.videoDownloads })
      void queryClient.invalidateQueries({ queryKey: queryKeys.leftOutFiles })
      void queryClient.invalidateQueries({ queryKey: queryKeys.leftOutSharedFiles })
    }
    for (const item of items) {
      if (downloadMoves(item) && item.progress) {
        progress.set(item.id, item.progress)
      } else {
        progress.delete(item.id)
      }
    }
  })
  let recordedTorrents: Set<number> | null = null
  void onTorrentsChanged((torrents) => {
    queryClient.setQueryData(queryKeys.torrents, torrents)
    // A torrent that finished is in the history now: the history is read again, as for a download.
    const recorded = new Set(torrents.filter((torrent) => torrent.lastDownload !== null).map((torrent) => torrent.id))
    if (recordedTorrents && [...recorded].some((id) => !recordedTorrents?.has(id))) {
      void queryClient.invalidateQueries({ queryKey: queryKeys.history })
      void queryClient.invalidateQueries({ queryKey: queryKeys.historyFilters })
      void queryClient.invalidateQueries({ queryKey: queryKeys.videoDownloads })
      void queryClient.invalidateQueries({ queryKey: queryKeys.leftOutSharedFiles })
    }
    recordedTorrents = recorded
    // A torrent no longer downloading or seeding keeps the progress it has in the list, without speeds.
    for (const torrent of torrents) {
      if (!torrentStreams(torrent)) torrentProgress.delete(torrent.id)
    }
  })
  void onTorrentProgress((list) => {
    for (const value of list) torrentProgress.set(value.id, value)
  })
  void onPendingChanged((links) => {
    queryClient.setQueryData(queryKeys.pending, links)
    void queryClient.invalidateQueries({ queryKey: queryKeys.packages })
    void queryClient.invalidateQueries({ queryKey: queryKeys.removedLinksCount })
    // A link that left Pending takes what its picker had ticked with it.
    forgetPickersBut(links.map((link) => link.id))
  })
  void onPendingLoadMore(dispatchPendingLoadMoreEvent)
  void onPackagesChanged((overview) => {
    queryClient.setQueryData(queryKeys.packages, overview)
  })
  let lastWatchedScheduled = false
  let viewingWatchedSourcesNow = false
  trackWatchedSourcesView = (viewing: boolean) => {
    viewingWatchedSourcesNow = viewing
  }
  void onWatchedChanged((sources, scheduled) => {
    lastWatchedScheduled = scheduled
    syncCheckWave(sources)
    queryClient.setQueryData(queryKeys.watched, presentWatched(sources))
    for (const source of sources) {
      if (!source.checking) watchedProgress.delete(source.id)
    }
  })
  // Show New Items Once Checks Finish turned on or off during a check applies to that check.
  const watchedOptionsHash = hashKey(queryKeys.watchedOptions)
  queryClient.getQueryCache().subscribe((event) => {
    if (event.type !== "updated" || event.query.queryHash !== watchedOptionsHash) return
    const options = event.query.state.data as WatchedSettings | undefined
    const sources = options ? setHoldEnabled(options.showNewOnceChecked) : null
    if (sources) queryClient.setQueryData(queryKeys.watched, sources)
  })
  void onWatchedProgress(({ id, progress: value }) => {
    if (value) watchedProgress.set(id, value)
    else watchedProgress.delete(id)
  })
  showAllNewWhenFound(
    queryClient,
    () => lastWatchedScheduled,
    () => viewingWatchedSourcesNow,
  )
  void onDownloadProgress(({ id, progress: value }) => progress.set(id, value))
  void onCloseRequested(async () => {
    // Read again each time: the tray's setting may have changed since the window opened.
    const { keepInTray } = await getBackgroundOptions()
    if (keepInTray) return "hide"
    const items = queryClient.getQueryData<QueueItem[]>(queryKeys.queue) ?? []
    const torrents = queryClient.getQueryData<Torrent[]>(queryKeys.torrents) ?? []
    // A torrent downloading counts as a download running.
    const running =
      items.filter((item) => item.state === "running").length + torrents.filter((torrent) => torrentRuns(torrent)).length
    if (running === 0) return "close"
    const confirmed = await confirmWithUser({
      title: strings.queue.closeTitle,
      message: strings.queue.closeMessage(running),
      confirmLabel: strings.queue.closeConfirm,
      cancelLabel: strings.dialogs.cancel,
    })
    return confirmed ? "close" : "stay"
  })
}

let trackWatchedSourcesView: (viewing: boolean) => void = () => {}

/** Tells `showAllNewWhenFound` whether the user is actively viewing Watched → Sources so scheduled background runs don't yank the view away. */
export function setViewingWatchedSources(viewing: boolean): void {
  trackWatchedSourcesView(viewing)
}

/** Whether finding new items should auto-switch Watched to All New Items (`true` unless already there, or a scheduled run arrived while viewing Sources). */
export function shouldSwitchToAllNew(
  found: boolean,
  shown: WatchedShow | undefined,
  scheduled: boolean,
  viewingSources: boolean,
): boolean {
  return found && shown !== "allNew" && !(scheduled && viewingSources)
}

/**
 * Turns the Watched view to All New Items once a check finds something, whichever view shows (except scheduled runs
 * while actively viewing Watched → Sources), so what it found is in one list to go through.
 */
function showAllNewWhenFound(
  queryClient: QueryClient,
  wasScheduled: () => boolean,
  isViewingSources: () => boolean,
): void {
  const watchedHash = hashKey(queryKeys.watched)
  let before: WatchedSource[] | undefined
  queryClient.getQueryCache().subscribe((event) => {
    if (event.type !== "updated" || event.query.queryHash !== watchedHash) return
    const after = event.query.state.data as WatchedSource[] | undefined
    if (after === undefined || after === before) return
    const disabledSites = queryClient.getQueryData<WatchedSettings>(queryKeys.watchedOptions)?.disabledSites ?? []
    const found = before !== undefined && checkFoundItems(before, after, disabledSites)
    before = after
    const shown = queryClient.getQueryData<ListArrangements>(queryKeys.listArrangements)?.watched.show
    if (!shouldSwitchToAllNew(found, shown, wasScheduled(), isViewingSources())) return
    void changeListArrangements(queryClient, (current) => ({
      ...current,
      watched: { ...current.watched, show: "allNew" },
    })).catch(() => {
      // Saving failed and the toggle stayed on Sources, where the new items show on their cards anyway.
    })
  })
}

/** A running item's latest progress, a file the check window saves, or saved frozen progress while paused. */
export function useDownloadProgress(item: QueueItem): DownloadProgress | null {
  const live = progress.useValue(item.id)
  return resolveDownloadProgress(item, live)
}

/** A watched source's live check progress while checking, else null. */
export function useWatchedProgress(source: WatchedSource): ListingProgress | null {
  const live = watchedProgress.useValue(source.id)
  return source.checking ? (live ?? null) : null
}

/** How far these downloads have come together (`combinedFraction`), following the running ones' progress. */
export function useCombinedProgress(items: readonly QueueItem[]): number {
  return progress.useComputed((latest) =>
    combinedFraction(items, (item) => (item.state === "running" ? (latest.get(item.id) ?? item.progress) : null)),
  )
}

/** A torrent's latest progress: every second while it downloads or seeds, else what the list has kept of it. */
export function useTorrentProgress(torrent: Torrent): TorrentProgress | null {
  const live = torrentProgress.useValue(torrent.id)
  return torrentStreams(torrent) ? (live ?? torrent.progress) : torrent.progress
}

/** A value worked out from every torrent's latest progress (`useTorrentProgress`'s), re-rendering only when it changes:
 * it must compare equal for the same values, such as a string. */
export function useTorrentsComputed<Result>(
  compute: (progressOf: (torrent: Torrent) => TorrentProgress | null) => Result,
): Result {
  return torrentProgress.useComputed((latest) =>
    compute((torrent) => (torrentStreams(torrent) ? (latest.get(torrent.id) ?? torrent.progress) : torrent.progress)),
  )
}

/** Everything Tsundoku sends and receives now, while Exact Bandwidth's service says it. */
function useExactSpeeds(): ExactBandwidthSpeeds | null {
  const [speeds, setSpeeds] = useState<ExactBandwidthSpeeds | null>(null)
  useEffect(() => {
    const unlisten = onExactBandwidthSpeeds(setSpeeds)
    return () => void unlisten.then((stop) => stop())
  }, [])
  return speeds
}

/** What Tsundoku moves now (`Bandwidth`), following the downloads' and the torrents' progress: re-renders only when a
 * speed changes. */
export function useBandwidth(items: readonly QueueItem[], torrents: readonly Torrent[]): Bandwidth {
  const everything = useExactSpeeds()
  const downloads = progress.useComputed((latest) =>
    downloadsSpeed(items, (item) => latest.get(item.id) ?? item.progress),
  )
  // As text, which compares equal for the same speeds.
  const torrentSpeeds = useTorrentsComputed((progressOf) => {
    const speeds = torrentsSpeed(torrents, progressOf)
    return speeds && `${speeds.down} ${speeds.up}`
  })
  const [down = 0, up = 0] = torrentSpeeds?.split(" ").map(Number) ?? []
  return { downloads, torrents: torrentSpeeds === null ? null : { down, up }, everything }
}
