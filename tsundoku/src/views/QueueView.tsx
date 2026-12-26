import { useMemo, useState } from "react"
import { useQueryClient } from "@tanstack/react-query"
import { ListVideo } from "lucide-react"
import {
  clearFinishedDownloads,
  confirmWithUser,
  dissolvePackage,
  queryKeys,
  queueRenameMove,
  renameQueueItem,
  restoreClearedDownloads,
  resumeAllDownloads,
  retryFailedDownloads,
  setQueuePackages,
  stopAllDownloads,
} from "../api"
import {
  arrangeNested,
  chaptersOf,
  chosenFolderGroup,
  folderGroup,
  groupPath,
  LIST_GROUPS,
  LIST_SORTS,
  NO_GROUP,
  packageGroup,
  sameFolder,
  unknownRuleGroup,
  type GroupPlace,
  type SortFacts,
} from "../arrange"
import type { Destination } from "../bindings/Destination"
import type { FolderFrom } from "../bindings/FolderFrom"
import type { ListGroup } from "../bindings/ListGroup"
import type { Package } from "../bindings/Package"
import type { PackageEditSummary } from "../bindings/PackageEditSummary"
import type { QueueItem } from "../bindings/QueueItem"
import type { QueueState } from "../bindings/QueueState"
import { useChapters } from "../chapters"
import { useCopy } from "../copyLink"
import { ArrangeControls, GroupedList, type Bundling } from "../components/ArrangedList"
import { VirtualGroupedListBody } from "../components/VirtualGroupedList"
import { Button } from "../components/Button"
import { DetailsDock } from "../components/DetailsDock"
import { EmptyState } from "../components/EmptyState"
import { PackageDialog } from "../components/PackageDialog"
import { QueuePackageGroup, QueuePackageHeader } from "../components/PackageGroup"
import { Page } from "../components/Page"
import { PickerViewControls } from "../components/PickerViewControls"
import { QueueRow, type RowOpening } from "../components/QueueRow"
import { QueueSourceGroup, QueueSourceHeader } from "../components/QueueSourceGroup"
import { QueueTiles } from "../components/QueueTiles"
import { RelinkDialog } from "../components/RelinkDialog"
import { RenameDialog } from "../components/RenameDialog"
import { StatusMessage } from "../components/StatusMessage"
import { WaysToAdd, type WayToAdd } from "../components/WaysToAdd"
import { describeDownloadError, type ErrorDescription } from "../errors"
import { joinDetails } from "../format"
import { useFoldedGroups } from "../foldedGroups"
import { isPackageBundleKey, packageMap, queueBundleKey, sharedBaseFolder } from "../packages"
import {
  useAppearanceOptions,
  useDownloadDestinations,
  useFolderFromGroupOf,
  useListArrangement,
  usePackages,
  usePickerLayout,
  usePresets,
  useQueue,
  useRuleGroupOf,
} from "../queries"
import { queueBatchActions } from "../queueBatches"
import { moveQueueItemToPackage, QueueLookContext } from "../queueItems"
import { stateCounts } from "../queueSources"
import { queueRenameTarget } from "../rename"
import { useRenameKey } from "../shortcuts"
import { strings } from "../strings"
import { useShownRow } from "../tileRows"
import { useOfferUndo, type UndoOffer } from "../undo"
import { DEFAULT_VIRTUALIZE_ABOVE, useVirtualGroupedList, type VirtualGroupSection } from "../virtualGroups"
import { useToggledIds } from "../virtualRows"
import { SizeTotalLabel } from "../components/SizeTotalLabel"
import { SizeOfContext, queueItemBytes } from "../sizeTotals"

/** The buttons for the whole queue, each shown while a download is in a state it acts on, as the row's own button. An
 * action that removes something offers to undo it. */
const WHOLE_QUEUE_ACTIONS: readonly {
  label: string
  states: readonly QueueState[]
  action: (offerUndo: (offer: UndoOffer) => void) => Promise<void>
}[] = [
  { label: strings.queue.pauseAll, states: ["running", "waiting"], action: stopAllDownloads },
  { label: strings.queue.resumeAll, states: ["stopped"], action: resumeAllDownloads },
  { label: strings.queue.retryFailed, states: ["failed"], action: retryFailedDownloads },
  { label: strings.queue.clearFinished, states: ["done"], action: clearFinishedWithUndo },
]

