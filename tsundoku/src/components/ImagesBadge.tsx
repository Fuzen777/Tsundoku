import type { MouseEvent } from "react"
import { Images } from "lucide-react"
import { classes, TILE_BADGE_CLASSES } from "./styles"
import { strings } from "../strings"

interface ImagesBadgeProps {
  count: number | null
  variant: "tile" | "row"
  onClick: () => void
  className?: string
}

/**
 * Clickable `<Images /> N` pill opening the multi-image gallery (`TSUN-009`), stopping propagation so surrounding
 * tile checkboxes or expandable cards do not toggle on click.
 */
export function ImagesBadge({ count, variant, onClick, className }: ImagesBadgeProps) {
  const hint = count !== null ? strings.imageGallery.countHint(count) : strings.imageGallery.fanboxHint
  const handleClick = (event: MouseEvent<HTMLButtonElement>) => {
    event.preventDefault()
    event.stopPropagation()
    onClick()
  }
  const handleMouseDown = (event: MouseEvent<HTMLButtonElement>) => {
    event.preventDefault()
    event.stopPropagation()
  }

  return (
    <button
      type="button"
      aria-label={hint}
      data-tooltip={hint}
      onMouseDown={handleMouseDown}
      onDoubleClick={(event) => {
        event.preventDefault()
        event.stopPropagation()
      }}
      onClick={handleClick}
      className={classes(
        "inline-flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 text-xs font-medium tabular-nums transition-colors focus-visible:outline-2 focus-visible:outline-accent",
        variant === "tile"
          ? TILE_BADGE_CLASSES
          : "border border-line bg-input text-fg-secondary hover:border-line-strong hover:text-fg",
        className,
      )}
    >
      <Images size={12} aria-hidden />
      {count !== null && <span>{count.toLocaleString()}</span>}
    </button>
  )
}
