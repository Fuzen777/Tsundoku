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

/** Smart's view: unfinished or failed downloads, then torrents not done (seeding counts as done), links waiting in
 * Pending, new items in Feeds, else Downloads. */
export function smartStartView(work: StartWork): StartView {
  if (work.queue.some((item) => item.state !== "done")) return "queue"
  if (work.torrents.some((torrent) => torrent.state !== "finished" && torrent.state !== "seeding")) return "torrents"
  if (pendingBadgeCount(work.pending) > 0) return "pending"
  if (newCount(work.watched, work.disabledSites) > 0) return "watched"
  return "queue"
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