/** Clear Finished, then an offer for a few seconds to put the downloads back where they were. */
async function clearFinishedWithUndo(offerUndo: (offer: UndoOffer) => void): Promise<void> {
  const cleared = await clearFinishedDownloads()
  if (cleared > 0) {
    offerUndo({
      message: strings.queue.cleared(cleared),
      undo: restoreClearedDownloads,
      describeError: describeDownloadError,
    })
  }
}

/** Downloads has no tick boxes. */
const NOTHING_TO_TICK: readonly number[] = []

/** The ways to add links an empty queue offers: by hand first. */
const QUEUE_WAYS: readonly WayToAdd[] = ["paste", "drop", "watch", "shortcut", "bookmark", "sendButtons"]

/** Formats what editing a package did to its finished or running items as a concise banner message. */
function packageEditNotice(summary: PackageEditSummary): { tone: "neutral" | "warning"; message: string } | null {
  const text = strings.packages.editResult
  const parts = [
    summary.movedDone > 0 && text.moved(summary.movedDone, summary.package.folder),
    summary.missingDone > 0 && text.missing(summary.missingDone),
    summary.failedDone > 0 && text.failed(summary.failedDone),
    summary.skippedRunning > 0 && text.skippedRunning(summary.skippedRunning),
  ].filter((part): part is string => Boolean(part))
  if (parts.length === 0) return null
  return {
    tone: summary.failedDone > 0 || summary.missingDone > 0 ? "warning" : "neutral",
    message: joinDetails(parts),
  }
}

/**
 * The Downloads view (the queue, in the code): every download added and not cleared yet, grouped and sorted as its
 * toolbar says, those picked together from one source under its heading, as rows (List) or pictures (Masonry, Gallery),
 * one choice for the whole view, kept in its header so it stays in sight however far the list is scrolled. Grouped, the
 * sidebar lists its groups under it as chapters, a status's groups as their subchapters, and each heading acts on its
 * group's downloads at once: Pause, Resume, Retry, then Cancel or Clear as icons after it, all of them with Copy Links
 * in its right-click menu.
 */
