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
export const STICKY_BREADCRUMB_HEIGHT = 28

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
      dropId?: string
    }
  | {
      kind: "bundleHeader"
      key: string
      bundleKey: string
      foldKey: string
      items: readonly Item[]
      folded: boolean
      dropId?: string
    }
  | {
      kind: "row"
      key: string
      item: Item
      inBundle: boolean
      bundleLast: boolean
      dropId?: string
    }
  | {
      kind: "tiles"
      key: string
      items: readonly Item[]
      inBundle: boolean
      bundleLast: boolean
      dropId?: string
    }

interface FlattenGroupedSectionsOptions<Item> {
  sections: readonly VirtualGroupSection<Item>[]
  collapsed: ReadonlySet<string>
  keyOf: (item: Item) => RowKey
  bundleKeyOf?: (item: Item) => string | null
  keepSingle?: (key: string) => boolean
  dropTargetId?: (group: ItemGroup<Item>, path: string) => string | undefined
  bundleDropTargetId?: (bundleKey: string, items: readonly Item[]) => string | undefined
  perBlock: number | null
}

/** Flattens one or more grouped sections into virtualized heading, bundle-header, row, and tile-block entries. */
export function flattenGroupedSections<Item>({
  sections,
  collapsed,
  keyOf,
  bundleKeyOf,
  keepSingle,
  dropTargetId,
  bundleDropTargetId,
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
    dropId: string | undefined,
  ) => {
    if (perBlock === null) {
      items.forEach((item, index) => {
        entries.push({
          kind: "row",
          key: `row:${keyOf(item)}`,
          item,
          inBundle,
          bundleLast: finalBundle && index === items.length - 1,
          dropId,
        })
      })
      return
    }
    if (perBlock === Number.POSITIVE_INFINITY) {
      if (items.length > 0) {
        entries.push({
          kind: "tiles",
          key: `tiles:${scopeKey}:masonry`,
          items: [...items],
          inBundle,
          bundleLast: finalBundle,
          dropId,
        })
      }
      return
    }
    for (let at = 0; at < items.length; at += perBlock) {
      entries.push({
        kind: "tiles",
        key: `tiles:${scopeKey}:${at}:${perBlock}`,
        items: items.slice(at, at + perBlock),
        inBundle,
        bundleLast: finalBundle && at + perBlock >= items.length,
        dropId,
      })
    }
  }

  const appendItems = (items: readonly Item[], scopeKey: string, groupDropId: string | undefined) => {
    const sharedKeyOf = (item: Item) => {
      const key = bundleKeyOf?.(item) ?? null
      return key !== null && (shared?.has(key) || keepSingle?.(key)) ? key : null
    }
    const listEntries: ListEntry<Item>[] =
      bundleKeyOf && shared ? bundled(items, sharedKeyOf) : items.map((item) => ({ item }))

    let run: Item[] = []
    let runIndex = 0
    const flushRun = () => {
      if (run.length === 0) return
      pushSlice(run, `${scopeKey}:r${runIndex}`, false, false, groupDropId)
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
      const bundleDropId = bundleDropTargetId?.(entry.bundle.key, entry.bundle.items) ?? groupDropId
      entries.push({
        kind: "bundleHeader",
        key: `bundle:${foldKey}`,
        bundleKey: entry.bundle.key,
        foldKey,
        items: entry.bundle.items,
        folded,
        dropId: bundleDropId,
      })
      if (!folded) {
        pushSlice(entry.bundle.items, foldKey, true, true, bundleDropId)
      }
    }
    flushRun()
  }

  const appendGroup = (
    group: ItemGroup<Item>,
    prefix: string,
    nested: boolean,
    sectionIndex: number,
    parentDropId: string | undefined,
  ) => {
    const path = groupPath(prefix, group.key)
    if (nested && group.key === "") {
      appendItems(group.items, path, parentDropId)
      return
    }
    const groupDropId = dropTargetId?.(group, path)
    entries.push({
      kind: "heading",
      key: `heading:${sectionIndex}:${path}`,
      group,
      path,
      nested,
      sectionIndex,
      dropId: groupDropId,
    })
    if (collapsed.has(path)) return
    if (group.subgroups) {
      for (const subgroup of group.subgroups) {
        appendGroup(subgroup, path, true, sectionIndex, groupDropId)
      }
    } else {
      appendItems(group.items, path, groupDropId)
    }
  }

  sections.forEach((section, sectionIndex) => {
    if (!section.grouped) {
      appendItems(
        section.groups.flatMap((group) => group.items),
        `s${sectionIndex}`,
        undefined,
      )
      return
    }
    for (const group of section.groups) {
      appendGroup(group, "", false, sectionIndex, undefined)
    }
  })

  return entries
}

