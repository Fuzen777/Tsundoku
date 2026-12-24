import { formatSizeTotal, sizeTotalTooltip, sumSizes, useSizeOf } from "../sizeTotals"
import { strings } from "../strings"
import { classes } from "./styles"

/** The size of `items` together, after a heading's count, as the open list weighs them (`SizeOfContext`): nothing
 * while totals are off or no size is known, a `+` and a breakdown in its hover text while some aren't. */
export function SizeTotalLabel<Item>({ items, separated = false, className }: {
  items: readonly Item[]
  /** Starts with the separator, after a count in the same text. */
  separated?: boolean
  className?: string
}) {
  const sizeOf = useSizeOf<Item>()
  if (!sizeOf) return null
  const total = sumSizes(items, sizeOf)
  const shown = formatSizeTotal(total)
  if (shown === null) return null
  return (
    <span className={classes("shrink-0 tabular-nums", className)} data-tooltip={sizeTotalTooltip(total) ?? undefined}>
      {separated ? strings.separator + shown : shown}
    </span>
  )
}
