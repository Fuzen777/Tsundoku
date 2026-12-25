import { useEffect, useRef, useState, type ReactNode } from "react"
import { ChevronDown, ChevronRight, ExternalLink, Pause, Play, RefreshCw, Trash2, X } from "lucide-react"
import {
  cancelTheseDownloads,
  openWebPage,
  resumeTheseDownloads,
  retryTheseDownloads,
  stopTheseDownloads,
} from "../api"
import type { QueueItem } from "../bindings/QueueItem"
import type { QueueSource } from "../bindings/QueueSource"
import { useCopy } from "../copyLink"
import { describeDownloadError, type ErrorDescription } from "../errors"
import { joinDetails } from "../format"
import { useWatchedSources } from "../queries"
import { clearDownloads, queueBatchActions } from "../queueBatches"
import { useCombinedProgress } from "../queueEvents"
import { useQueueLook } from "../queueItems"
import { sourceSummary, stateCounts } from "../queueSources"
import { strings } from "../strings"
import { showTooltipNow } from "../tooltips"
import { confirmTargetForIds, useTwoStepConfirm } from "../twoStepConfirm"
import { useContextMenu } from "../useContextMenu"
import { useOfferUndo } from "../undo"
import { sourceName } from "../watchedSources"
import { Card } from "./Card"
import { Collapsible } from "./Collapsible"
import { ContextMenu } from "./ContextMenu"
import { IconButton } from "./IconButton"
import { QueueSourcePicture } from "./SourcePicture"
import { ProgressBar } from "./ProgressBar"
import { StatusMessage } from "./StatusMessage"
import { SizeTotalLabel } from "./SizeTotalLabel"
import { classes, DANGER_ARMED_CLASSES } from "./styles"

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

type QueueSourceHeaderProps = Omit<QueueSourceGroupProps, "rows">

/**
 * Header card for downloads picked together from one channel, playlist, or account, shared between animated
 * `QueueSourceGroup` sections and virtualized Downloads lists.
 */
export function QueueSourceHeader({ source, items, folded, onFold }: QueueSourceHeaderProps) {
  const [error, setError] = useState<ErrorDescription | null>(null)
  const look = useQueueLook()
  const { data: watched } = useWatchedSources()
  const watchedMatch = watched?.find((entry) => entry.url === source.url)
  const name = watchedMatch ? sourceName(watchedMatch) : source.name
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
  const cancelButtonRef = useRef<HTMLButtonElement>(null)
  const cancelConfirm = useTwoStepConfirm({
    targetKey: confirmTargetForIds(unfinishedIds),
    enabled: unfinished > 0,
    containerRef: cancelButtonRef,
  })
  useEffect(() => {
    if (cancelConfirm.armed) showTooltipNow(cancelButtonRef.current)
  }, [cancelConfirm.armed])
  /** Clear Finished for them, then an offer for a few seconds to put them back. */
  const clearFinished = () => clearDownloads(ids, offerUndo)
  const menuItems = (() => {
    const batch = queueBatchActions(items, {
      act,
      offerUndo,
      copy,
    })
    const openItem = { label: strings.openLink, icon: ExternalLink, onSelect: () => act(() => openWebPage(source.url)) }
    const copyIndex = batch.findIndex((action) => !action.inline)
    return copyIndex === -1 ? [...batch, openItem] : [...batch.slice(0, copyIndex), openItem, ...batch.slice(copyIndex)]
  })()

  return (
    <Card className="relative flex flex-col gap-2 p-3" aria-label={name} onContextMenu={menu.onContextMenu}>
      {/* The controls move under the name when both don't fit on one line, so the name stays readable. */}
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <div className="flex min-w-64 flex-1 items-center gap-3">
          <IconButton
            label={folded ? strings.lists.expand(name) : strings.lists.collapse(name)}
            icon={folded ? ChevronRight : ChevronDown}
            aria-expanded={!folded}
            onClick={onFold}
          />
          {/* The chevron is the control; the picture and the name only make it easier to hit. */}
          <div className="flex min-w-0 flex-1 cursor-pointer items-center gap-3" onClick={onFold}>
            <QueueSourcePicture listing={source} />
            <div className="flex min-w-0 flex-col gap-1">
              <p className="truncate font-semibold" data-tooltip={name}>
                {name}
              </p>
              <p className="truncate text-xs text-fg-secondary">
                {joinDetails([strings.picker.kinds[source.kind], source.siteName])}
              </p>
              <p className="truncate text-xs text-fg-secondary tabular-nums">
                {sourceSummary(items, look.byStatus)}
                <SizeTotalLabel items={items} separated />
              </p>
            </div>
          </div>
        </div>
        <div className="ml-auto flex shrink-0 items-center gap-1">
          {active && (
            <IconButton
              label={text.pauseAll(name)}
              icon={Pause}
              variant="secondary"
              onClick={() => act(() => stopTheseDownloads(ids))}
            />
          )}
          {counts.stopped > 0 && (
            <IconButton
              label={text.resumeAll(name)}
              icon={Play}
              variant="secondary"
              onClick={() => act(() => resumeTheseDownloads(ids))}
            />
          )}
          {counts.failed > 0 && (
            <IconButton
              label={text.retryFailed(name)}
              icon={RefreshCw}
              variant="secondary"
              onClick={() => act(() => retryTheseDownloads(ids))}
            />
          )}
          {unfinished > 0 ? (
            <IconButton
              ref={cancelButtonRef}
              label={cancelConfirm.armed ? strings.queue.batches.confirmCancel(unfinished) : text.cancelAll(name)}
              icon={Trash2}
              className={classes(cancelConfirm.armed && DANGER_ARMED_CLASSES)}
              onClick={() => cancelConfirm.trigger(() => act(() => cancelTheseDownloads(unfinishedIds)))}
            />
          ) : (
            <IconButton label={text.clearFinished(name)} icon={X} onClick={() => act(clearFinished)} />
          )}
        </div>
      </div>
      {showsBar && <ProgressBar value={fraction} label={text.progress(name)} />}
      {error && <StatusMessage tone="danger" {...error} />}
      {menu.at && (
        <ContextMenu
          label={strings.lists.groupActions(name)}
          items={menuItems}
          at={menu.at}
          onClose={menu.close}
        />
      )}
    </Card>
  )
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
  return (
    <section className="flex flex-col gap-2">
      <QueueSourceHeader source={source} items={items} folded={folded} onFold={onFold} />
      <Collapsible open={!folded} gap={2} className="ml-6 flex flex-col gap-2 border-l-2 border-line pl-2">
        {rows}
      </Collapsible>
    </section>
  )
}
