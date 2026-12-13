import { useCallback, useMemo, type RefObject } from "react"
import { bundled, groupPath, sharedBundles, type ItemGroup, type ListEntry } from "./arrange"
import { columnsFor, sizeStep, TILE_GAP, TILE_WIDTHS, tileWidthIn } from "./pickerLayout"
import { useListBox, useVirtualRows, type RowKey } from "./virtualRows"

/*
  Flat-entry virtualization over ArrangedList's 2-level nested groups, QueueSource bundles, and HistoryView-style
  tile blocks (`LINES_PER_BLOCK`). Views under the configured threshold render the animated `GroupedList`; above it they
  flatten their groups into virtualized entries here while keeping headings, chapters, bundles and tile blocks aligned.
*/

export const DEFAULT_VIRTUALIZE_ABOVE = 300
export const LINES_PER_BLOCK = 4
export const TILES_PADDING = 8
export const DEFAULT_OVERSCAN = 600

export interface VirtualGroupSection<Item> {
  groups: readonly ItemGroup<Item>[]
  grouped: boolean
}

export type VirtualGroupEntry<Item> =
  | {
      kind: "heading"
      key: string
      group: ItemGroup<Item>
      path: string
      nested: boolean
      sectionIndex: number
    }
  | {
      kind: "bundleHeader"
      key: string
      bundleKey: string
      foldKey: string
      items: readonly Item[]
      folded: boolean
    }
  | {
      kind: "row"
      key: string
      item: Item
      inBundle: boolean
      bundleLast: boolean
    }
  | {
      kind: "tiles"
      key: string
      items: readonly Item[]
      inBundle: boolean
      bundleLast: boolean
    }

interface FlattenGroupedSectionsOptions<Item> {
  sections: readonly VirtualGroupSection<Item>[]
  collapsed: ReadonlySet<string>
  keyOf: (item: Item) => RowKey
  bundleKeyOf?: (item: Item) => string | null
  perBlock: number | null
}

/** Flattens one or more grouped sections into virtualized heading, bundle-header, row, and tile-block entries. */
export function flattenGroupedSections<Item>({
  sections,
  collapsed,
  keyOf,
  bundleKeyOf,
  perBlock,
}: FlattenGroupedSectionsOptions<Item>): VirtualGroupEntry<Item>[] {
  const entries: VirtualGroupEntry<Item>[] = []
  const allItems = bundleKeyOf
    ? sections.flatMap((section) => section.groups.flatMap((group) => group.items))
    : []
  const shared = bundleKeyOf ? sharedBundles(allItems, bundleKeyOf) : null

  const pushSlice = (
    items: readonly Item[],
    scopeKey: string,
    inBundle: boolean,
    finalBundle: boolean,
  ) => {
    if (perBlock === null) {
      items.forEach((item, index) => {
        entries.push({
          kind: "row",
          key: `row:${keyOf(item)}`,
          item,
          inBundle,
          bundleLast: finalBundle && index === items.length - 1,
        })
      })
      return
    }
    for (let at = 0; at < items.length; at += perBlock) {
      entries.push({
        kind: "tiles",
        key: `tiles:${scopeKey}:${at}:${perBlock}`,
        items: items.slice(at, at + perBlock),
        inBundle,
        bundleLast: finalBundle && at + perBlock >= items.length,
      })
    }
  }

  const appendItems = (items: readonly Item[], scopeKey: string) => {
    const sharedKeyOf = (item: Item) => {
      const key = bundleKeyOf?.(item) ?? null
      return key !== null && shared?.has(key) ? key : null
    }
    const listEntries: ListEntry<Item>[] =
      bundleKeyOf && shared ? bundled(items, sharedKeyOf) : items.map((item) => ({ item }))

    let run: Item[] = []
    let runIndex = 0
    const flushRun = () => {
      if (run.length === 0) return
      pushSlice(run, `${scopeKey}:r${runIndex}`, false, false)
      run = []
      runIndex += 1
    }

    for (const entry of listEntries) {
      if (!entry.bundle) {
        run.push(entry.item)
        continue
      }
      flushRun()
      const foldKey = `${scopeKey}/bundle:${entry.bundle.key}`
      const folded = collapsed.has(foldKey)
      entries.push({
        kind: "bundleHeader",
        key: `bundle:${foldKey}`,
        bundleKey: entry.bundle.key,
        foldKey,
        items: entry.bundle.items,
        folded,
      })
      if (!folded) {
        pushSlice(entry.bundle.items, foldKey, true, true)
      }
    }
    flushRun()
  }

  const appendGroup = (group: ItemGroup<Item>, prefix: string, nested: boolean, sectionIndex: number) => {
    const path = groupPath(prefix, group.key)
    if (nested && group.key === "") {
      appendItems(group.items, path)
      return
    }
    entries.push({
      kind: "heading",
      key: `heading:${sectionIndex}:${path}`,
      group,
      path,
      nested,
      sectionIndex,
    })
    if (collapsed.has(path)) return
    if (group.subgroups) {
      for (const subgroup of group.subgroups) {
        appendGroup(subgroup, path, true, sectionIndex)
      }
    } else {
      appendItems(group.items, path)
    }
  }

  sections.forEach((section, sectionIndex) => {
    if (!section.grouped) {
      appendItems(
        section.groups.flatMap((group) => group.items),
        `s${sectionIndex}`,
      )
      return
    }
    for (const group of section.groups) {
      appendGroup(group, "", false, sectionIndex)
    }
  })

  return entries
}

