import { useCallback, useEffect, useRef } from "react"
import { onWindowFocusChanged } from "./api"
import type { NavigationSettings } from "./bindings/NavigationSettings"
import type { WatchedSource } from "./bindings/WatchedSource"
import type { ViewId } from "./navigation"
import { useNavigationOptions, usePendingLinks, useQueue, useTorrents, useWatchedOptions, useWatchedSources } from "./queries"
import { checkFoundItems } from "./watchedSources"

/*
  Turning to the view where something new arrived while the window isn't focused (Settings → Interface & Behavior):
  a download added turns to Downloads, a link to Pending, a torrent to Torrents, and a Feeds check that ends having
  found new items to Feeds. Never while the window is focused, so nothing is pulled away from under the pointer, and
  never for what the lists held when they were first read, so the Start Page stays where it opened.
*/

/** What arrived in one change of the lists. */
export interface Arrivals {
  queue?: boolean
  pending?: boolean
  torrents?: boolean
  /** A Feeds check ended, having found new items. */
  feedsFound?: boolean
}

/** Whether `after` holds an item `before` didn't; never on the first look (`before` is `null`), which is a baseline. */
export function hasNewIds(before: ReadonlySet<number> | null, after: readonly { id: number }[]): boolean {
  return before !== null && after.some((item) => !before.has(item.id))
}

/** The view to turn to for what arrived, or `null` to stay: Downloads first, since a link started at once goes there. */
export function arrivalView(
  arrivals: Arrivals,
  options: Pick<NavigationSettings, "switchWhenItemsArrive" | "switchToFeedsWhenFound">,
  focused: boolean,
): ViewId | null {
  if (focused || !options.switchWhenItemsArrive) return null
  if (arrivals.queue) return "queue"
  if (arrivals.torrents) return "torrents"
  if (arrivals.pending) return "pending"
  if (arrivals.feedsFound && options.switchToFeedsWhenFound) return "watched"
  return null
}

/** A Feeds check as the sources' changes show it: whether one runs, and whether it found something so far. */
export interface FeedsWave {
  checking: boolean
  found: boolean
}

export const NO_FEEDS_WAVE: FeedsWave = { checking: false, found: false }

/** The next state of a Feeds check from a change of the sources, and whether it just ended having found new items.
 * A check of several sources ends once none checks anymore, not after its first. */
export function stepFeedsWave(
  wave: FeedsWave,
  before: readonly WatchedSource[] | null,
  after: readonly WatchedSource[],
  disabledSites: readonly string[],
): { wave: FeedsWave; endedWithItems: boolean } {
  const checking = after.some((source) => source.checking)
  const found = wave.found || (before !== null && checkFoundItems(before, after, disabledSites))
  if (checking) return { wave: { checking, found }, endedWithItems: false }
  return { wave: NO_FEEDS_WAVE, endedWithItems: found }
}

const idsOf = (items: readonly { id: number }[]) => new Set(items.map((item) => item.id))

/** Turns to the view where something new arrives while the window isn't focused (`arrivalView`), through `setView`. */
export function useArrivalSwitch(setView: (view: ViewId) => void): void {
  const { data: options } = useNavigationOptions()
  const { data: queue } = useQueue()
  const { data: pending } = usePendingLinks()
  const { data: torrents } = useTorrents()
  const { data: watched } = useWatchedSources()
  const { data: watchedOptions } = useWatchedOptions()
  // Until Windows says otherwise, as if focused: nothing turns by itself.
  const focused = useRef(true)
  const seenQueue = useRef<Set<number> | null>(null)
  const seenPending = useRef<Set<number> | null>(null)
  const seenTorrents = useRef<Set<number> | null>(null)
  const seenWatched = useRef<readonly WatchedSource[] | null>(null)
  const feedsWave = useRef(NO_FEEDS_WAVE)
  const latest = useRef({ options, setView })
  useEffect(() => {
    latest.current = { options, setView }
  })

  useEffect(() => {
    const unlisten = onWindowFocusChanged((now) => {
      focused.current = now
    })
    return () => void unlisten.then((stop) => stop())
  }, [])

  // Stable, so the lists' effects below run only when their list changes.
  const turnFor = useCallback((arrivals: Arrivals) => {
    const { options: current, setView: turn } = latest.current
    const view = current ? arrivalView(arrivals, current, focused.current) : null
    if (view) turn(view)
  }, [])

  useEffect(() => {
    if (!queue) return
    const isNew = hasNewIds(seenQueue.current, queue)
    seenQueue.current = idsOf(queue)
    if (isNew) turnFor({ queue: true })
  }, [queue, turnFor])

  useEffect(() => {
    if (!pending) return
    const isNew = hasNewIds(seenPending.current, pending)
    seenPending.current = idsOf(pending)
    if (isNew) turnFor({ pending: true })
  }, [pending, turnFor])

  useEffect(() => {
    if (!torrents) return
    const isNew = hasNewIds(seenTorrents.current, torrents)
    seenTorrents.current = idsOf(torrents)
    if (isNew) turnFor({ torrents: true })
  }, [torrents, turnFor])

  useEffect(() => {
    if (!watched) return
    const step = stepFeedsWave(feedsWave.current, seenWatched.current, watched, watchedOptions?.disabledSites ?? [])
    feedsWave.current = step.wave
    seenWatched.current = watched
    if (step.endedWithItems) turnFor({ feedsFound: true })
  }, [watched, watchedOptions, turnFor])
}
