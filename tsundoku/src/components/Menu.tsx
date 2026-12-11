import { MoreHorizontal, type LucideIcon } from "lucide-react"
import { MenuButton } from "./MenuButton"

export interface MenuItem {
  label: string
  onSelect: () => void
  /** A destructive action, in the danger color. */
  danger?: boolean
  /** Shown before the label in a right-click menu (ContextMenu), as the button it stands for. */
  icon?: LucideIcon
  /** In a `Menu` or `ContextMenu` (submenus included), the heading of the items that share it, shown over the first
   * of them: Apply a Rule… lists the manual rules, then the automatic ones. */
  group?: string
}

interface MenuProps {
  /** What the button opens, for screen readers and its tooltip. */
  label: string
  items: readonly MenuItem[]
  /** The button's icon; three dots by default. */
  icon?: LucideIcon
  disabled?: boolean
}

/** A ghost icon button that opens a short list of actions under it (or over it when near the bottom of the window),
 * under the headings of their groups, if any. Escape or a click elsewhere closes it. */
export function Menu({ label, items, icon = MoreHorizontal, disabled = false }: MenuProps) {
  return <MenuButton label={label} icon={icon} items={items} disabled={disabled} />
}
