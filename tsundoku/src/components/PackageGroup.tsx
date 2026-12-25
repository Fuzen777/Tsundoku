import { useEffect, useRef, useState, type ReactNode } from "react"
import {
  ChevronDown,
  ChevronRight,
  Download,
  FolderOpen,
  Link,
  MoreHorizontal,
  Package as PackageIcon,
  Pause,
  Pencil,
  Play,
  RefreshCw,
  Trash2,
  Unlink,
  X,
} from "lucide-react"
import {
  cancelTheseDownloads,
  openPackageFolder,
  resumeTheseDownloads,
  retryTheseDownloads,
  stopTheseDownloads,
} from "../api"
import type { Package } from "../bindings/Package"
import type { PendingLink } from "../bindings/PendingLink"
import type { QueueItem } from "../bindings/QueueItem"
import { useCopy } from "../copyLink"
import { describeDownloadError, type ErrorDescription } from "../errors"
import { pendingBatches, type PendingBatchKind } from "../pendingLinks"
import { clearDownloads, queueBatchActions } from "../queueBatches"
import { useCombinedProgress } from "../queueEvents"
import { useQueueLook } from "../queueItems"
import { sourceSummary, stateCounts } from "../queueSources"
import { strings } from "../strings"
import { showTooltipNow } from "../tooltips"
import { useContextMenu } from "../useContextMenu"
import { useOfferUndo } from "../undo"
import { confirmTargetForIds, useTwoStepConfirm } from "../twoStepConfirm"
import { Card } from "./Card"
import { Collapsible } from "./Collapsible"
import { ContextMenu, type ContextMenuItem } from "./ContextMenu"
import { IconButton } from "./IconButton"
import { MenuButton } from "./MenuButton"
import { ProgressBar } from "./ProgressBar"
import { StatusMessage } from "./StatusMessage"
import { classes, DANGER_ARMED_CLASSES } from "./styles"
import { SizeTotalLabel } from "./SizeTotalLabel"

const packageText = strings.packages.header

interface QueuePackageGroupProps {
  pkg: Package
  items: readonly QueueItem[]
  folded: boolean
  onFold: () => void
  onEdit: (pkg: Package, items: readonly QueueItem[]) => void
  onDissolve: (pkg: Package, items: readonly QueueItem[]) => void
  rows: ReactNode
}

type QueuePackageHeaderProps = Omit<QueuePackageGroupProps, "rows">

