import type { ReactNode } from "react"

interface TooltipProps {
  /** What the tooltip says. The control should carry it as its accessible name too (an `aria-label`). */
  label: string
  /** Its shortcut ("Ctrl+L"), shown as key caps after the label. */
  keys?: string
  children: ReactNode
}

/**
 * Names an icon-only control: `label` shows in the app's tooltip (`tooltips.ts`) once the pointer rests on it, or the
 * keyboard's focus reaches it. It sits on a wrapper, so a disabled button inside still shows it.
 */
export function Tooltip({ label, keys, children }: TooltipProps) {
  return (
    <span data-tooltip={label} data-tooltip-keys={keys} className="inline-flex shrink-0">
      {children}
    </span>
  )
}
