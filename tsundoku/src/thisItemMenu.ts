import { SquareMousePointer } from "lucide-react"
import type { ContextMenuItem } from "./components/ContextMenu"
import { strings } from "./strings"

/** The menu of several ticked items, with the right-clicked one's own menu in a This Item submenu at its end. */
export function withThisItem(
  batchItems: readonly ContextMenuItem[],
  itemItems: readonly ContextMenuItem[],
): ContextMenuItem[] {
  if (itemItems.length === 0) return [...batchItems]
  return [...batchItems, { label: strings.tiles.thisItem, icon: SquareMousePointer, items: itemItems }]
}
