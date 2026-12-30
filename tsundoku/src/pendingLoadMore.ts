import type { PendingLoadMoreEvent } from "./bindings/PendingLoadMoreEvent"

type Handler = (event: PendingLoadMoreEvent) => void

const listeners = new Map<number, Set<Handler>>()

/** Subscribes `handler` to background Load More events for one Pending link ID. */
export function subscribePendingLoadMore(id: number, handler: Handler): () => void {
  let set = listeners.get(id)
  if (!set) {
    set = new Set()
    listeners.set(id, set)
  }
  set.add(handler)
  return () => {
    const current = listeners.get(id)
    if (!current) return
    current.delete(handler)
    if (current.size === 0) listeners.delete(id)
  }
}

/** Routes a `pending-load-more` event from Tauri to subscribers registered for `event.id`. */
export function dispatchPendingLoadMoreEvent(event: PendingLoadMoreEvent): void {
  const set = listeners.get(event.id)
  if (!set) return
  for (const handler of [...set]) {
    handler(event)
  }
}
