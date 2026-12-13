import type { ReactNode } from "react"
import type { ItemGroup } from "../arrange"
import type { FoldedGroups } from "../foldedGroups"
import { classes } from "./styles"
import { GroupCheckbox, GroupHeading, type GroupSelection, type HeadingAction } from "./ArrangedList"
import { virtualEntrySpacing, type VirtualGroupEntry } from "../virtualGroups"
import type { VirtualRows } from "../virtualRows"

interface VirtualGroupedListBodyProps<Item> {
  entries: readonly VirtualGroupEntry<Item>[]
  rows: VirtualRows
  folds: FoldedGroups
  selection?: GroupSelection<Item>
  headingExtra?: (group: ItemGroup<Item>) => ReactNode
  groupActions?: (group: ItemGroup<Item>, path: string) => readonly HeadingAction[]
  renderBundleHeader?: (bundle: {
    items: readonly Item[]
    folded: boolean
    onFold: () => void
  }) => ReactNode
  renderItem: (item: Item) => ReactNode
  renderTiles?: (items: readonly Item[]) => ReactNode
}

/** Renders the visible window of a flattened `GroupedList` inside two virtualizer spacers. */
export function VirtualGroupedListBody<Item>({
  entries,
  rows,
  folds,
  selection,
  headingExtra,
  groupActions,
  renderBundleHeader,
  renderItem,
  renderTiles,
}: VirtualGroupedListBodyProps<Item>) {
  return (
    <div>
      {rows.before > 0 && <div style={{ height: rows.before }} />}
      {entries.slice(rows.first, rows.last + 1).map((entry, offset) => {
        const index = rows.first + offset
        let content: ReactNode
        switch (entry.kind) {
          case "heading": {
            const folded = folds.collapsed.has(entry.path)
            content = (
              <GroupHeading
                group={entry.group}
                count={entry.group.items.length}
                folded={folded}
                onFold={() => folds.toggle(entry.path)}
                nested={entry.nested}
                before={
                  selection && (
                    <GroupCheckbox items={entry.group.items} selection={selection} label={entry.group.label} />
                  )
                }
                after={headingExtra?.(entry.group)}
                actions={groupActions?.(entry.group, entry.path)}
              />
            )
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
        return (
          <div
            key={entry.key}
            data-row-key={entry.key}
            data-chapter={entry.kind === "heading" ? entry.path : undefined}
            ref={rows.measure}
            className={virtualEntrySpacing(entry, index)}
          >
            {content}
          </div>
        )
      })}
      {rows.after > 0 && <div style={{ height: rows.after }} />}
    </div>
  )
}