/** Returns the pixel y-position of a heading chapter inside `scroller` (or null when absent). */
export function chapterPlaceOf<Item>(
  entries: readonly VirtualGroupEntry<Item>[],
  starts: readonly number[],
  listTop: number,
  id: string,
): number | null {
  const index = entries.findIndex((entry) => entry.kind === "heading" && entry.path === id)
  const start = index === -1 ? undefined : starts[index]
  return start === undefined ? null : start + listTop
}

/** Outer padding class for a virtualized entry, matching GroupedList's section/group spacing. */
export function virtualEntrySpacing<Item>(entry: VirtualGroupEntry<Item>, index: number): string | undefined {
  if (entry.kind === "heading") {
    if (entry.nested) return index > 0 ? "pt-1 pb-2" : "pb-2"
    return index > 0 ? "pt-2 pb-3" : "pb-3"
  }
  if (entry.kind === "bundleHeader") return "pb-2"
  if (entry.inBundle) return entry.bundleLast ? "pb-2" : undefined
  return "pb-2"
}

interface UseVirtualGroupedListOptions<Item> {
  enabled: boolean
  scroller: RefObject<HTMLElement | null>
  sections: readonly VirtualGroupSection<Item>[]
  collapsed: ReadonlySet<string>
  keyOf: (item: Item) => RowKey
  bundleKeyOf?: (item: Item) => string | null
  tiles: boolean
  tileSize: number
  galleryRatio: number
  rowEstimate: number
  headingEstimate?: number
  bundleHeaderEstimate?: number
  overscan?: number
}

/** Manages measurement, flattening, virtual windowing, and chapter placement for grouped lists above threshold. */
export function useVirtualGroupedList<Item>({
  enabled,
  scroller,
  sections,
  collapsed,
  keyOf,
  bundleKeyOf,
  tiles,
  tileSize,
  galleryRatio,
  rowEstimate,
  headingEstimate = 38,
  bundleHeaderEstimate = 96,
  overscan = DEFAULT_OVERSCAN,
}: UseVirtualGroupedListOptions<Item>) {
  const { bindHead, bindList, listBox } = useListBox(scroller, enabled)
  const innerWidth = listBox.width - TILES_PADDING
  const tileColumns = columnsFor(Math.max(0, innerWidth), tileSize)
  const perBlock = tiles ? tileColumns * LINES_PER_BLOCK : null

  const entries = useMemo(
    () => (enabled ? flattenGroupedSections({ sections, collapsed, keyOf, bundleKeyOf, perBlock }) : []),
    [enabled, sections, collapsed, keyOf, bundleKeyOf, perBlock],
  )
  const keys = useMemo(() => entries.map((entry) => entry.key), [entries])
  const tileWidth = innerWidth > 0 ? tileWidthIn(innerWidth, tileColumns) : TILE_WIDTHS[sizeStep(tileSize)]
  const lineHeight = tileWidth / galleryRatio + TILE_GAP
  const estimate = useCallback(
    (index: number) => {
      const entry = entries[index]
      if (!entry) return rowEstimate
      if (entry.kind === "heading") return headingEstimate
      if (entry.kind === "bundleHeader") return bundleHeaderEstimate
      if (entry.kind === "row") return rowEstimate
      return Math.ceil(entry.items.length / tileColumns) * lineHeight + TILES_PADDING
    },
    [entries, rowEstimate, headingEstimate, bundleHeaderEstimate, tileColumns, lineHeight],
  )

  const rows = useVirtualRows({
    keys,
    scroller,
    offset: listBox.top,
    estimate,
    overscan,
    enabled,
  })

  const place = useCallback(
    (id: string) => chapterPlaceOf(entries, rows.layout.starts, listBox.top, id),
    [entries, rows.layout.starts, listBox.top],
  )

  return { entries, rows, listBox, bindHead, bindList, place }
}
