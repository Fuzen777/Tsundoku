import { ArrowDown, ArrowUp, type LucideIcon } from "lucide-react"
import { bandwidthLabel, bandwidthTotals } from "../bandwidth"
import { formatSpeed } from "../format"
import { useQueue, useTorrents } from "../queries"
import { useBandwidth } from "../queueEvents"
import { strings } from "../strings"

/**
 * What Tsundoku downloads and uploads now, left of the title bar's Pause button: the downloads' and the torrents'
 * speeds together, down over up, while anything downloads or seeds, each part's own in its tooltip. Its width stays
 * the same, empty while nothing runs, so the tabs beside it never move; it leaves the tabs' row when that's under
 * 40 rem (a narrow window), so the tabs' icons still fit.
 */
export function BandwidthMeter() {
  const { data: queue = [] } = useQueue()
  const { data: torrents = [] } = useTorrents()
  const bandwidth = useBandwidth(queue, torrents)
  const totals = bandwidthTotals(bandwidth)
  return (
    <div
      data-tooltip={totals ? bandwidthLabel(bandwidth) : undefined}
      className="flex w-22 shrink-0 flex-col justify-center text-xs/4 text-fg-secondary tabular-nums @max-[40rem]:hidden"
    >
      {totals && (
        <>
          <Speed icon={ArrowDown} label={strings.bandwidth.down} speed={totals.down} />
          <Speed icon={ArrowUp} label={strings.bandwidth.up} speed={totals.up} />
        </>
      )}
    </div>
  )
}

/** A speed with its arrow, the number against the right edge. */
function Speed({ icon: Icon, label, speed }: { icon: LucideIcon; label: string; speed: number }) {
  return (
    <span className="flex items-center justify-between gap-1">
      <Icon size={12} aria-hidden className="text-fg-muted" />
      <span className="sr-only">{label}</span>
      <span className={speed === 0 ? "text-fg-muted" : undefined}>{formatSpeed(speed)}</span>
    </span>
  )
}
