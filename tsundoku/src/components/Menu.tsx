import { MoreHorizontal, type LucideIcon } from "lucide-react"
import { MenuButton } from "./MenuButton"

export interface MenuItem {
  label: string
  onSelect: () => void
  /** A destructive action, in the danger color. */
  danger?: boolean
  /** When set, the first click keeps the menu open and arms this item in danger red with `confirmLabel`; the second confirms. */
  confirmLabel?: string
  /** Optional target identity for two-step confirmation so changing items disarms it automatically. */
  confirmTarget?: string
  /** Disabled with `tooltip` explaining why; clicks and Enter do nothing. */
  disabled?: boolean
  /** Tooltip shown on the item (or why it's disabled). */
  tooltip?: string
  /** Draws a hairline divider above this item when preceded by another item without a new group heading. */
  separatorBefore?: boolean
  /** Shown before the label in a right-click menu (ContextMenu), as the button it stands for. */
  icon?: LucideIcon
  /** In a `Menu` or `ContextMenu` (submenus included), the heading of the items that share it, shown over the first
   * of them: Apply a Rule… lists the manual rules, then the automatic ones. */
  group?: string
}

interface MenuProps {
  /** What the button opens, for screen readers and its tooltip. */
  label: string
  /** Optional tooltip text when richer than `label`, keeping `aria-label` concise. */
  tooltip?: string
  items: readonly MenuItem[]
  /** The button's icon; three dots by default. */
  icon?: LucideIcon
  /** Optional color override for the trigger icon. */
  iconClassName?: string
  size?: "icon" | "iconSm"
  disabled?: boolean
}

/** A ghost icon button that opens a short list of actions under it (or over it when near the bottom of the window),
 * under the headings of their groups, if any. Escape or a click elsewhere closes it. */
export function Menu({
  label,
  tooltip,
  items,
  icon = MoreHorizontal,
  iconClassName,
  size = "icon",
  disabled = false,
}: MenuProps) {
  return (
    <MenuButton
      label={label}
      tooltip={tooltip}
      icon={icon}
      iconClassName={iconClassName}
      size={size}
      items={items}
      disabled={disabled}
    />
  )
}
