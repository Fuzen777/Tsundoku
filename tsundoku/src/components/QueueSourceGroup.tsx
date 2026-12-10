import { useState, type ReactNode } from "react"
import { ChevronDown, ChevronRight, Pause, Play, RefreshCw, Trash2 } from "lucide-react"
import { resumeTheseDownloads, retryTheseDownloads, stopTheseDownloads } from "../api"
import type { QueueItem } from "../bindings/QueueItem"
import type { QueueSource } from "../bindings/QueueSource"
import { useCopy } from "../copyLink"
import { describeDownloadError, type ErrorDescription } from "../errors"
import { joinDetails } from "../format"
import { cancelDownloads, clearDownloads, queueBatchActions } from "../queueBatches"
import { useCombinedProgress } from "../queueEvents"
import { useQueueLook } from "../queueItems"
import { sourceSummary, stateCounts } from "../queueSources"
import { strings } from "../strings"
import { useContextMenu } from "../useContextMenu"
import { useOfferUndo } from "../undo"
import { Card } from "./Card"
import { Collapsible } from "./Collapsible"
import { ContextMenu } from "./ContextMenu"
import { IconButton } from "./IconButton"
import { QueueSourcePicture } from "./SourcePicture"
import { ProgressBar } from "./ProgressBar"
import { StatusMessage } from "./StatusMessage"

const text = strings.queue.source

interface QueueSourceGroupProps {
  source: QueueSource
  /** Its downloads in this part of the list. */
  items: readonly QueueItem[]
  folded: boolean
  onFold: () => void
  /** Its downloads, as rows or pictures (the Downloads view's choice). */
  rows: ReactNode
}

/**
 * The downloads picked together from one channel, playlist or account, under a heading of their own: a card with the
 * source's picture, name, kind and site, how far its downloads have come ("3 of 12 done · 2 downloading") with their
 * progress together while any downloads or waits, and the actions a row has, for all of them at once. Grouped by
 * status, it only says how many there are, since the status's heading says where they stand. A right-click on it
 * opens those actions as a menu, with Copy Links, and Clear and Cancel apart while some are finished and some aren't.
 * Its downloads hang under it on a line, as rows or pictures, as the whole view shows them. The chevron, or a click on
 * the picture or the name, folds them away.
 */
export function QueueSourceGroup({ source, items, folded, onFold, rows }: QueueSourceGroupProps) {
  const [error, setError] = useState<ErrorDescription | null>(null)
  const look = useQueueLook()
  const offerUndo = useOfferUndo()
  const copy = useCopy()
  const menu = useContextMenu()
  const fraction = useCombinedProgress(items)
  const counts = stateCounts(items)
  const ids = items.map((item) => item.id)
  const unfinished = items.length - counts.done
  const active = counts.running + counts.waiting > 0
  // The bar shows once there's something on it: none of them waiting with nothing done yet.
  const showsBar = counts.running > 0 || (active && counts.done > 0)

  const act = (action: () => Promise<unknown>) => {
    setError(null)
    action().catch((caught: unknown) => setError(describeDownloadError(caught)))
  }
  const unfinishedIds = items.filter((item) => item.state !== "done").map((item) => item.id)
  /** Cancel for each one not done, once confirmed, since what they downloaded is deleted. */
  const cancelAll = () => cancelDownloads(unfinishedIds, text.cancelTitle(unfinished, source.name), counts.done)
  /** Clear Finished for them, then an offer for a few seconds to put them back. */
  const clearFinished = () => clearDownloads(ids, offerUndo)
  const menuItems = queueBatchActions(items, {
    act,
    offerUndo,
    copy,
    cancelTitle: (count) => text.cancelTitle(count, source.name),
  })

  return (
    <section className="flex flex-col gap-2" aria-label={source.name}>
      <Card className="flex flex-col gap-2 p-3" onContextMenu={menu.onContextMenu}>
        {/* The controls move under the name when both don't fit on one line, so the name stays readable. */}
        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
          <div className="flex min-w-64 flex-1 items-center gap-3">
            <IconButton
              label={folded ? strings.lists.expand(source.name) : strings.lists.collapse(source.name)}
              icon={folded ? ChevronRight : ChevronDown}
              aria-expanded={!folded}
              onClick={onFold}
            />
            {/* The chevron is the control; the picture and the name only make it easier to hit. */}
            <div className="flex min-w-0 flex-1 cursor-pointer items-center gap-3" onClick={onFold}>
              <QueueSourcePicture listing={source} />
              <div className="flex min-w-0 flex-col gap-1">
                <p className="truncate font-semibold" data-tooltip={source.name}>
                  {source.name}
                </p>
                <p className="truncate text-xs text-fg-secondary">
                  {joinDetails([strings.picker.kinds[source.kind], source.siteName])}
                </p>
                <p className="truncate text-xs text-fg-secondary tabular-nums">{sourceSummary(items, look.byStatus)}</p>
              </div>
            </div>
          </div>
          <div className="ml-auto flex shrink-0 items-center gap-1">
            {active && (
              <IconButton
                label={text.pauseAll(source.name)}
                icon={Pause}
                variant="secondary"
                onClick={() => act(() => stopTheseDownloads(ids))}
              />
            )}
            {counts.stopped > 0 && (
              <IconButton
                label={text.resumeAll(source.name)}
                icon={Play}
                variant="secondary"
                onClick={() => act(() => resumeTheseDownloads(ids))}
              />
            )}
            {counts.failed > 0 && (
              <IconButton
                label={text.retryFailed(source.name)}
                icon={RefreshCw}
                variant="secondary"
                onClick={() => act(() => retryTheseDownloads(ids))}
              />
            )}
            {unfinished > 0 ? (
              <IconButton label={text.cancelAll(source.name)} icon={Trash2} onClick={() => act(cancelAll)} />
            ) : (
              <IconButton label={text.clearFinished(source.name)} icon={Trash2} onClick={() => act(clearFinished)} />
            )}
          </div>
        </div>
        {showsBar && <ProgressBar value={fraction} label={text.progress(source.name)} />}
        {error && <StatusMessage tone="danger" {...error} />}
        {menu.at && (
          <ContextMenu
            label={strings.lists.groupActions(source.name)}
            items={menuItems}
            at={menu.at}
            onClose={menu.close}
          />
        )}
      </Card>
      <Collapsible open={!folded} gap={2} className="ml-6 flex flex-col gap-2 border-l-2 border-line pl-2">
        {rows}
      </Collapsible>
    </section>
  )
}
