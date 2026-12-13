import { useRef, useState } from "react"
import { saveWatchedTicks } from "./api"
import type { ItemKey } from "./bindings/ItemKey"
import type { WatchedItem } from "./bindings/WatchedItem"
import type { WatchedTickChange } from "./bindings/WatchedTickChange"
import { itemKey, type TypeFilter } from "./listingPicker"
import {
  undoneTabTicks,
  withTabTicks,
  type ManualBucket,
  type OverrideChange,
  type OverrideDelta,
  type WatchedAllTab,
} from "./pickerTabs"

/** Session-scoped UI memory that preserves non-DB picker state across tab switches while the app runs. */
export const watchedMemory = {
  expansion: new Map<number, boolean>() as ReadonlyMap<number, boolean>,
  tabs: new Map<string, WatchedAllTab>(),
  types: new Map<string, TypeFilter>(),
  unfoldedSections: new Map<string, boolean>(),
  seenUnreviewed: new Map<string, Set<string>>(),
  undo: new Map<string, readonly OverrideChange[]>(),
}

/** Converts SQLite `WatchedItem.picked` (`true` -> `"selected"`, `false` -> `"discarded"`) into tab overrides. */
export function overridesFromWatchedItems(items: readonly WatchedItem[]): Map<string, ManualBucket> {
  const overrides = new Map<string, ManualBucket>()
  for (const item of items) {
    if (item.picked === true) overrides.set(itemKey(item), "selected")
    else if (item.picked === false) overrides.set(itemKey(item), "discarded")
  }
  return overrides
}

/** Converts a tab override bucket (or `null` for default) into the core `picked` tri-state value. */
export function bucketToPicked(bucket: ManualBucket | null | undefined): boolean | null {
  if (bucket === "selected") return true
  if (bucket === "discarded") return false
  return null
}

/** Overlays optimistic in-flight edits on top of the saved SQLite `picked` overrides. */
export function mergeWatchedOverrides(
  saved: ReadonlyMap<string, ManualBucket>,
  pending: ReadonlyMap<string, ManualBucket | null>,
): Map<string, ManualBucket> {
  const merged = new Map(saved)
  for (const [key, value] of pending) {
    if (value === null) merged.delete(key)
    else merged.set(key, value)
  }
  return merged
}

/**
 * Drops optimistic keys once `saved` matches them so rapid multi-clicks don't lose uncommitted edits when earlier saves
 * echo back. Returns `pending` unchanged by reference when nothing settled.
 */
export function pruneSettledOverrides(
  saved: ReadonlyMap<string, ManualBucket>,
  pending: ReadonlyMap<string, ManualBucket | null>,
): ReadonlyMap<string, ManualBucket | null> {
  if (pending.size === 0) return pending
  let changed = false
  for (const [key, value] of pending) {
    if ((saved.get(key) ?? null) === value) {
      changed = true
      break
    }
  }
  if (!changed) return pending
  const next = new Map<string, ManualBucket | null>()
  for (const [key, value] of pending) {
    if ((saved.get(key) ?? null) !== value) next.set(key, value)
  }
  return next
}

/** Maps picker `OverrideDelta` entries into backend `WatchedTickChange` mutations for apply or undo. */
export function tickChangesFromDeltas(
  deltas: readonly OverrideDelta[],
  keyByString: ReadonlyMap<string, ItemKey>,
  direction: "apply" | "undo",
): WatchedTickChange[] {
  const changes: WatchedTickChange[] = []
  for (const delta of deltas) {
    const key = keyByString.get(delta.key)
    if (!key) continue
    const target = direction === "apply" ? delta.next : (delta.previous ?? null)
    changes.push({ key, picked: bucketToPicked(target) })
  }
  return changes
}

/** Extracts explicitly picked item keys (`picked === true`) for Locked / Skipped opt-in pickers. */
export function pickedKeysFromWatchedItems(items: readonly WatchedItem[]): Set<string> {
  const picked = new Set<string>()
  for (const item of items) {
    if (item.picked === true) picked.add(itemKey(item))
  }
  return picked
}

/** Overlays optimistic in-flight Locked / Skipped ticks on top of persisted `picked` state. */
export function mergeWatchedPicked(saved: ReadonlySet<string>, pending: ReadonlyMap<string, boolean>): Set<string> {
  const merged = new Set(saved)
  for (const [key, on] of pending) {
    if (on) merged.add(key)
    else merged.delete(key)
  }
  return merged
}

/**
 * Drops optimistic Locked / Skipped keys once `saved` reflects them; returns the same map reference when unchanged.
 */
export function pruneSettledPicked(
  saved: ReadonlySet<string>,
  pending: ReadonlyMap<string, boolean>,
): ReadonlyMap<string, boolean> {
  if (pending.size === 0) return pending
  let changed = false
  for (const [key, on] of pending) {
    if (saved.has(key) === on) {
      changed = true
      break
    }
  }
  if (!changed) return pending
  const next = new Map<string, boolean>()
  for (const [key, on] of pending) {
    if (saved.has(key) !== on) next.set(key, on)
  }
  return next
}

/**
 * Optimistic + SQLite-persisted manual tab overrides (`Selected` / `Discarded` / `Unreviewed`) for Watched new items,
 * keeping `Undo` in session memory per picker scope and syncing matching `(site, videoId)` rows via `saveWatchedTicks`.
 */