/** Identifies an entry's edge position inside a contiguous virtual drop zone so borders render seamlessly. */
export function virtualDropZonePosition(
  entries: readonly { dropId?: string }[],
  index: number,
): "single" | "start" | "middle" | "end" | undefined {
  const id = entries[index]?.dropId
  if (!id) return undefined
  const samePrev = index > 0 && entries[index - 1]?.dropId === id
  const sameNext = index + 1 < entries.length && entries[index + 1]?.dropId === id
  if (!samePrev && !sameNext) return "single"
  if (!samePrev) return "start"
  if (!sameNext) return "end"
  return "middle"
}

/** A flattened heading entry in `entries`. */
export type HeadingEntry<Item> = Extract<VirtualGroupEntry<Item>, { kind: "heading" }>

/** Pinned single-line breadcrumb state above a virtualized grouped list, with push-off offset as the next top-level
 * heading slides underneath. */
export interface ActiveStickyHeadings<Item> {
  top: HeadingEntry<Item> | null
  nested: HeadingEntry<Item> | null
  pushY: number
}

/** Measured DOM geometry for a group section in a non-virtualized `GroupedList`. */
export interface DomGroupMeasure {
  path: string
  top: number
  bottom: number
  collapsed: boolean
  nested?: readonly {
    path: string
    top: number
    bottom: number
    collapsed: boolean
  }[]
}

/** Active pinned breadcrumb path pair and push-off offset for a non-virtualized `GroupedList`. */
export interface StickyBreadcrumbState {
  topPath: string
  nestedPath: string | null
  pushY: number
}

/** Single-level sticky heading result for flat virtualized grouped lists (such as History). */
export interface ActiveLinearStickyHeading<T> {
  heading: T
  pushY: number
}

/** Top padding in px applied above a virtualized heading entry (`pt-2` top-level, `pt-1` nested, `0` at index 0). */
export function virtualHeadingTopPadding(nested: boolean, index: number): number {
  if (index === 0) return 0
  return nested ? 4 : 8
}

/** Determines which top-level and optional nested group headings fill the single-line breadcrumb at `scrollTop`, plus
 * push-off offset as the next top-level heading approaches. */
export function activeStickyHeadings<Item>(
  entries: readonly VirtualGroupEntry<Item>[],
  starts: readonly number[],
  total: number,
  listTop: number,
  scrollTop: number,
  stickyTop: number,
  breadcrumbHeight = STICKY_BREADCRUMB_HEIGHT,
): ActiveStickyHeadings<Item> {
  const none: ActiveStickyHeadings<Item> = { top: null, nested: null, pushY: 0 }
  const probeTop = scrollTop - listTop + stickyTop
  if (entries.length === 0 || starts.length !== entries.length || probeTop <= 0) return none

  let topIndex = -1
  let nextTopIndex = -1
  for (let i = 0; i < entries.length; i += 1) {
    const entry = entries[i]
    if (entry.kind !== "heading" || entry.nested) continue
    const visualTop = starts[i] + virtualHeadingTopPadding(false, i)
    if (visualTop < probeTop) {
      topIndex = i
    } else {
      nextTopIndex = i
      break
    }
  }
  const endIndex = nextTopIndex === -1 ? entries.length : nextTopIndex
  if (topIndex === -1 || topIndex + 1 >= endIndex) return none

  const nextTopVisual = nextTopIndex === -1 ? total : starts[nextTopIndex] + virtualHeadingTopPadding(false, nextTopIndex)
  const nextTopDist = nextTopVisual - probeTop
  if (nextTopDist <= 0) return none
  const pushY = nextTopDist < breadcrumbHeight ? Math.round(nextTopDist - breadcrumbHeight) : 0

  let nestedIndex = -1
  let nextNestedIndex = -1
  for (let j = topIndex + 1; j < endIndex; j += 1) {
    const entry = entries[j]
    if (entry.kind !== "heading" || !entry.nested) continue
    const visualTop = starts[j] + virtualHeadingTopPadding(true, j)
    if (visualTop < probeTop) {
      nestedIndex = j
    } else {
      nextNestedIndex = j
      break
    }
  }
  const nestedLimit = nextNestedIndex === -1 ? endIndex : nextNestedIndex
  const nested =
    nestedIndex !== -1 && nestedIndex + 1 < nestedLimit
      ? (entries[nestedIndex] as HeadingEntry<Item>)
      : null

  return {
    top: entries[topIndex] as HeadingEntry<Item>,
    nested,
    pushY,
  }
}

