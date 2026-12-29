import { useSyncExternalStore } from "react"
import type { WatchedItem } from "./bindings/WatchedItem"
import type { WatchedSource } from "./bindings/WatchedSource"
import { itemKey } from "./listingPicker"

/*
  Show New Items Once Checks Finish (Settings → Feeds): while a check runs, what it finds is left out of the sources the
  UI reads, so the lists, the counts and the turn to All New Items all wait for the whole check. The core keeps the
  items as it finds them; everything that puts sources in the query cache goes through `presentWatched`.
*/

/** The items each source may show while the check runs: those it had when the check started. */
interface SourceItems {
  /** New or skipped then: a skipped item made new again by hand shows at once. */
  open: ReadonlySet<string>
  locked: ReadonlySet<string>
}

export interface CheckHold {
  known: ReadonlyMap<number, SourceItems>
  /** Show What's Found So Far: nothing is held back until the next check. */
  released: boolean
}

const keysOf = (items: readonly WatchedItem[]) => new Set(items.map(itemKey))

function itemsOf(source: WatchedSource): SourceItems {
  return { open: keysOf([...source.newItems, ...source.skippedItems]), locked: keysOf(source.lockedItems) }
}

/**
 * The hold after a change of the sources: none while nothing is checking, and from a check's start to its end, the items
 * the sources had `before` it. A source followed meanwhile shows what it came with.
 */
export function stepHold(
  hold: CheckHold | null,
  before: readonly WatchedSource[] | null,
  after: readonly WatchedSource[],
): CheckHold | null {
  if (!after.some((source) => source.checking)) return null
  const earlier = hold ? null : new Map(before?.map((source) => [source.id, source]))
  const unknown = after.filter((source) => !hold?.known.has(source.id))
  if (hold && unknown.length === 0) return hold
  const known = new Map(hold?.known)
  for (const source of unknown) known.set(source.id, itemsOf(earlier?.get(source.id) ?? source))
  return { known, released: hold?.released ?? false }
}

/** The sources without what the running check found, and which of them have something held back. */
export function holdBack(
  sources: readonly WatchedSource[],
  hold: CheckHold | null,
): { sources: WatchedSource[]; heldIds: ReadonlySet<number> } {
  const heldIds = new Set<number>()
  if (!hold || hold.released) return { sources: [...sources], heldIds }
  const shown = sources.map((source) => {
    const known = hold.known.get(source.id)
    if (!known) return source
    const newItems = source.newItems.filter((item) => known.open.has(itemKey(item)))
    const lockedItems = source.lockedItems.filter((item) => known.locked.has(itemKey(item)))
    if (newItems.length === source.newItems.length && lockedItems.length === source.lockedItems.length) return source
    heldIds.add(source.id)
    return { ...source, newItems, lockedItems }
  })
  return { sources: shown, heldIds }
}

export interface HeldCheck {
  /** A check runs and what it finds waits for its end. */
  holding: boolean
  /** The sources with something found and not shown yet. */
  heldIds: ReadonlySet<number>
}

const NOTHING_HELD: HeldCheck = { holding: false, heldIds: new Set() }

let latest: readonly WatchedSource[] | null = null
let hold: CheckHold | null = null
let enabled = true
let state = NOTHING_HELD
const listeners = new Set<() => void>()

function present(sources: readonly WatchedSource[]): WatchedSource[] {
  const shown = holdBack(sources, enabled ? hold : null)
  const holding = enabled && hold !== null && !hold.released
  const same =
    holding === state.holding &&
    shown.heldIds.size === state.heldIds.size &&
    [...shown.heldIds].every((id) => state.heldIds.has(id))
  if (!same) {
    state = { holding, heldIds: shown.heldIds }
    for (const listener of listeners) listener()
  }
  return shown.sources
}

/** The core's sources as the UI shows them. */
export function presentWatched(sources: readonly WatchedSource[]): WatchedSource[] {
  hold = stepHold(hold, latest, sources)
  latest = sources
  return present(sources)
}

/** Takes the setting, and returns the sources to show again when that changes them, else `null`. */
export function setHoldEnabled(next: boolean): WatchedSource[] | null {
  if (next === enabled) return null
  enabled = next
  return latest && hold ? present(latest) : null
}

/** Show What's Found So Far: the sources with everything the running check found, and what it finds from now on. */
export function releaseHold(): WatchedSource[] | null {
  if (!latest || !hold) return null
  hold = { ...hold, released: true }
  return present(latest)
}

/** Forgets everything (for tests). */
export function resetHeldChecks(): void {
  latest = null
  hold = null
  enabled = true
  state = NOTHING_HELD
}

/** Whether the running check's finds are held back, and for which sources. */
export function useHeldCheck(): HeldCheck {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => state,
  )
}
