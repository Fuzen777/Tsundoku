import { useCallback, useSyncExternalStore } from "react"
import { saveFoldedHeaders } from "./api"
import type { FoldedHeaders } from "./bindings/FoldedHeaders"

/** The views with a grouped list (`components/ArrangedList.tsx`): each remembers the groups folded away in it. */
export type GroupedView = keyof FoldedHeaders

const GROUPED_VIEWS: readonly GroupedView[] = ["pending", "queue", "watched", "history", "torrents"]

export const EMPTY_FOLDED_HEADERS: FoldedHeaders = {
  pending: [],
  queue: [],
  watched: [],
  history: [],
  torrents: [],
}

/** The groups folded away in each view, by heading key, kept across launches in settings.json. */
const collapsedByView: Record<GroupedView, ReadonlySet<string>> = {
  pending: new Set(),
  queue: new Set(),
  watched: new Set(),
  history: new Set(),
  torrents: new Set(),
}

/** Views toggled locally in this session before startup hydration finished, so hydration won't overwrite them. */
const dirtyViews = new Set<GroupedView>()
const listeners = new Set<() => void>()
let persist: (headers: FoldedHeaders) => Promise<unknown> = saveFoldedHeaders
let pendingSave: Promise<unknown> = Promise.resolve()

function emitChange() {
  for (const listener of listeners) listener()
}

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

function cleanKeys(keys: Iterable<string>): string[] {
  return [...new Set([...keys].filter((key) => key.trim() !== ""))].sort()
}

/** Snapshot of all views' folded heading keys, sorted and deduplicated for persistence. */
export function snapshotFoldedHeaders(): FoldedHeaders {
  return {
    pending: cleanKeys(collapsedByView.pending),
    queue: cleanKeys(collapsedByView.queue),
    watched: cleanKeys(collapsedByView.watched),
    history: cleanKeys(collapsedByView.history),
    torrents: cleanKeys(collapsedByView.torrents),
  }
}

/**
 * Hydrates in-memory folded header state from persisted settings without overwriting any view the user has already
 * toggled in this session (unless `force` is true, e.g. in tests).
 */
export function hydrateFoldedGroups(headers: FoldedHeaders, options?: { force?: boolean }): void {
  const force = options?.force ?? false
  if (force) dirtyViews.clear()
  let changed = false
  for (const view of GROUPED_VIEWS) {
    if (!force && dirtyViews.has(view)) continue
    const next = new Set(cleanKeys(headers[view] ?? []))
    const prev = collapsedByView[view]
    if (next.size !== prev.size || [...next].some((key) => !prev.has(key))) {
      collapsedByView[view] = next
      changed = true
    }
  }
  if (changed) emitChange()
}

/** Overrides persistence sink and/or drains pending save promises (used by unit tests). */
export function configureFoldedGroupsPersistence(saver?: (headers: FoldedHeaders) => Promise<unknown>): Promise<unknown> {
  persist = saver ?? saveFoldedHeaders
  return pendingSave
}

function applyViewChange(view: GroupedView, change: (current: ReadonlySet<string>) => ReadonlySet<string>) {
  const current = collapsedByView[view]
  const next = change(current)
  if (next === current) return
  dirtyViews.add(view)
  collapsedByView[view] = next
  emitChange()
  const payload = snapshotFoldedHeaders()
  pendingSave = pendingSave.then(() => persist(payload)).catch(() => undefined)
}

/** Folds or unfolds a heading key in `view`, notifying subscribers and persisting to `settings.json`. */
export function toggleFoldedHeader(view: GroupedView, key: string): void {
  applyViewChange(view, (current) => {
    const next = new Set(current)
    if (!next.delete(key)) next.add(key)
    return next
  })
}

/** Explicitly folds or unfolds a top-level `ItemGroup.key` in `view`, persisting to `settings.json`. */
export function setGroupFolded(view: GroupedView, groupKey: string, folded: boolean): void {
  applyViewChange(view, (current) => {
    const key = `/${groupKey}`
    if (current.has(key) === folded) return current
    const next = new Set(current)
    if (folded) next.add(key)
    else next.delete(key)
    return next
  })
}

/** Unfolds every group/subgroup/bundle heading in `view`, persisting to `settings.json`. */
export function unfoldViewGroups(view: GroupedView): void {
  applyViewChange(view, (current) => (current.size === 0 ? current : new Set()))
}

/** A view's folded groups: the headings' keys (`/<group key>`, a subgroup's or bundle's after its group's). */
export interface FoldedGroups {
  collapsed: ReadonlySet<string>
  /** Folds or unfolds a heading, by its key. */
  toggle: (key: string) => void
  /** Explicitly folds or unfolds a top-level group, by its `ItemGroup.key`. */
  setFolded: (groupKey: string, folded: boolean) => void
  /** Whether a top-level group is folded, by its `ItemGroup.key`. */
  isFolded: (groupKey: string) => boolean
  /** Unfolds every group. */
  unfoldAll: () => void
}

/** The groups folded away in a view, synced across mounts and persisted across app launches. */
export function useFoldedGroups(view: GroupedView): FoldedGroups {
  const collapsed = useSyncExternalStore(subscribe, () => collapsedByView[view])
  const toggle = useCallback((key: string) => toggleFoldedHeader(view, key), [view])
  const setFolded = useCallback((groupKey: string, folded: boolean) => setGroupFolded(view, groupKey, folded), [view])
  const isFolded = useCallback((groupKey: string) => collapsed.has(`/${groupKey}`), [collapsed])
  const unfoldAll = useCallback(() => unfoldViewGroups(view), [view])
  return {
    collapsed,
    toggle,
    setFolded,
    isFolded,
    unfoldAll,
  }
}