/** Resolves the pinned single-line breadcrumb for measured non-virtualized `GroupedList` DOM sections. */
export function resolveDomStickyBreadcrumb(
  groups: readonly DomGroupMeasure[],
  containerBottom: number,
  scrollerTop: number,
  breadcrumbHeight = STICKY_BREADCRUMB_HEIGHT,
): StickyBreadcrumbState | null {
  let topIndex = -1
  for (let i = 0; i < groups.length; i += 1) {
    if (groups[i].top < scrollerTop) {
      topIndex = i
    } else {
      break
    }
  }
  if (topIndex === -1) return null
  const topGroup = groups[topIndex]
  if (topGroup.collapsed || topGroup.bottom <= scrollerTop) return null

  const nextBoundary = groups[topIndex + 1]?.top ?? containerBottom
  const nextDist = nextBoundary - scrollerTop
  if (nextDist <= 0) return null
  const pushY = nextDist < breadcrumbHeight ? Math.round(nextDist - breadcrumbHeight) : 0

  let nestedPath: string | null = null
  const nested = topGroup.nested ?? []
  for (const sub of nested) {
    if (sub.top < scrollerTop) {
      if (!sub.collapsed && sub.bottom > scrollerTop) nestedPath = sub.path
      else nestedPath = null
    } else {
      break
    }
  }

  return { topPath: topGroup.path, nestedPath, pushY }
}

/** Resolves the active pinned heading and push-off offset for a 1-level virtualized list (History). */
export function activeLinearStickyHeading<T extends { kind: string }>(
  entries: readonly T[],
  starts: readonly number[],
  total: number,
  listTop: number,
  scrollTop: number,
  topPadding: (index: number) => number,
  stickyTop = 0,
  breadcrumbHeight = STICKY_BREADCRUMB_HEIGHT,
): ActiveLinearStickyHeading<Extract<T, { kind: "heading" }>> | null {
  const probeTop = scrollTop - listTop + stickyTop
  if (entries.length === 0 || starts.length !== entries.length || probeTop <= 0) return null

  let headingIndex = -1
  let nextHeadingIndex = -1
  for (let i = 0; i < entries.length; i += 1) {
    if (entries[i].kind !== "heading") continue
    const visualTop = starts[i] + topPadding(i)
    if (visualTop < probeTop) {
      headingIndex = i
    } else {
      nextHeadingIndex = i
      break
    }
  }
  const endIndex = nextHeadingIndex === -1 ? entries.length : nextHeadingIndex
  if (headingIndex === -1 || headingIndex + 1 >= endIndex) return null

  const nextVisual =
    nextHeadingIndex === -1 ? total : starts[nextHeadingIndex] + topPadding(nextHeadingIndex)
  const nextDist = nextVisual - probeTop
  if (nextDist <= 0) return null
  const pushY = nextDist < breadcrumbHeight ? Math.round(nextDist - breadcrumbHeight) : 0

  return {
    heading: entries[headingIndex] as Extract<T, { kind: "heading" }>,
    pushY,
  }
}

