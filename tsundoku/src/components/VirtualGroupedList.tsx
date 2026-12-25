import type { ReactNode } from "react"
import type { ItemGroup } from "../arrange"
import type { FoldedGroups } from "../foldedGroups"
import { classes } from "./styles"
import { GroupCheckbox, GroupHeading, type GroupSelection, type HeadingAction } from "./ArrangedList"
import {
  STICKY_HEADING_HEIGHT,
  STICKY_NESTED_HEADING_HEIGHT,
  activeStickyHeadings,
  virtualDropZonePosition,
  virtualEntrySpacing,
  type HeadingEntry,
  type VirtualGroupEntry,
} from "../virtualGroups"
import type { VirtualRows } from "../virtualRows"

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
  const renderHeading = (
    entry: HeadingEntry<Item>,
    surface: "plain" | "bar",
    extraClassName?: string,
    includeDropId = false,
  ) => (
    <GroupHeading
      group={entry.group}
      count={entry.group.items.length}
      items={entry.group.items}
      folded={folds.collapsed.has(entry.path)}
      onFold={() => folds.toggle(entry.path)}
      nested={entry.nested}
      surface={surface}
      dropId={includeDropId ? dropTargetId?.(entry.group, entry.path) : undefined}
      className={extraClassName}
      before={selection && <GroupCheckbox items={entry.group.items} selection={selection} label={entry.group.label} />}
      after={headingExtra?.(entry.group)}
      actions={groupActions?.(entry.group, entry.path)}
    />
  )

  const pinned = stickyHeaders
    ? activeStickyHeadings(entries, rows.layout.starts, rows.layout.total, listTop, rows.scrollTop, stickyTop)
    : null

  return (
    <div>
      {pinned && (pinned.top || pinned.nested) && (
        <div className="sticky z-20 h-0 overflow-visible" style={{ top: stickyTop }} data-sticky-overlay>
          {pinned.nested && (
            <div
              className="pointer-events-none absolute -inset-x-1 z-10 overflow-hidden"
              style={{ top: STICKY_HEADING_HEIGHT, height: STICKY_NESTED_HEADING_HEIGHT }}
            >
              <div className="pointer-events-auto px-1" style={{ transform: `translateY(${pinned.nestedPush}px)` }}>
                {renderHeading(pinned.nested, "bar", undefined, true)}
              </div>
            </div>
          )}
          {pinned.top && (
            <div
              className="pointer-events-none absolute -inset-x-1 top-0 z-20 overflow-hidden"
              style={{ height: STICKY_HEADING_HEIGHT }}
            >
              <div className="pointer-events-auto px-1" style={{ transform: `translateY(${pinned.topPush}px)` }}>
                {renderHeading(pinned.top, "bar", undefined, true)}
              </div>
            </div>
          )}
        </div>
      )}
      {rows.before > 0 && <div style={{ height: rows.before }} />}
      {entries.slice(rows.first, rows.last + 1).map((entry, offset) => {
        const index = rows.first + offset
        let content: ReactNode
        switch (entry.kind) {
          case "heading": {
            const hiddenBehindSticky =
              pinned !== null && (entry.key === pinned.top?.key || entry.key === pinned.nested?.key)
            content = renderHeading(entry, stickyHeaders ? "bar" : "plain", hiddenBehindSticky ? "invisible" : undefined)
            break
          }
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
