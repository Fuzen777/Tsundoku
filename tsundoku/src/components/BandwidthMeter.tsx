import { useRef, useState } from "react"
import { ArrowDown, ArrowUp, Gauge, type LucideIcon } from "lucide-react"
import {
  activeSpeedLimits,
  bandwidthLabel,
  bandwidthTotals,
  hasAnySpeedLimit,
  hasDownloadSpeedLimit,
  hasUploadSpeedLimit,
} from "../bandwidth"
import { formatSpeed } from "../format"
import { useDownloadOptions, useQueue, useTorrentOptions, useTorrents } from "../queries"
import { useBandwidth } from "../queueEvents"
import { strings } from "../strings"
import { BandwidthPopover } from "./BandwidthPopover"
import { classes } from "./styles"

/**
 * What Tsundoku downloads and uploads now, left of the title bar's Pause button, and clickable at all times to
 * open the quick-control popover (`BandwidthPopover`). While anything downloads or seeds it shows live down/up speeds
 * with the arrows right-aligned beside the numbers so they never jump; while idle it shows a quiet Gauge icon (tinted
 * with the accent when any speed limit is active). Leaves the tabs' row under 40 rem so the tabs' icons still fit.
 */
export function BandwidthMeter() {
  const { data: queue = [] } = useQueue()
  const { data: torrents = [] } = useTorrents()
  const { data: downloadOptions } = useDownloadOptions()
  const { data: torrentOptions } = useTorrentOptions()
  const bandwidth = useBandwidth(queue, torrents)
  const totals = bandwidthTotals(bandwidth)
  const limits = activeSpeedLimits(downloadOptions, torrentOptions)
  const anyLimit = hasAnySpeedLimit(limits)
  const downLimit = hasDownloadSpeedLimit(limits)
  const upLimit = hasUploadSpeedLimit(limits)
  const [open, setOpen] = useState(false)
  const button = useRef<HTMLButtonElement>(null)

  const toggle = () => {
    if (open) {
      if (document.activeElement instanceof HTMLElement && document.activeElement !== button.current) {
        document.activeElement.blur()
      }
      setOpen(false)
    } else {
      setOpen(true)
    }
  }

  return (
    <div className="flex w-24 shrink-0 items-center justify-end @max-[40rem]:hidden">
      <button
        ref={button}
        type="button"
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={totals ? strings.bandwidth.title : strings.bandwidth.idleTitle}
        data-tooltip={open ? undefined : bandwidthLabel(bandwidth, limits)}
        onMouseDown={(event) => {
          if (open) event.stopPropagation()
        }}
        onClick={toggle}
        className={
          totals
            ? classes(
                "flex h-9 w-24 flex-col justify-center rounded-md px-1.5 text-xs/4 text-fg-secondary tabular-nums transition-colors hover:bg-input focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent",
                open && "bg-input",
              )
            : classes(
                "inline-flex size-8 items-center justify-center rounded-md transition-colors hover:bg-input focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent",
                open && "bg-input",
                anyLimit ? "text-accent" : "text-fg-muted hover:text-fg",
              )
        }
      >
        {totals ? (
          <>
            <Speed icon={ArrowDown} label={strings.bandwidth.down} speed={totals.down} limited={downLimit} />
            <Speed icon={ArrowUp} label={strings.bandwidth.up} speed={totals.up} limited={upLimit} />
          </>
        ) : (
          <Gauge size={16} aria-hidden />
        )}
      </button>
      {open && (
        <BandwidthPopover
          anchorRef={button}
          onClose={(why) => {
            setOpen(false)
            if (why === "escape") requestAnimationFrame(() => button.current?.focus())
          }}
        />
      )}
    </div>
  )
}

/** A right-aligned speed with its arrow fixed on the right edge so digits never shift the icon. */
function Speed({
  icon: Icon,
  label,
  speed,
  limited,
}: {
  icon: LucideIcon
  label: string
  speed: number
  limited: boolean
}) {
  return (
    <span className="flex items-center justify-end gap-1">
      <span className="sr-only">{label}</span>
      <span className={classes("whitespace-nowrap", speed === 0 && "text-fg-muted")}>{formatSpeed(speed)}</span>
      <Icon size={12} aria-hidden className={classes("shrink-0", limited ? "text-accent" : "text-fg-muted")} />
    </span>
  )
}