/** Returns the pixel y-position of a heading chapter inside `scroller` (or null when absent). */
export function chapterPlaceOf<Item>(
  entries: readonly VirtualGroupEntry<Item>[],
  starts: readonly number[],
  listTop: number,
  id: string,
  stickyOffset = 0,
  stickyHeaders = false,
): number | null {
  const index = entries.findIndex((entry) => entry.kind === "heading" && entry.path === id)
  const start = index === -1 ? undefined : starts[index]
  if (start === undefined) return null
  if (stickyOffset === 0 && !stickyHeaders) return start + listTop
  const entry = entries[index] as HeadingEntry<Item>
  const topPad = stickyHeaders ? virtualHeadingTopPadding(entry.nested, index) : 0
  const offset = stickyOffset + (stickyHeaders && entry.nested ? STICKY_BREADCRUMB_HEIGHT : 0)
  return Math.max(0, start + listTop + topPad - offset)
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
  keepSingle?: (key: string) => boolean
  dropTargetId?: (group: ItemGroup<Item>, path: string) => string | undefined
  bundleDropTargetId?: (bundleKey: string, items: readonly Item[]) => string | undefined
  tileView?: "masonry" | "gallery" | null
  tileSize: number
  galleryRatio: number
  rowEstimate: number
  headingEstimate?: number
  bundleHeaderEstimate?: number
  overscan?: number
  stickyHeaders?: boolean
  stickyTop?: number
  measureKey?: string | number
}

/** Manages measurement, flattening, virtual windowing, and chapter placement for grouped lists above threshold. */
export function useVirtualGroupedList<Item>({
  enabled,
  scroller,
  sections,
  collapsed,
  keyOf,
  bundleKeyOf,
  keepSingle,
  dropTargetId,
  bundleDropTargetId,
  tileView = null,
  tileSize,
  galleryRatio,
  rowEstimate,
  headingEstimate,
  bundleHeaderEstimate = 96,
  overscan = DEFAULT_OVERSCAN,
  stickyHeaders = false,
  stickyTop = 0,
  measureKey,
}: UseVirtualGroupedListOptions<Item>) {
  const resolvedHeadingEstimate = headingEstimate ?? 38
  const { bindHead, bindList, listBox } = useListBox(scroller, enabled, measureKey)
  const innerWidth = listBox.width - TILES_PADDING
  const tileColumns = columnsFor(Math.max(0, innerWidth), tileSize)
  const perBlock =
    tileView === "gallery"
      ? tileColumns * LINES_PER_BLOCK
      : tileView === "masonry"
        ? Number.POSITIVE_INFINITY
        : null

  const entries = useMemo(
    () =>
      enabled
        ? flattenGroupedSections({
            sections,
            collapsed,
            keyOf,
            bundleKeyOf,
            keepSingle,
            dropTargetId,
            bundleDropTargetId,
            perBlock,
          })
        : [],
    [enabled, sections, collapsed, keyOf, bundleKeyOf, keepSingle, dropTargetId, bundleDropTargetId, perBlock],
  )
  const keys = useMemo(() => entries.map((entry) => entry.key), [entries])
  const tileWidth = innerWidth > 0 ? tileWidthIn(innerWidth, tileColumns) : TILE_WIDTHS[sizeStep(tileSize)]
  const lineHeight = tileWidth / galleryRatio + TILE_GAP
  const estimate = useCallback(
    (index: number) => {
      const entry = entries[index]
      if (!entry) return rowEstimate
      if (entry.kind === "heading") return resolvedHeadingEstimate
      if (entry.kind === "bundleHeader") return bundleHeaderEstimate
      if (entry.kind === "row") return rowEstimate
      return Math.ceil(entry.items.length / tileColumns) * lineHeight + TILES_PADDING
    },
    [entries, rowEstimate, resolvedHeadingEstimate, bundleHeaderEstimate, tileColumns, lineHeight],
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
    (id: string) => chapterPlaceOf(entries, rows.layout.starts, listBox.top, id, stickyTop, stickyHeaders),
    [entries, rows.layout.starts, listBox.top, stickyTop, stickyHeaders],
  )

  return { entries, rows, listBox, bindHead, bindList, place }
}