/** Collapsible package header card in Downloads, shared by animated `GroupedList` and virtualized lists. */
export function QueuePackageHeader({ pkg, items, folded, onFold, onEdit, onDissolve }: QueuePackageHeaderProps) {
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
  const clearFinished = () => clearDownloads(ids, offerUndo)

  const menuItems: ContextMenuItem[] = (() => {
    const batch = queueBatchActions(items, {
      act,
      offerUndo,
      copy,
    })
    const packageActions: ContextMenuItem[] = [
      { label: packageText.openFolderLabel, icon: FolderOpen, onSelect: () => act(() => openPackageFolder(pkg.id)) },
      { label: packageText.editLabel, icon: Pencil, onSelect: () => onEdit(pkg, items) },
      { label: packageText.dissolveLabel, icon: Unlink, onSelect: () => onDissolve(pkg, items) },
    ]
    const copyIndex = batch.findIndex((action) => !action.inline)
    return copyIndex === -1
      ? [...batch, ...packageActions]
      : [...batch.slice(0, copyIndex), ...packageActions, ...batch.slice(copyIndex)]
  })()

  return (
    <Card className="relative flex flex-col gap-2 p-3" aria-label={pkg.name} onContextMenu={menu.onContextMenu}>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <div className="flex min-w-64 flex-1 items-center gap-3">
          <IconButton
            label={folded ? strings.lists.expand(pkg.name) : strings.lists.collapse(pkg.name)}
            icon={folded ? ChevronRight : ChevronDown}
            aria-expanded={!folded}
            onClick={onFold}
          />
          <div className="flex min-w-0 flex-1 cursor-pointer items-center gap-3" onClick={onFold}>
            <div className="flex size-10 shrink-0 items-center justify-center rounded-md bg-input text-fg-secondary">
              <PackageIcon size={18} aria-hidden />
            </div>
            <div className="flex min-w-0 flex-col gap-0.5">
              <p className="truncate font-semibold" data-tooltip={pkg.name}>
                {pkg.name}
              </p>
              <p className="truncate text-xs text-fg-secondary" data-tooltip={strings.preview.savesIn(pkg.folder)}>
                {pkg.folder}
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
              label={packageText.pauseAll(pkg.name)}
              icon={Pause}
              variant="secondary"
              onClick={() => act(() => stopTheseDownloads(ids))}
            />
          )}
          {counts.stopped > 0 && (
            <IconButton
              label={packageText.resumeAll(pkg.name)}
              icon={Play}
              variant="secondary"
              onClick={() => act(() => resumeTheseDownloads(ids))}
            />
          )}
          {counts.failed > 0 && (
            <IconButton
              label={packageText.retryFailed(pkg.name)}
              icon={RefreshCw}
              variant="secondary"
              onClick={() => act(() => retryTheseDownloads(ids))}
            />
          )}
          <IconButton
            label={packageText.openFolder(pkg.name)}
            icon={FolderOpen}
            onClick={() => act(() => openPackageFolder(pkg.id))}
          />
          <IconButton
            label={packageText.edit(pkg.name)}
            icon={Pencil}
            onClick={() => onEdit(pkg, items)}
          />
          {unfinished > 0 ? (
            <IconButton
              ref={cancelButtonRef}
              label={cancelConfirm.armed ? strings.queue.batches.confirmCancel(unfinished) : packageText.cancelAll(pkg.name)}
              icon={Trash2}
              className={classes(cancelConfirm.armed && DANGER_ARMED_CLASSES)}
              onClick={() => cancelConfirm.trigger(() => act(() => cancelTheseDownloads(unfinishedIds)))}
            />
          ) : (
            <IconButton label={packageText.clearFinished(pkg.name)} icon={X} onClick={() => act(clearFinished)} />
          )}
          <MenuButton label={packageText.actions(pkg.name)} icon={MoreHorizontal} items={menuItems} />
        </div>
      </div>
      {showsBar && <ProgressBar value={fraction} label={packageText.progress(pkg.name)} />}
      {error && <StatusMessage tone="danger" {...error} />}
      {menu.at && (
        <ContextMenu
          label={packageText.actions(pkg.name)}
          items={menuItems}
          at={menu.at}
          onClose={menu.close}
        />
      )}
    </Card>
  )
}

/** Downloads grouped under a JDownloader-style collapsible package card. */
export function QueuePackageGroup({ pkg, items, folded, onFold, onEdit, onDissolve, rows }: QueuePackageGroupProps) {
  return (
    <section className="flex flex-col gap-2">
      <QueuePackageHeader pkg={pkg} items={items} folded={folded} onFold={onFold} onEdit={onEdit} onDissolve={onDissolve} />
      <Collapsible open={!folded} gap={2} className="ml-6 flex flex-col gap-2 border-l-2 border-line pl-2">
        {rows}
      </Collapsible>
    </section>
  )
}

interface PendingPackageGroupProps {
  pkg: Package
  items: readonly PendingLink[]
  folded: boolean
  onFold: () => void
  selection?: {
    isSelected: (item: PendingLink) => boolean
    onSelect: (items: readonly PendingLink[], selected: boolean) => void
  }
  busy?: boolean
  canStart: boolean
  onStartItems: (items: PendingLink[]) => void
  onTryAgainItems: (ids: number[]) => void
  onRemoveItems: (ids: number[]) => void
  onEdit: (pkg: Package) => void
  onDissolve: (pkg: Package) => void
  dropId?: string
  rows: ReactNode
}

type PendingPackageHeaderProps = Omit<PendingPackageGroupProps, "rows">

