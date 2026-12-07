import type { ButtonHTMLAttributes, Ref } from "react"
import type { LucideIcon } from "lucide-react"
import { strings } from "../strings"
import { Button, type ButtonVariant } from "./Button"
import { Tooltip } from "./Tooltip"

interface IconButtonProps extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children" | "title" | "aria-label"> {
  /** What the button does: its tooltip and, for screen readers, its name. */
  label: string
  /** Its shortcut ("Ctrl+L"): key caps in its tooltip, and after its name for screen readers. */
  keys?: string
  icon: LucideIcon
  variant?: ButtonVariant
  loading?: boolean
  /** The button itself, for a caller that focuses it. */
  ref?: Ref<HTMLButtonElement>
}

/**
 * A button that shows only an icon, with its label as its tooltip and aria-label. The tooltip listens on a wrapper,
 * so a disabled button still says what it is.
 */
export function IconButton({ label, keys, icon: Icon, variant = "ghost", ...rest }: IconButtonProps) {
  return (
    <Tooltip label={label} keys={keys}>
      <Button
        size="icon"
        variant={variant}
        aria-label={keys ? strings.shortcuts.withKeys(label, keys) : label}
        {...rest}
      >
        <Icon size={16} />
      </Button>
    </Tooltip>
  )
}
