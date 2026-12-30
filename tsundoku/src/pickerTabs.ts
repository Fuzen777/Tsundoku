import type { NewItemsStart } from "./bindings/NewItemsStart"
import type { WatchedItem } from "./bindings/WatchedItem"
import type { WatchedSource } from "./bindings/WatchedSource"
import { cannotTick, isKnown, isSelectable, itemKey, type TickChange } from "./listingPicker"
import type { ListedItem } from "./bindings/ListedItem"

export type PickerTab = "selected" | "unreviewed" | "discarded"
export type WatchedAllTab = PickerTab | "locked"
export type ManualBucket = "selected" | "discarded"

export interface OverrideDelta {
  key: string
  previous: ManualBucket | undefined
  next: ManualBucket
}

export interface OverrideChange extends TickChange {
  deltas: readonly OverrideDelta[]
}

export interface TabOverrides {
  overrides: ReadonlyMap<string, ManualBucket>
  undo: readonly OverrideChange[]
}

export const EMPTY_OVERRIDES: TabOverrides = { overrides: new Map(), undo: [] }

/**
 * Whether a watched item starts in the Unreviewed tab: not already downloaded or queued, not locked behind a plan,
 * and its source (else Settings → Watched) starts new items unticked.
 */
export function itemStartsUnreviewed(
  item: WatchedItem,
  source: Pick<WatchedSource, "newItemsStart">,
  fallback: NewItemsStart | undefined,
): boolean {
  return !isKnown(item) && !cannotTick(item) && (source.newItemsStart ?? fallback ?? "unticked") === "unticked"
}

/** Which tab an item belongs to given manual overrides and whether it starts unreviewed. */
export function itemBucket<Item extends ListedItem>(
  item: Item,
  overrides: ReadonlyMap<string, ManualBucket>,
  startsUnreviewed: (item: Item) => boolean,
): PickerTab {
  if (cannotTick(item)) return "discarded"
  const manual = overrides.get(itemKey(item))
  if (manual !== undefined) return manual
  if (isKnown(item)) return "discarded"
  if (startsUnreviewed(item)) return "unreviewed"
  return "selected"
}

/** Splits items, keeping their order, into Selected, Unreviewed, and Discarded buckets. */
export function splitByTabs<Item extends ListedItem>(
  items: readonly Item[],
  overrides: ReadonlyMap<string, ManualBucket>,
  startsUnreviewed: (item: Item) => boolean,
): { selected: Item[]; unreviewed: Item[]; discarded: Item[] } {
  const selected: Item[] = []
  const unreviewed: Item[] = []
  const discarded: Item[] = []
  for (const item of items) {
    const bucket = itemBucket(item, overrides, startsUnreviewed)
    if (bucket === "selected") selected.push(item)
    else if (bucket === "unreviewed") unreviewed.push(item)
    else discarded.push(item)
  }
  return { selected, unreviewed, discarded }
}

/** Moves `items` into `target` ("selected" or "discarded") and records exact deltas for Undo. */
export function withTabTicks<Item extends ListedItem>(
  current: TabOverrides,
  items: readonly Item[],
  target: ManualBucket,
  startsUnreviewed: (item: Item) => boolean,
): TabOverrides {
  const seen = new Set<string>()
  const deltas: OverrideDelta[] = []
  const keys: string[] = []
  for (const item of items) {
    if (cannotTick(item)) continue
    const key = itemKey(item)
    if (seen.has(key)) continue
    seen.add(key)
    if (itemBucket(item, current.overrides, startsUnreviewed) === target) continue
    deltas.push({ key, previous: current.overrides.get(key), next: target })
    keys.push(key)
  }
  if (deltas.length === 0) return current
  const overrides = new Map(current.overrides)
  for (const delta of deltas) overrides.set(delta.key, delta.next)
  const change: OverrideChange = {
    deltas,
    ticked: target === "selected" ? keys : [],
    unticked: target === "discarded" ? keys : [],
  }
  return { overrides, undo: [...current.undo, change] }
}

/** Reverts the most recent manual bucket change, restoring each item's exact previous state (including Unreviewed). */
export function undoneTabTicks(current: TabOverrides): TabOverrides {
  const last = current.undo.at(-1)
  if (!last) return current
  const overrides = new Map(current.overrides)
  for (const delta of last.deltas) {
    if (delta.previous === undefined) overrides.delete(delta.key)
    else overrides.set(delta.key, delta.previous)
  }
  return { overrides, undo: current.undo.slice(0, -1) }
}

/** Chooses the active tab, starting on Selected when it has items or Unreviewed when Selected is empty. */
export function resolveActiveTab(
  chosen: WatchedAllTab | null,
  state: {
    selectedCount: number
    showUnreviewed: boolean
    unreviewedCount: number
    hasLocked: boolean
  },
): WatchedAllTab {
  if (chosen === "locked" && state.hasLocked) return "locked"
  if (chosen === "unreviewed" && state.showUnreviewed) return "unreviewed"
  if (chosen === "selected" || chosen === "discarded") return chosen
  if (state.selectedCount > 0) return "selected"
  if (state.showUnreviewed && state.unreviewedCount > 0) return "unreviewed"
  return "selected"
}

/** Select-all checkbox state computed over the active tab's items only. */
export function tabSelectAllState<Item extends ListedItem>(
  tabItems: readonly Item[],
  isSelected: (item: Item) => boolean,
  allowLocked = false,
  excludeFromSelectAll?: ReadonlySet<string>,
): { selectable: Item[]; pickedCount: number; allSelected: boolean; indeterminate: boolean } {
  const selectable = tabItems.filter(
    (item) => isSelectable(item, allowLocked) && !excludeFromSelectAll?.has(itemKey(item)),
  )
  const pickedCount = selectable.filter(isSelected).length
  const allSelected = selectable.length > 0 && pickedCount === selectable.length
  const indeterminate = pickedCount > 0 && !allSelected
  return { selectable, pickedCount, allSelected, indeterminate }
}

/** Unreviewed items that the user has not yet seen on the Unreviewed tab. */
export function unseenUnreviewed<Item extends ListedItem>(
  unreviewedItems: readonly Item[],
  seenKeys: ReadonlySet<string>,
  currentlyViewingUnreviewed: boolean,
): Item[] {
  if (currentlyViewingUnreviewed) return []
  return unreviewedItems.filter((item) => !seenKeys.has(itemKey(item)))
}

/** Items in the active type filter that are not being downloaded, including items hidden by Hide Downloaded. */
export function watchedSkipTargets<Item extends ListedItem>(
  itemsOfActiveType: readonly Item[],
  picked: readonly Item[],
): Item[] {
  const pickedKeys = new Set(picked.map(itemKey))
  return itemsOfActiveType.filter((item) => !pickedKeys.has(itemKey(item)))
}