/** Collapsible package header card in Pending, shared by `GroupedList` and virtualized Pending views. */
export function PendingPackageHeader({
  pkg,
  items,
  folded,
  onFold,
  selection,
  busy = false,
  canStart,
  onStartItems,
  onTryAgainItems,
  onRemoveItems,
  onEdit,
  onDissolve,
  dropId,
}: PendingPackageHeaderProps) {
  const [error, setError] = useState<ErrorDescription | null>(null)
  const copy = useCopy()
  const menu = useContextMenu()
  const removeButtonRef = useRef<HTMLSpanElement>(null)

  const allSelected = selection ? items.length > 0 && items.every(selection.isSelected) : false
  const someSelected = selection ? items.some(selection.isSelected) && !allSelected : false
  const ids = items.map((link) => link.id)
  const batches = pendingBatches(items)
  const startBatch = batches.find((batch) => batch.kind === "start")
  const downloadAgainBatch = batches.find((batch) => batch.kind === "downloadAgain")
  const retryBatch = batches.find((batch) => batch.kind === "tryAgain")

  const removeConfirm = useTwoStepConfirm({
    targetKey: confirmTargetForIds(ids),
    enabled: !busy && items.length > 0,
    containerRef: removeButtonRef,
  })

  const act = (action: () => Promise<unknown>) => {
    setError(null)
    action().catch((caught: unknown) => setError(describeDownloadError(caught)))
  }

  const batchAct: Record<PendingBatchKind, (batchLinks: PendingLink[]) => void> = {
    start: (these) => onStartItems(these),
    downloadAgain: (these) => onStartItems(these),
    tryAgain: (these) => onTryAgainItems(these.map((link) => link.id)),
    prefetch: () => {},
    refetch: () => {},
    copyLinks: (these) =>
      copy(
        these.map((link) => link.preview?.video.url ?? link.link).join("\n"),
        strings.copyLinks(these.length),
      ),
    remove: (these) => onRemoveItems(these.map((link) => link.id)),
  }

  const menuItems: ContextMenuItem[] = [
    ...batches
      .filter((batch) => batch.kind !== "remove" && batch.kind !== "copyLinks")
      .map((batch) => ({
        label: strings.pending.batches[batch.kind](batch.links.length),
        icon: batch.kind === "tryAgain" ? RefreshCw : Download,
        disabled: (batch.kind === "start" || batch.kind === "downloadAgain") && (busy || !canStart),
        onSelect: () => batchAct[batch.kind](batch.links),
      })),
    { label: packageText.openFolderLabel, icon: FolderOpen, onSelect: () => act(() => openPackageFolder(pkg.id)) },
    { label: packageText.editLabel, icon: Pencil, onSelect: () => onEdit(pkg) },
    { label: packageText.dissolveLabel, icon: Unlink, onSelect: () => onDissolve(pkg) },
    {
      label: strings.pending.batches.copyLinks(items.length),
      icon: Link,
      onSelect: () => batchAct.copyLinks([...items]),
    },
    {
      label: strings.pending.batches.remove(items.length),
      icon: Trash2,
      danger: true,
      confirmLabel: strings.pending.confirmRemove(items.length),
      confirmTarget: confirmTargetForIds(ids),
      onSelect: () => onRemoveItems(ids),
    },
  ]

  return (
    <Card
      data-pending-drop-id={dropId}
      className="flex flex-col gap-2 p-3"
      aria-label={pkg.name}
      onContextMenu={menu.onContextMenu}
    >
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <div className="flex min-w-64 flex-1 items-center gap-3">
          {selection && (
            <input
              type="checkbox"
              ref={(box) => {
                if (box) box.indeterminate = someSelected
              }}
              aria-label={strings.lists.selectGroup(pkg.name)}
              data-tooltip={strings.lists.selectGroup(pkg.name)}
              checked={allSelected}
              onChange={(event) => selection.onSelect(items, event.target.checked)}
              className="size-4 shrink-0 accent-accent"
            />
          )}
          <IconButton
            label={folded ? strings.lists.expand(pkg.name) : strings.lists.collapse(pkg.name)}
            icon={folded ? ChevronRight : ChevronDown}
            aria-expanded={!folded}
            onClick={onFold}
          />
          <div className="flex min-w-0 flex-1 cursor-pointer items-center gap-3" onClick={onFold}>
            <div className="flex size-10 shrink-0 items-center justify-center rounded-md bg-input text-fg-secondary">
              <PackageIcon size={18} aria-hidden />
            </div>
            <div className="flex min-w-0 flex-col gap-0.5">
              <p className="truncate font-semibold" data-tooltip={pkg.name}>
                {pkg.name}
              </p>
              <p className="truncate text-xs text-fg-secondary" data-tooltip={strings.preview.savesIn(pkg.folder)}>
                {pkg.folder}
              </p>
              <p className="truncate text-xs text-fg-secondary tabular-nums">
                {packageText.linkCount(items.length)}
                <SizeTotalLabel items={items} separated />
              </p>
            </div>
          </div>
        </div>
        <div className="ml-auto flex shrink-0 items-center gap-1">
          {startBatch && (
            <IconButton
              label={packageText.startAll(pkg.name)}
              icon={Download}
              variant="secondary"
              disabled={busy || !canStart}
              onClick={() => onStartItems(startBatch.links)}
            />
          )}
          {!startBatch && downloadAgainBatch && (
            <IconButton
              label={strings.pending.batches.downloadAgain(downloadAgainBatch.links.length)}
              icon={Download}
              variant="secondary"
              disabled={busy || !canStart}
              onClick={() => onStartItems(downloadAgainBatch.links)}
            />
          )}
          {retryBatch && (
            <IconButton
              label={strings.pending.batches.tryAgain(retryBatch.links.length)}
              icon={RefreshCw}
              variant="secondary"
              disabled={busy}
              onClick={() => onTryAgainItems(retryBatch.links.map((link) => link.id))}
            />
          )}
          <IconButton
            label={packageText.openFolder(pkg.name)}
            icon={FolderOpen}
            disabled={busy}
            onClick={() => act(() => openPackageFolder(pkg.id))}
          />
          <IconButton
            label={packageText.edit(pkg.name)}
            icon={Pencil}
            disabled={busy}
            onClick={() => onEdit(pkg)}
          />
          <span ref={removeButtonRef} className="contents">
            <IconButton
              label={removeConfirm.armed ? strings.pending.confirmRemove(items.length) : packageText.removeAll(pkg.name)}
              icon={Trash2}
              disabled={busy}
              className={classes(removeConfirm.armed && DANGER_ARMED_CLASSES)}
              onClick={() => removeConfirm.trigger(() => onRemoveItems(ids))}
            />
          </span>
          <MenuButton label={packageText.actions(pkg.name)} icon={MoreHorizontal} items={menuItems} disabled={busy} />
        </div>
      </div>
      {error && <StatusMessage tone="danger" {...error} />}
      {menu.at && (
        <ContextMenu
          label={packageText.actions(pkg.name)}
          items={menuItems}
          at={menu.at}
          onClose={menu.close}
        />
      )}
    </Card>
  )
}

/** Pending links grouped under a JDownloader-style collapsible package card. */
export function PendingPackageGroup({
  pkg,
  items,
  folded,
  onFold,
  selection,
  busy,
  canStart,
  onStartItems,
  onTryAgainItems,
  onRemoveItems,
  onEdit,
  onDissolve,
  dropId,
  rows,
}: PendingPackageGroupProps) {
  return (
    <section
      data-pending-drop-id={dropId}
      className={classes("flex flex-col gap-2", dropId && "-mx-1.5 rounded-lg p-1.5 transition-colors")}
    >
      <PendingPackageHeader
        pkg={pkg}
        items={items}
        folded={folded}
        onFold={onFold}
        selection={selection}
        busy={busy}
        canStart={canStart}
        onStartItems={onStartItems}
        onTryAgainItems={onTryAgainItems}
        onRemoveItems={onRemoveItems}
        onEdit={onEdit}
        onDissolve={onDissolve}
      />
      <Collapsible open={!folded} gap={2} className="ml-6 flex flex-col gap-2 border-l-2 border-line pl-2">
        {rows}
      </Collapsible>
    </section>
  )
}
