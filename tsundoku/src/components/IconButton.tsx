import type { ButtonHTMLAttributes, Ref } from "react"
import type { LucideIcon } from "lucide-react"
import { strings } from "../strings"
import { Button, type ButtonVariant } from "./Button"
import { Tooltip } from "./Tooltip"

interface IconButtonProps extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children" | "title" | "aria-label"> {
  /** What the button does: its tooltip and, for screen readers, its name. */
  label: string
  /** Optional tooltip text when richer than `label` (e.g. two-line hover hint), keeping `aria-label` concise. */
  tooltip?: string
  /** Its shortcut ("Ctrl+L"): key caps in its tooltip, and after its name for screen readers. */
  keys?: string
  icon: LucideIcon
  /** The icon's own color, such as `text-warning` for something paused, over the button's. */
  iconClassName?: string
  variant?: ButtonVariant
  size?: "icon" | "iconSm"
  loading?: boolean
  /** The button itself, for a caller that focuses it. */
  ref?: Ref<HTMLButtonElement>
}

/**
 * A button that shows only an icon, with its label as its tooltip and aria-label. The tooltip listens on a wrapper,
 * so a disabled button still says what it is.
 */
export function IconButton({
  label,
  tooltip,
  keys,
  icon: Icon,
  iconClassName,
  variant = "ghost",
  size = "icon",
  ...rest
}: IconButtonProps) {
  return (
    <Tooltip label={tooltip ?? label} keys={keys}>
      <Button
        size={size}
        variant={variant}
        aria-label={keys ? strings.shortcuts.withKeys(label, keys) : label}
        {...rest}
      >
        <Icon size={size === "iconSm" ? 14 : 16} className={iconClassName} />
      </Button>
    </Tooltip>
  )
}