export function useWatchedTabTicks<Item extends WatchedItem>(
  scopeKey: string,
  items: readonly Item[],
  startsUnreviewed: (item: Item) => boolean,
  onError: (error: unknown) => void,
) {
  const [pending, setPending] = useState<ReadonlyMap<string, ManualBucket | null>>(new Map())
  const [undo, setUndo] = useState<readonly OverrideChange[]>(() => watchedMemory.undo.get(scopeKey) ?? [])
  const seqRef = useRef({ next: 0, byKey: new Map<string, number>() })

  const saved = overridesFromWatchedItems(items)
  const settled = pruneSettledOverrides(saved, pending)
  if (settled !== pending) setPending(settled)
  const overrides = mergeWatchedOverrides(saved, settled)

  const keyByString = new Map<string, ItemKey>(
    items.map((item) => [itemKey(item), { site: item.video.site, videoId: item.video.videoId }]),
  )

  const persistDeltas = (deltas: readonly OverrideDelta[], direction: "apply" | "undo") => {
    const opSeq = ++seqRef.current.next
    setPending((current) => {
      const next = new Map(current)
      for (const delta of deltas) {
        seqRef.current.byKey.set(delta.key, opSeq)
        next.set(delta.key, direction === "apply" ? delta.next : (delta.previous ?? null))
      }
      return next
    })
    const changes = tickChangesFromDeltas(deltas, keyByString, direction)
    saveWatchedTicks("new", changes).catch((caught: unknown) => {
      setPending((current) => {
        const rolledBack = new Map(current)
        for (const delta of deltas) {
          if (seqRef.current.byKey.get(delta.key) === opSeq) rolledBack.delete(delta.key)
        }
        return rolledBack
      })
      onError(caught)
    })
  }

  const updateUndo = (nextUndo: readonly OverrideChange[]) => {
    setUndo(nextUndo)
    watchedMemory.undo.set(scopeKey, nextUndo)
  }

  const apply = (targets: readonly Item[], bucket: ManualBucket) => {
    const next = withTabTicks({ overrides, undo }, targets, bucket, startsUnreviewed)
    if (next.undo === undo) return
    const last = next.undo.at(-1)
    updateUndo(next.undo)
    if (last) persistDeltas(last.deltas, "apply")
  }

  const undoLast = () => {
    const last = undo.at(-1)
    if (!last) return
    const next = undoneTabTicks({ overrides, undo })
    updateUndo(next.undo)
    persistDeltas(last.deltas, "undo")
  }

  const clearActed = (actedItems: readonly Item[]) => {
    const acted = new Set(actedItems.map(itemKey))
    setPending((current) => {
      let changed = false
      const next = new Map<string, ManualBucket | null>()
      for (const [key, value] of current) {
        if (acted.has(key)) changed = true
        else next.set(key, value)
      }
      return changed ? next : current
    })
    updateUndo([])
  }

  return { overrides, undo, apply, undoLast, clearActed }
}

/**
 * Optimistic + SQLite-persisted opt-in tick set for Watched `locked` (`Requires Subscription`) and `skipped`
 * (`Skipped Before`) pickers, syncing across sources in the same state bucket.
 */
export function useWatchedPickedSet<Item extends WatchedItem>(
  bucket: "locked" | "skipped",
  items: readonly Item[],
  onError: (error: unknown) => void,
) {
  const [pending, setPending] = useState<ReadonlyMap<string, boolean>>(new Map())
  const seqRef = useRef({ next: 0, byKey: new Map<string, number>() })

  const saved = pickedKeysFromWatchedItems(items)
  const settled = pruneSettledPicked(saved, pending)
  if (settled !== pending) setPending(settled)
  const pickedSet = mergeWatchedPicked(saved, settled)

  const keyByString = new Map<string, ItemKey>(
    items.map((item) => [itemKey(item), { site: item.video.site, videoId: item.video.videoId }]),
  )

  const setPicked = (targets: readonly Item[], on: boolean) => {
    const changedKeys: string[] = []
    const changes: WatchedTickChange[] = []
    const seen = new Set<string>()
    for (const item of targets) {
      const key = itemKey(item)
      if (seen.has(key)) continue
      seen.add(key)
      if (pickedSet.has(key) === on) continue
      const itemKeyObj = keyByString.get(key)
      if (!itemKeyObj) continue
      changedKeys.push(key)
      changes.push({ key: itemKeyObj, picked: on ? true : null })
    }
    if (changes.length === 0) return

    const opSeq = ++seqRef.current.next
    setPending((current) => {
      const next = new Map(current)
      for (const key of changedKeys) {
        seqRef.current.byKey.set(key, opSeq)
        next.set(key, on)
      }
      return next
    })

    saveWatchedTicks(bucket, changes).catch((caught: unknown) => {
      setPending((current) => {
        const rolledBack = new Map(current)
        for (const key of changedKeys) {
          if (seqRef.current.byKey.get(key) === opSeq) rolledBack.delete(key)
        }
        return rolledBack
      })
      onError(caught)
    })
  }

  const clearActed = (actedItems: readonly Item[]) => {
    const acted = new Set(actedItems.map(itemKey))
    setPending((current) => {
      let changed = false
      const next = new Map<string, boolean>()
      for (const [key, value] of current) {
        if (acted.has(key)) changed = true
        else next.set(key, value)
      }
      return changed ? next : current
    })
  }

  return { pickedSet, setPicked, clearActed }
}
