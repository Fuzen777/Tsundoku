import type { NavigationSettings } from "./bindings/NavigationSettings"
import type { PendingLink } from "./bindings/PendingLink"
import type { QueueItem } from "./bindings/QueueItem"
import type { StartView } from "./bindings/StartView"
import type { Torrent } from "./bindings/Torrent"
import type { WatchedSource } from "./bindings/WatchedSource"
import type { ViewId } from "./navigation"
import { pendingBadgeCount } from "./pendingLinks"
import { newCount } from "./watchedSources"

/** The views the window can open on (Settings → Interface & Behavior → Start Page), in the tabs' order. */
export const START_VIEWS: readonly StartView[] = ["queue", "pending", "torrents", "watched", "history", "presets", "rules"]

/** A view as Start Page names it: any but Settings. */
export function asStartView(view: ViewId): StartView | null {
  return view === "settings" ? null : view
}

/** The work waiting in each view, which Smart opens on the first of. */
export interface StartWork {
  queue: readonly Pick<QueueItem, "state">[]
  torrents: readonly Pick<Torrent, "state">[]
  pending: readonly PendingLink[]
  watched: readonly WatchedSource[]
  disabledSites: readonly string[]
}

/** Work checked when leaving Feeds → All New Items after draining it. */
export type ActionableWork = Pick<StartWork, "pending" | "queue" | "torrents">

/** Whether Pending has actionable links (matching its tab badge). */
export function hasActionablePending(pending: readonly PendingLink[]): boolean {
  return pendingBadgeCount(pending) > 0
}

/** Whether Downloads has actionable items (paused or failed; ignores running, waiting, and done). */
export function hasActionableDownloads(queue: readonly Pick<QueueItem, "state">[]): boolean {
  return queue.some((item) => item.state === "stopped" || item.state === "failed")
}

/** Whether Torrents has actionable items (ready, paused, or needing attention; ignores active transfers and seeding). */
export function hasActionableTorrents(torrents: readonly Pick<Torrent, "state">[]): boolean {
  return torrents.some(
    (torrent) =>
      torrent.state === "ready" ||
      torrent.state === "stopped" ||
      torrent.state === "needsAttention" ||
      torrent.state === "filesMissing",
  )
}

/** Smart's view: actionable downloads, then actionable torrents, actionable links in Pending, new items in Feeds,
 * else Downloads. */
export function smartStartView(work: StartWork): StartView {
  if (hasActionableDownloads(work.queue)) return "queue"
  if (hasActionableTorrents(work.torrents)) return "torrents"
  if (hasActionablePending(work.pending)) return "pending"
  if (newCount(work.watched, work.disabledSites) > 0) return "watched"
  return "queue"
}

/** Where to navigate after clicking Follow in the Pending Picker: stay on Pending while it still has actionable
 * links (excluding `followedPendingId`, which is leaving Pending), else jump to the next actionable tab in
 * Downloads → Torrents → Feeds order, else stay on Pending. */
export function followSmartTarget(
  work: StartWork,
  followedPendingId: number | null,
): "pending" | "queue" | "torrents" | "watched" {
  const remainingPending =
    followedPendingId === null
      ? work.pending
      : work.pending.filter((link) => link.id !== followedPendingId)
  if (hasActionablePending(remainingPending)) return "pending"
  if (hasActionableDownloads(work.queue)) return "queue"
  if (hasActionableTorrents(work.torrents)) return "torrents"
  if (newCount(work.watched, work.disabledSites) > 0) return "watched"
  return "pending"
}

/** Records `view` as the most recently visited tab in the current session, deduplicated most-recent-first. */
export function recordVisitedView(recent: readonly ViewId[], view: ViewId): ViewId[] {
  return [view, ...recent.filter((seen) => seen !== view)]
}

const UNVISITED_RETURN_ORDER: readonly ("queue" | "torrents")[] = ["queue", "torrents"]

/** Where to navigate when Feeds → All New Items drains from `> 0` to `0`: Pending if it has actionable links, else
 * the most recently visited tab among Downloads and Torrents with actionable items, else the first unvisited one in
 * Downloads → Torrents order, else Pending. */
export function allNewClearedTarget(
  recentViews: readonly ViewId[],
  work: ActionableWork,
): "pending" | "queue" | "torrents" {
  if (hasActionablePending(work.pending)) return "pending"
  const actionable: Record<"queue" | "torrents", boolean> = {
    queue: hasActionableDownloads(work.queue),
    torrents: hasActionableTorrents(work.torrents),
  }
  for (const view of recentViews) {
    if ((view === "queue" || view === "torrents") && actionable[view]) return view
  }
  for (const view of UNVISITED_RETURN_ORDER) {
    if (actionable[view]) return view
  }
  return "pending"
}

/** The view the window opens on, as Start Page says; `work` is read only for Smart. */
export function startView(options: NavigationSettings, work: () => StartWork): StartView {
  switch (options.startPage) {
    case "fixed":
      return options.fixedView
    case "smart":
      return smartStartView(work())
    case "lastVisited":
      return options.lastVisited ?? "queue"
  }
}
