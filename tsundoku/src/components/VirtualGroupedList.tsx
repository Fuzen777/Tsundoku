import type { ReactNode } from "react"
import type { ItemGroup } from "../arrange"
import type { FoldedGroups } from "../foldedGroups"
import { classes } from "./styles"
import { GroupCheckbox, GroupHeading, type GroupSelection, type HeadingAction } from "./ArrangedList"
import { StickyGroupBreadcrumb } from "./StickyGroupBreadcrumb"
import {
  activeStickyHeadings,
  chapterPlaceOf,
  virtualDropZonePosition,
  virtualEntrySpacing,
  type HeadingEntry,
  type VirtualGroupEntry,
} from "../virtualGroups"
import { usePageScrollElement, type VirtualRows } from "../virtualRows"

interface VirtualGroupedListBodyProps<Item> {
  entries: readonly VirtualGroupEntry<Item>[]
  rows: VirtualRows
  folds: FoldedGroups
  selection?: GroupSelection<Item>
  headingExtra?: (group: ItemGroup<Item>) => ReactNode
  dropTargetId?: (group: ItemGroup<Item>, path: string) => string | undefined
  groupActions?: (group: ItemGroup<Item>, path: string) => readonly HeadingAction[]
  renderBundleHeader?: (bundle: {
    items: readonly Item[]
    folded: boolean
    onFold: () => void
  }) => ReactNode
  renderItem: (item: Item) => ReactNode
  renderTiles?: (items: readonly Item[]) => ReactNode
  stickyHeaders?: boolean
  stickyTop?: number
  listTop?: number
}

/** Renders the visible window of a flattened `GroupedList` inside two virtualizer spacers. */
export function VirtualGroupedListBody<Item>({
  entries,
  rows,
  folds,
  selection,
  headingExtra,
  dropTargetId,
  groupActions,
  renderBundleHeader,
  renderItem,
  renderTiles,
  stickyHeaders = false,
  stickyTop = 0,
  listTop = 0,
}: VirtualGroupedListBodyProps<Item>) {
  const scrollEl = usePageScrollElement()
  const renderHeading = (entry: HeadingEntry<Item>) => (
    <GroupHeading
      group={entry.group}
      count={entry.group.items.length}
      items={entry.group.items}
      folded={folds.collapsed.has(entry.path)}
      onFold={() => folds.toggle(entry.path)}
      nested={entry.nested}
      before={selection && <GroupCheckbox items={entry.group.items} selection={selection} label={entry.group.label} />}
      after={headingExtra?.(entry.group)}
      actions={groupActions?.(entry.group, entry.path)}
    />
  )

  const pinned = stickyHeaders
    ? activeStickyHeadings(entries, rows.layout.starts, rows.layout.total, listTop, rows.scrollTop, stickyTop)
    : null
  const deepest = pinned ? (pinned.nested ?? pinned.top) : null

  return (
    <div>
      {pinned?.top && deepest && (
        <StickyGroupBreadcrumb
          top={{
            group: pinned.top.group,
            path: pinned.top.path,
            count: pinned.top.group.items.length,
            items: pinned.top.group.items,
          }}
          nested={
            pinned.nested
              ? {
                  group: pinned.nested.group,
                  path: pinned.nested.path,
                  count: pinned.nested.group.items.length,
                  items: pinned.nested.group.items,
                }
              : null
          }
          pushY={pinned.pushY}
          stickyTop={stickyTop}
          onFold={() => folds.toggle(deepest.path)}
          onJumpTo={(path) => {
            const top = chapterPlaceOf(entries, rows.layout.starts, listTop, path, stickyTop, true)
            if (top !== null) scrollEl?.scrollTo({ top, behavior: "smooth" })
          }}
          before={
            selection && (
              <GroupCheckbox items={deepest.group.items} selection={selection} label={deepest.group.label} />
            )
          }
          after={headingExtra?.(deepest.group)}
          actions={groupActions?.(deepest.group, deepest.path)}
          dropId={dropTargetId?.(deepest.group, deepest.path)}
        />
      )}
      {rows.before > 0 && <div style={{ height: rows.before }} />}
      {entries.slice(rows.first, rows.last + 1).map((entry, offset) => {
        const index = rows.first + offset
        let content: ReactNode
        switch (entry.kind) {
          case "heading":
            content = renderHeading(entry)
            break
          case "bundleHeader":
            content = renderBundleHeader?.({
              items: entry.items,
              folded: entry.folded,
              onFold: () => folds.toggle(entry.foldKey),
            })
            break
          case "row": {
            const rendered = renderItem(entry.item)
            content = entry.inBundle ? (
              <div className={classes("ml-6 border-l-2 border-line pl-2", !entry.bundleLast && "pb-2")}>{rendered}</div>
            ) : (
              rendered
            )
            break
          }
          case "tiles": {
            const rendered = renderTiles?.(entry.items)
            content = entry.inBundle ? (
              <div className={classes("ml-6 border-l-2 border-line pl-2", !entry.bundleLast && "pb-2")}>{rendered}</div>
            ) : (
              rendered
            )
            break
          }
        }
        const dropZone = virtualDropZonePosition(entries, index)
        return (
          <div
            key={entry.key}
            data-row-key={entry.key}
            data-chapter={entry.kind === "heading" ? entry.path : undefined}
            data-pending-drop-id={entry.dropId}
            data-pending-drop-zone={dropZone}
            ref={rows.measure}
            className={classes(
              virtualEntrySpacing(entry, index),
              entry.dropId && "-mx-1.5 px-1.5 transition-colors",
            )}
          >
            {content}
          </div>
        )
      })}
      {rows.after > 0 && <div style={{ height: rows.after }} />}
    </div>
  )
}