export function QueueView() {
  const queryClient = useQueryClient()
  const { data: items = [] } = useQueue()
  const { data: packagesOverview } = usePackages()
  const { data: presets } = usePresets()
  const packagesById = useMemo(() => packageMap(packagesOverview), [packagesOverview])
  const { data: appearance } = useAppearanceOptions()
  const showSizeTotals = appearance?.showSizeTotals ?? true
  const virtualizeAbove = appearance?.virtualizeAbove ?? DEFAULT_VIRTUALIZE_ABOVE
  const virtualized = items.length > virtualizeAbove
  const [openLogs, toggleLog] = useToggledIds()
  const [enteringPasswords, , setEnteringPassword] = useToggledIds()
  const [renaming, setRenaming] = useState<QueueItem | null>(null)
  const [relinking, setRelinking] = useState<QueueItem | null>(null)
  const [creatingPackageFor, setCreatingPackageFor] = useState<QueueItem | null>(null)
  const [editingPackage, setEditingPackage] = useState<{
    pkg: Package
    doneCount: number
    runningCount: number
  } | null>(null)
  const [editNotice, setEditNotice] = useState<{ tone: "neutral" | "warning"; message: string } | null>(null)
  const [queueError, setQueueError] = useState<ErrorDescription | null>(null)
  const { arrangement, ready, change: changeArrangement, error: arrangeError } = useListArrangement("queue")
  const { group, byStatus } = arrangement
  // Grouped by rule, each download is grouped by what gave it its folder when it was added, which it keeps. One added
  // before that was kept is asked about again, as the rules say now.
  const folderFromGroupOf = useFolderFromGroupOf(group === "rule")
  const ruleGroupOf = useRuleGroupOf(group === "rule")
  const destinations = useDownloadDestinations(
    items.map((item) => ({
      video: item.video,
      presetId: item.preset?.id ?? null,
      ruleId: item.ruleId,
      enabled: group === "rule" && !item.folderChosen && item.folderFrom === null,
    })),
  )
  const destinationOf = new Map(items.map((item, index) => [item.id, destinations[index]]))
  const groupers: Groupers = { folderFromGroupOf, ruleGroupOf }
  const groups = arrangeNested(
    items,
    arrangement,
    queueFacts,
    byStatus ? queueStatusGroup : null,
    group === "none" ? null : (item) => queueGroup(item, group, destinationOf.get(item.id), groupers),
  )
  const actions = WHOLE_QUEUE_ACTIONS.filter(({ states }) => items.some((item) => states.includes(item.state)))
  const grouped = group !== "none" || byStatus
  const look = useMemo(
    () => ({ byStatus, onRename: setRenaming, onRelink: setRelinking, onNewPackage: setCreatingPackageFor }),
    [byStatus, setRenaming, setRelinking, setCreatingPackageFor],
  )
  const { layout, change: changeLayout } = usePickerLayout("queueSources")
  const tiles = layout.view === "list" ? null : layout.view

  const folds = useFoldedGroups("queue")
  const { scrollRef, markShown } = useChapters({
    view: "queue",
    chapters: grouped ? chaptersOf(groups) : [],
    // A status's group folded away is unfolded to go to one of its groups.
    reveal: (id) => {
      const holder = groupPath("", id.split("/")[1])
      if (holder !== id && folds.collapsed.has(holder)) folds.toggle(holder)
    },
    place: virtualized ? (id) => place(id) : undefined,
  })
  const sections: VirtualGroupSection<QueueItem>[] = groups.length > 0 ? [{ groups, grouped }] : []
  const { entries: virtualEntries, rows: virtualRows, listBox, bindHead, bindList, place } = useVirtualGroupedList({
    enabled: virtualized && items.length > 0,
    scroller: scrollRef,
    sections,
    collapsed: folds.collapsed,
    keyOf: (item) => item.id,
    bundleKeyOf: queueBundleKey,
    keepSingle: isPackageBundleKey,
    tileView: tiles,
    tileSize: layout.size,
    galleryRatio: items.every((item) => item.video.post !== null) ? 1 : 16 / 9,
    rowEstimate: 102,
    stickyHeaders: true,
  })
  // In Masonry and Gallery, the download whose row shows in the details panel, one for the whole view.
  const tileRows = useShownRow<RowOpening>(scrollRef)
  const shownItem = tiles && tileRows.shown ? items.find((item) => item.id === tileRows.shown?.id) : undefined
  useRenameKey(shownItem?.id ?? null, NOTHING_TO_TICK, (id) => {
    const item = items.find((candidate) => candidate.id === id)
    if (item) setRenaming(item)
  })

  const offerUndo = useOfferUndo()
  const copy = useCopy()
  const actOnAll = (action: (offerUndo: (offer: UndoOffer) => void) => Promise<void>) => {
    setQueueError(null)
    action(offerUndo).catch((error: unknown) => setQueueError(describeDownloadError(error)))
  }

  function openPackageEditor(pkg: Package) {
    const pkgItems = items.filter((item) => item.packageId === pkg.id)
    const counts = stateCounts(pkgItems)
    setEditingPackage({ pkg, doneCount: counts.done, runningCount: counts.running })
  }

  async function handleDissolvePackage(pkg: Package) {
    const stoppedCount = items.filter((item) => item.packageId === pkg.id && item.state === "stopped").length
    if (
      stoppedCount > 0 &&
      !(await confirmWithUser({
        title: strings.packages.dissolveConfirm.title(pkg.name),
        message: strings.packages.dissolveConfirm.message(stoppedCount),
        confirmLabel: strings.packages.dissolveConfirm.confirm,
        cancelLabel: strings.dialogs.cancel,
      }))
    ) {
      return
    }
    setQueueError(null)
    try {
      await dissolvePackage(pkg.id)
    } catch (error) {
      setQueueError(describeDownloadError(error))
    }
  }

  const bundles: Bundling<QueueItem> = {
    keyOf: queueBundleKey,
    keepSingle: isPackageBundleKey,
    render: ({ items: bundleItems, folded, onFold, rows }) => {
      const packageId = bundleItems[0]?.packageId
      if (packageId !== null && packageId !== undefined) {
        const pkg = packagesById.get(packageId)
        if (pkg) {
          return (
            <QueuePackageGroup
              pkg={pkg}
              items={bundleItems}
              folded={folded}
              onFold={onFold}
              onEdit={(target) => openPackageEditor(target)}
              onDissolve={(target) => void handleDissolvePackage(target)}
              rows={rows}
            />
          )
        }
      }
      return (
        bundleItems[0]?.source && (
          <QueueSourceGroup source={bundleItems[0].source} items={bundleItems} folded={folded} onFold={onFold} rows={rows} />
        )
      )
    },
  }
  const act = (action: () => Promise<unknown>) => {
    setQueueError(null)
    action().catch((error: unknown) => setQueueError(describeDownloadError(error)))
  }

  return (
    <SizeOfContext value={showSizeTotals ? queueItemBytes : null}>
      <Page
        title={strings.nav.queue}
        scrollRef={scrollRef}
        onScroll={markShown}
        actions={
          actions.length > 0 &&
          actions.map(({ label, action }) => (
            <Button key={label} size="sm" onClick={() => actOnAll(action)}>
              {label}
            </Button>
          ))
        }
        viewControls={items.length > 0 && <PickerViewControls layout={layout} onChange={changeLayout} />}
        quickSettings="queue"
      >
        {items.length === 0 ? (
          <>
            {queueError && <StatusMessage tone="danger" {...queueError} />}
            <EmptyState icon={ListVideo} title={strings.queue.emptyTitle} body={strings.queue.emptyBody}>
              <WaysToAdd ways={QUEUE_WAYS} />
            </EmptyState>
          </>
        ) : (
          <div className="flex flex-col gap-3">
            <div ref={bindHead} className="flex flex-col gap-3">
              {queueError && <StatusMessage tone="danger" {...queueError} />}
              {editNotice && <StatusMessage tone={editNotice.tone} message={editNotice.message} />}
              <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
                <p className="text-fg-secondary">
                {strings.queue.count(items.length)}
                <SizeTotalLabel items={items} separated />
              </p>
                <ArrangeControls
                  arrangement={arrangement}
                  groups={LIST_GROUPS}
                  sorts={LIST_SORTS}
                  disabled={!ready}
                  onChange={(changes) => void changeArrangement(changes)}
                />
              </div>
              {arrangeError && <StatusMessage tone="danger" {...arrangeError} />}
            </div>
            <QueueLookContext value={look}>
              <div ref={bindList}>
                {virtualized ? (
                  <VirtualGroupedListBody
                    entries={virtualEntries}
                    rows={virtualRows}
                    folds={folds}
                    renderBundleHeader={({ items: bundleItems, folded, onFold }) => {
                      const packageId = bundleItems[0]?.packageId
                      const pkg = packageId !== null && packageId !== undefined ? packagesById.get(packageId) : undefined
                      if (pkg) {
                        return (
                          <QueuePackageHeader
                            pkg={pkg}
                            items={bundleItems}
                            folded={folded}
                            onFold={onFold}
                            onEdit={(target) => openPackageEditor(target)}
                            onDissolve={(target) => void handleDissolvePackage(target)}
                          />
                        )
                      }
                      return (
                        bundleItems[0]?.source && (
                          <QueueSourceHeader
                            source={bundleItems[0].source}
                            items={bundleItems}
                            folded={folded}
                            onFold={onFold}
                          />
                        )
                      )
                    }}
                    renderItem={(item) => (
                      <QueueRow
                        item={item}
                        logOpen={openLogs.has(item.id)}
                        onToggleLog={() => toggleLog(item.id)}
                        enteringPassword={enteringPasswords.has(item.id)}
                        onEnteringPasswordChange={(on) => setEnteringPassword(item.id, on)}
                      />
                    )}
                    renderTiles={
                      tiles ? (run) => <QueueTiles items={run} view={tiles} size={layout.size} rows={tileRows} /> : undefined
                    }
                    groupActions={(groupItems) =>
                      queueBatchActions(groupItems.items, {
                        act,
                        offerUndo,
                        copy,
                      })
                    }
                    stickyHeaders
                    listTop={listBox.top}
                  />
                ) : (
                  <GroupedList
                    view="queue"
                    groups={groups}
                    grouped={grouped}
                    keyOf={(item) => item.id}
                    renderItem={(item) => (
                      <QueueRow
                        item={item}
                        logOpen={openLogs.has(item.id)}
                        onToggleLog={() => toggleLog(item.id)}
                        enteringPassword={enteringPasswords.has(item.id)}
                        onEnteringPasswordChange={(on) => setEnteringPassword(item.id, on)}
                      />
                    )}
                    renderItems={
                      tiles ? (run) => <QueueTiles items={run} view={tiles} size={layout.size} rows={tileRows} /> : undefined
                    }
                    bundles={bundles}
                    groupActions={(groupItems) =>
                      queueBatchActions(groupItems.items, {
                        act,
                        offerUndo,
                        copy,
                      })
                    }
                    folds={folds}
                    stickyHeaders
                  />
                )}
              </div>
            </QueueLookContext>
          </div>
        )}
        <DetailsDock>
          {shownItem && tileRows.shown && (
            <QueueLookContext value={look}>
              <QueueRow
                key={`${shownItem.id}-${tileRows.shown.opened}`}
                item={shownItem}
                opens={tileRows.shown.opens}
                onHide={tileRows.hide}
              />
            </QueueLookContext>
          )}
        </DetailsDock>
        {renaming && (
          <RenameDialog
            key={renaming.id}
            target={queueRenameTarget(renaming)}
            previewMove={(newName) => queueRenameMove(renaming.id, newName)}
            onRename={async (newName, followRules) => {
              await renameQueueItem(renaming.id, newName, followRules)
              await Promise.all([
                queryClient.invalidateQueries({ queryKey: queryKeys.queue }),
                queryClient.invalidateQueries({ queryKey: queryKeys.history }),
              ])
            }}
            onClose={() => setRenaming(null)}
          />
        )}
        {creatingPackageFor && (
          <PackageDialog
            mode="create"
            initialBaseFolder={sharedBaseFolder(
              [creatingPackageFor.packageId === null ? creatingPackageFor.folder : null],
              presets?.defaultFolder ?? "",
            )}
            onCreated={async (created) => {
              if (creatingPackageFor.state === "stopped") {
                await moveQueueItemToPackage(creatingPackageFor, created.id)
              } else {
                await setQueuePackages([creatingPackageFor.id], created.id)
              }
            }}
            onClose={() => setCreatingPackageFor(null)}
          />
        )}
        {editingPackage && (
          <PackageDialog
            mode="edit"
            pkg={editingPackage.pkg}
            doneCount={editingPackage.doneCount}
            runningCount={editingPackage.runningCount}
            onSaved={(summary) => setEditNotice(packageEditNotice(summary))}
            onClose={() => setEditingPackage(null)}
          />
        )}
        {relinking && <RelinkDialog item={relinking} onClose={() => setRelinking(null)} />}
      </Page>
    </SizeOfContext>
  )
}

