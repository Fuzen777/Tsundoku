import {
  columnsFor,
  sizeStep,
  SMALL_TILE,
  TILE_GAP,
  TILE_WIDTHS,
  tileWidthIn,
  TINY_TILE,
} from "./pickerLayout"

/** How corner labels fit on a tile at its current width. */
export type TileLabels = "full" | "small" | "hidden"

/** Module-level cache of loaded picture aspect ratios (width / height), keyed by thumbnail URL. */
export const knownTileShapes = new Map<string, number>()

export interface MasonryPlacement<Key = string | number> {
  key: Key
  index: number
  column: number
  left: number
  top: number
  width: number
  height: number
  bottom: number
}

export interface MasonryLayout<Key = string | number> {
  placements: MasonryPlacement<Key>[]
  byKey: Map<string, MasonryPlacement<Key>>
  totalHeight: number
  columns: number
  tileWidth: number
}

export interface LayoutMasonryOptions<Item, Key = string | number> {
  items: readonly Item[]
  width: number
  size: number
  gap?: number
  keyOf: (item: Item) => Key
  measuredHeights: ReadonlyMap<string, number>
  estimateHeight: (item: Item, tileWidth: number) => number
}

export function tileLabelsFor(tileWidth: number): TileLabels {
  return tileWidth < TINY_TILE ? "hidden" : tileWidth < SMALL_TILE ? "small" : "full"
}

/** Places items continuously into the shortest column from top to bottom with zero horizontal block seams. */
export function layoutMasonry<Item, Key = string | number>({
  items,
  width,
  size,
  gap = TILE_GAP,
  keyOf,
  measuredHeights,
  estimateHeight,
}: LayoutMasonryOptions<Item, Key>): MasonryLayout<Key> {
  const columns = columnsFor(Math.max(0, width), size)
  const tileWidth = width > 0 ? tileWidthIn(width, columns) : TILE_WIDTHS[sizeStep(size)]
  const columnBottoms = new Array<number>(columns).fill(0)
  const placements: MasonryPlacement<Key>[] = []
  const byKey = new Map<string, MasonryPlacement<Key>>()

  for (let index = 0; index < items.length; index += 1) {
    const item = items[index]
    const key = keyOf(item)
    const keyString = String(key)
    let shortestColumn = 0
    for (let col = 1; col < columns; col += 1) {
      if (columnBottoms[col] < columnBottoms[shortestColumn]) {
        shortestColumn = col
      }
    }
    const priorBottom = columnBottoms[shortestColumn]
    const top = priorBottom === 0 ? 0 : priorBottom + gap
    const rawHeight = measuredHeights.get(keyString) ?? estimateHeight(item, tileWidth)
    const height = Math.max(1, Math.round(rawHeight))
    const left = shortestColumn * (tileWidth + gap)
    const bottom = top + height
    const placement: MasonryPlacement<Key> = {
      key,
      index,
      column: shortestColumn,
      left,
      top,
      width: tileWidth,
      height,
      bottom,
    }
    columnBottoms[shortestColumn] = bottom
    placements.push(placement)
    byKey.set(keyString, placement)
  }

  let totalHeight = 0
  for (const bottom of columnBottoms) {
    if (bottom > totalHeight) totalHeight = bottom
  }

  return { placements, byKey, totalHeight, columns, tileWidth }
}

/** Returns placements intersecting `[from, to]` in item index order so Tab navigation follows item order. */
export function visibleMasonryPlacements<Key>(
  placements: readonly MasonryPlacement<Key>[],
  from: number,
  to: number,
): MasonryPlacement<Key>[] {
  if (to < from || placements.length === 0) return []
  return placements.filter((placement) => placement.bottom >= from && placement.top <= to)
}

/** Evicts stale tile keys from `heights` while preserving the Map reference when every entry is still active. */
export function pruneMasonryHeights<Key>(
  heights: ReadonlyMap<string, number>,
  keys: readonly Key[],
): ReadonlyMap<string, number> {
  if (heights.size === 0) return heights
  const active = new Set(keys.map(String))
  for (const key of heights.keys()) {
    if (!active.has(key)) {
      const kept = new Map<string, number>()
      for (const [entryKey, height] of heights) {
        if (active.has(entryKey)) kept.set(entryKey, height)
      }
      return kept
    }
  }
  return heights
}
