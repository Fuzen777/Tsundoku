import { useRef, useState } from "react"
import { ChevronDown, type LucideIcon } from "lucide-react"
import { Button, type ButtonSize, type ButtonVariant } from "./Button"
import { ContextMenu, type ContextMenuItem } from "./ContextMenu"
import { IconButton } from "./IconButton"

interface MenuButtonProps {
  /** What the button opens, for screen readers and its tooltip. */
  label: string
  /** Optional tooltip text when richer than `label`, keeping `aria-label` concise. */
  tooltip?: string
  icon: LucideIcon
  /** Optional color override for the trigger icon. */
  iconClassName?: string
  items: readonly ContextMenuItem[]
  disabled?: boolean
  /** Shows the label beside the icon as a full button instead of an icon-only button. */
  showLabel?: boolean
  size?: ButtonSize
  variant?: ButtonVariant
}

/**
 * A button opening a list of actions under it, right-aligned to it, or over it when there's no room below:
 * a `ContextMenu` placed by the button, so it's drawn over everything and kept inside the window, even from the
 * details panel, whose own scrolling cuts off a `Menu`'s panel. A choice or Escape gives the focus back to the button.
 */
export function MenuButton({
  label,
  tooltip,
  icon: Icon,
  iconClassName,
  items,
  disabled = false,
  showLabel = false,
  size = "md",
  variant = "ghost",
}: MenuButtonProps) {
  const button = useRef<HTMLButtonElement>(null)
  const [under, setUnder] = useState<DOMRect | null>(null)
  const triggerProps = {
    ref: button,
    disabled,
    "aria-haspopup": "menu" as const,
    "aria-expanded": under !== null,
    // While it's open, the button's own press only closes it, rather than closing it as a click elsewhere then
    // opening it again.
    onMouseDown: (event: React.MouseEvent<HTMLButtonElement>) => {
      if (under) event.stopPropagation()
    },
    onClick: () => setUnder((open) => (open ? null : (button.current?.getBoundingClientRect() ?? null))),
  }
  return (
    <>
      {showLabel ? (
        <Button size={size} variant={variant} {...triggerProps}>
          <Icon size={size === "sm" ? 14 : 16} aria-hidden />
          {label}
          <ChevronDown size={14} className="text-fg-muted" aria-hidden />
        </Button>
      ) : (
        <IconButton
          label={label}
          tooltip={tooltip}
          icon={Icon}
          iconClassName={iconClassName}
          size={size === "iconSm" ? "iconSm" : "icon"}
          variant={variant}
          {...triggerProps}
        />
      )}
      {under && (
        <ContextMenu
          label={label}
          items={items}
          under={under}
          onClose={(why) => {
            setUnder(null)
            if (why !== "elsewhere") button.current?.focus()
          }}
        />
      )}
    </>
  )
}