/** Where downloads stand, in the order their groups come: running first, done last. */
const QUEUE_STATUSES: readonly QueueState[] = ["running", "waiting", "stopped", "failed", "done"]

function queueFacts(item: QueueItem): SortFacts {
  const { video } = item
  return { id: item.id, addedAt: item.addedAt, title: video.title, uploader: video.uploader, site: video.siteName }
}

/** The group of where a download stands. */
function queueStatusGroup(item: QueueItem): GroupPlace {
  return { key: item.state, label: strings.queue.groups[item.state], rank: QUEUE_STATUSES.indexOf(item.state) }
}

/** What groups a download by rule, once the rules are known. */
interface Groupers {
  /** By what gave it its folder when it was added. */
  folderFromGroupOf: ((from: FolderFrom, folder: string) => GroupPlace) | null
  /** By what the rules give it now. */
  ruleGroupOf: ((destination: Destination) => GroupPlace) | null
}

/**
 * The group a download falls in: its folder, its site, or what gave it its folder when it was added (none until that's
 * known). One added before that was kept goes by what the rules say now when they still give it the same folder, else
 * under its folder as an unknown rule's.
 */
function queueGroup(
  item: QueueItem,
  group: Exclude<ListGroup, "none">,
  destination: Destination | undefined,
  { folderFromGroupOf, ruleGroupOf }: Groupers,
): GroupPlace {
  switch (group) {
    case "destination":
      return folderGroup(item.folder)
    case "site":
      return { key: item.video.site, label: item.video.siteName, rank: 0 }
    case "rule":
      if (item.packageId !== null) {
        const name = item.folderFrom?.kind === "package" ? item.folderFrom.name : strings.packages.selectedPackage("")
        return packageGroup(item.packageId, name, item.folder)
      }
      if (item.folderChosen) return chosenFolderGroup(item.folder)
      if (item.folderFrom) return folderFromGroupOf ? folderFromGroupOf(item.folderFrom, item.folder) : NO_GROUP
      if (!destination || !ruleGroupOf) return NO_GROUP
      return sameFolder(destination.folder, item.folder) ? ruleGroupOf(destination) : unknownRuleGroup(item.folder)
  }
}
