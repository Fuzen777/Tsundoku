import { useCallback, useMemo, useRef, useState } from "react"
import { Badge } from "@fuzen/ui/react"
import { useQueryClient } from "@tanstack/react-query"
import {
  Ban,
  Check,
  CircleAlert,
  CircleSlash,
  Clock,
  Cookie,
  Download,
  ExternalLink,
  Film,
  Folder,
  FolderSearch,
  History,
  Images,
  Inbox,
  KeyRound,
  Link,
  ListChecks,
  ListVideo,
  Loader2,
  Lock,
  PanelBottomClose,
  PanelBottomOpen,
  Pencil,
  RefreshCw,
  SlidersHorizontal,
  Trash2,
  X,
  type LucideIcon,
} from "lucide-react"
import {
  cancelPendingLoadMore,
  cancelPendingPrefetch,
  confirmWithUser,
  dissolvePackage,
  inspectPendingRemoteZip,
  openWebPage,
  pickFolder,
  prefetchPendingLinks,
  queryKeys,
  readPendingLinkAgain,
  renamePendingLink,
  unlockPendingLink,
  removePendingLinks,
  restoreRemovedPendingLinks,
  setPendingPostFiles,
  setPendingSharedFiles,
  setPendingCookieSource,
  setPendingFolder,
  setPendingFolders,
  setPendingPackages,
  setPendingPreset,
  setPendingRule,
  setPendingRules,
  startPendingLinkWithQuality,
  startPendingLinks,
  switchPendingMirror,
  tryNextPendingMirror,
} from "../api"
import type { Preset } from "../bindings/Preset"
import type { QualitySelection } from "../bindings/QualitySelection"
import { QualityPickerModal } from "../components/QualityPickerModal"
import { canChoosePendingQuality, partitionAskPendingLinks } from "../qualityPicker"
import { canInspectRemoteZip, isReadOnlyRemoteArchive, remoteZipFallbackMessage } from "../remoteZip"
import {
  AFTER_GROUPS,
  arrange,
  arrangeNested,
  chaptersOf,
  folderGroup,
  groupPath,
  itemsByPath,
  LIST_GROUPS,
  LIST_SORTS,
  NO_GROUP,
  type GroupPlace,
  type ItemGroup,
  type SortFacts,
} from "../arrange"
import type { CookieSource } from "../bindings/CookieSource"
import type { Destination } from "../bindings/Destination"
import type { DiscoveredCookieSource } from "../bindings/DiscoveredCookieSource"
import type { ListGroup } from "../bindings/ListGroup"
import type { Package } from "../bindings/Package"
import type { PackagesOverview } from "../bindings/PackagesOverview"
import type { PendingLink } from "../bindings/PendingLink"
import type { PreviewError } from "../bindings/PreviewError"
import type { PresetsOverview } from "../bindings/PresetsOverview"
import type { RemoteZipFallback } from "../bindings/RemoteZipFallback"
import type { RulePreset } from "../bindings/RulePreset"
import type { VideoInfo } from "../bindings/VideoInfo"
import type { Listing } from "../bindings/Listing"
import { useChapters } from "../chapters"
import { ListingPicture } from "../components/ListingPicker"
import { useCopy, useCopyLink } from "../copyLink"
import { useKeptPicker } from "../keptPickers"
import { formatCookieSourceOption, groupDiscoveredCookieSources, sameCookieSource } from "../cookieSources"
import { nounOf } from "../listingPicker"
import { ArrangeControls, GroupedList, type Bundling, type HeadingAction } from "../components/ArrangedList"
import { VirtualGroupedListBody } from "../components/VirtualGroupedList"
import { Button } from "../components/Button"
import { Card } from "../components/Card"
import { CookieSourceSwitcher } from "../components/CookieSourceSelect"
import { ContextMenu, type ContextMenuItem } from "../components/ContextMenu"
import { DestinationLine, PickedRuleWarning } from "../components/DestinationLine"
import { DetailsDock } from "../components/DetailsDock"
import { EmptyState } from "../components/EmptyState"
import { FailureFixes } from "../components/FailureFixes"
import { PageFilesPicker } from "../components/PageFilesPicker"
import { MirrorsPill } from "../components/MirrorsPill"
import { alternateMirrors, switchMirrorMenuItems } from "../mirrors"
import { PackageDialog } from "../components/PackageDialog"
import { PendingDragOverlay } from "../components/PendingDragOverlay"
import { PendingPackageGroup, PendingPackageHeader } from "../components/PackageGroup"
import { PendingBatchPanel } from "../components/PendingBatchPanel"
import { ImagesBadge } from "../components/ImagesBadge"
import { PostFilesPicker } from "../components/PostFilesPicker"
import { SavedSharedFiles } from "../components/SavedSharedFiles"
import { Checkbox, SelectInput } from "../components/Field"
import { IconButton } from "../components/IconButton"
import { ItemTile, ItemTiles, type TilePlace } from "../components/ItemTiles"
import { TileLabel } from "../components/MediaTiles"
import { Page } from "../components/Page"
import { PickerViewControls } from "../components/PickerViewControls"
import { PasswordForm } from "../components/PasswordForm"
import { PresetRuleLink } from "../components/PresetRuleLink"
import { RenameDialog } from "../components/RenameDialog"
import { AddToSkipRuleDialog } from "../components/AddToSkipRuleDialog"
import { StatusMessage } from "../components/StatusMessage"
import { WaitingForBrowser } from "../components/WaitingForBrowser"
import { classes } from "../components/styles"
import { Thumbnail } from "../components/Thumbnail"
import { CreatorThumbnail } from "../components/CreatorThumbnail"
import { pendingPicture } from "../creatorPictures"
import { cachedPreviewSource } from "../previewThumbnails"
import { knownTileShapes } from "../masonryLayout"
import { WaysToAdd, type WayToAdd } from "../components/WaysToAdd"
import { describeDownloadError, describePreviewError, fixFor, mayHoldPageFiles, needsPassword, type ErrorDescription } from "../errors"
import { useFoldedGroups } from "../foldedGroups"
import { formatCalendarDate, formatContents, formatDay, formatDuration, hostOf, isNamedAfterLink, joinDetails, linkLabel } from "../format"
import { listsPostFiles, pickedOf, pickSummary, postLeftOutMessage } from "../postFiles"
import { videoGalleryInfo } from "../multiImagePreview"
import { useHeldTicks } from "../heldTicks"
import { describeSiteWait, useTimeLeft } from "../holds"
import { useAppActions } from "../navigation"
import { moreExplainSubmenu } from "../explainRule"
import { withThisItem } from "../thisItemMenu"
import { isPackageBundleKey, packageMap, pendingBundleKey, sharedBaseFolder } from "../packages"
import { acceptsBatchRuleOrFolder, pendingBatchMenuItems, pendingDestinationMenuItems } from "../pendingBatch"
import {
  annotateDropChapters,
  collectPendingDropTargets,
  isPendingDragElement,
  packageDropTargetId,
  usePendingDrag,
} from "../pendingDrag"
import { pendingRenameTarget } from "../rename"
import {
  checkingCounts,
  nothingPickedIn,
  opensPickerOnDoubleClick,
  shownPendingLinks,
  startsFromTile,
  startsWithAll,
} from "../pendingLinks"
import {
  useAppearanceOptions,
  useBrowserCookieSources,
  useDownloadDestination,
  useDownloadDestinations,
  useFolderRules,
  useLeftOutFiles,
  useListArrangement,
  usePackages,
  usePickerLayout,
  useQueue,
  useRuleGroupOf,
  useRuleLabel,
  usePendingLinks,
  usePresets,
  useRulePresets,
  useSaveAddingOptions,
  type DestinationRequest,
} from "../queries"
import { onAControl } from "../queueItems"
import { useDeleteKey, useRenameKey } from "../shortcuts"
import { strings } from "../strings"
import { useShownRow, type ShownRow, type TileRows } from "../tileRows"
import { confirmTargetForIds, useTwoStepConfirm } from "../twoStepConfirm"
import { useMarqueeSelection } from "../marqueeSelection"
import { MarqueeOverlay } from "../components/MarqueeOverlay"
import { useContextMenu } from "../useContextMenu"
import { useOfferUndo } from "../undo"
import { SiteIcon } from "../components/SiteIcon"
import { SiteThumbnail } from "../components/SiteThumbnail"
import { DEFAULT_VIRTUALIZE_ABOVE, useVirtualGroupedList, type VirtualGroupSection } from "../virtualGroups"
import { useToggledIds } from "../virtualRows"
import { SizeTotalLabel } from "../components/SizeTotalLabel"
import { SizeOfContext, pendingLinkBytes } from "../sizeTotals"

/** The ways to add links an empty Pending offers: the ones that work on their own first. */
const PENDING_WAYS: readonly WayToAdd[] = ["watch", "shortcut", "bookmark", "sendButtons", "drop", "paste"]

/** The row's preset list's value for following Videos Start As. */
const DEFAULT_PRESET = ""

/**
 * Links waiting to be started: pasted or dropped several at once, or copied while Watch Clipboard is on, each read in
 * the background to show what it is. Copied links still being read are only counted, since they may turn out to be
 * nothing to download. Start All sends every link not downloaded before to the queue (those still being read go once
 * they're read); with links selected, Start Selected and Remove Selected act on those instead. The list is grouped and
 * sorted as its toolbar says, under Needs Attention's channels, playlists and accounts, which nothing starts: each is
 * picked from in the card above Pending. The links show as rows (List) or pictures (Masonry, Gallery), chosen in the header
 * so the choice stays in sight; grouped, the sidebar lists the groups under it as chapters, and each heading acts on its
 * whole group at once: Start, Try Again and Remove as icons after it, all its actions in its right-click menu.
 */
export function PendingView() {
  const queryClient = useQueryClient()
  const { data: allLinks = [] } = usePendingLinks()
  const [renaming, setRenaming] = useState<PendingLink | null>(null)
  const links = shownPendingLinks(allLinks)
  const checking = checkingCounts(allLinks)
  const { data: appearance } = useAppearanceOptions()
  const showSizeTotals = appearance?.showSizeTotals ?? true
  const virtualizeAbove = appearance?.virtualizeAbove ?? DEFAULT_VIRTUALIZE_ABOVE
  const virtualized = links.length > virtualizeAbove
  const [openFiles, toggleFiles] = useToggledIds()
  const adding = useSaveAddingOptions()
  const watching = adding.options?.watchClipboard ?? false
  const { data: presets } = usePresets()
  const { data: rules } = useFolderRules()
  const { data: packagesOverview } = usePackages()
  const { data: queueItems = [] } = useQueue()
  const packagesById = useMemo(() => packageMap(packagesOverview), [packagesOverview])
  const ruleLabel = useRuleLabel()
  const [chosenPresetId, setChosenPresetId] = useState<string | null>(null)
  const [selection, setSelection] = useState<ReadonlySet<number>>(new Set())
  const [creatingPackage, setCreatingPackage] = useState<{ ids: number[]; initialBaseFolder: string } | null>(null)
  const [editingPackage, setEditingPackage] = useState<Package | null>(null)
  const [skipRuleLink, setSkipRuleLink] = useState<PendingLink | null>(null)
  const [qualityQueue, setQualityQueue] = useState<{
    links: PendingLink[]
    index: number
    fallbackPresetId: string
  } | null>(null)
  const [busy, setBusy] = useState(false)
  const removeLinks = useRemoveLinks()
  const copy = useCopy()
  const [error, setError] = useState<ErrorDescription | null>(null)

  const presetId = chosenPresetId ?? presets?.defaultId ?? null
  // Links that left (started, or removed elsewhere) drop out of the selection.
  const selected = links.filter((link) => selection.has(link.id))
  const startable = links.filter(startsWithAll)
  const allSelected = links.length > 0 && selected.length === links.length

  const { arrangement, ready, change: changeArrangement, error: arrangeError } = useListArrangement("pending")
  const { group, byStatus } = arrangement
  const { layout, change: changeLayout } = usePickerLayout("pending")
  const tiles = layout.view === "list" ? null : layout.view
  const needsDestinations = group === "destination" || group === "rule" || !tiles
  const ruleGroupOf = useRuleGroupOf(group === "rule")
  // Where each read link will be saved, to group them by folder. The rows ask the same, so they share the answers.
  const readLinks = links.flatMap((link) => (link.preview ? [{ link, video: link.preview.video }] : []))
  // The preset a rule picks for each read video, the one picked for the link first. A link follows it, else the one
  // picked for them all, until it gets its own.
  const rulePresets = useRulePresets(
    readLinks.map(({ video }) => video),
    readLinks.map(({ link }) => link.ruleId),
  )
  const rulePresetOf = new Map(readLinks.map(({ link }, index) => [link.id, rulePresets[index] ?? null]))
  const followedPreset = (link: PendingLink) => rulePresetOf.get(link.id)?.presetId ?? presetId
  const resolvedPresetObj = (link: PendingLink): Preset | null => {
    const id = link.presetId ?? followedPreset(link)
    return presets?.presets.find((candidate) => candidate.id === id) ?? null
  }
  const openChooseQuality = (link: PendingLink) => {
    setError(null)
    setQualityQueue({
      links: [link],
      index: 0,
      fallbackPresetId: link.presetId ?? followedPreset(link) ?? "best-video",
    })
  }
  const destinations = useDownloadDestinations(
    readLinks.map(({ link, video }) =>
      destinationRequest(video, link.presetId ?? followedPreset(link), link.ruleId, needsDestinations),
    ),
  )
  const destinationOf = new Map(readLinks.map(({ link }, index) => [link.id, destinations[index]]))
  // Links that list several items sit in Needs Attention, above the rest however they're grouped, but the one whose
  // picker shows above the view.
  const { openPickerId } = useAppActions()
  const toPick = links.filter((link) => link.state === "needsPicking" && !link.removedBefore && link.id !== openPickerId)
  const others = links.filter((link) => link.state !== "needsPicking" || link.removedBefore)
  const grouped = group !== "none" || byStatus
  const arranged = arrangeNested(
    others,
    arrangement,
    pendingFacts,
    byStatus ? pendingStatusGroup : null,
    group === "none"
      ? null
      : (link) => pendingGroup(link, group, destinationOf.get(link.id), packagesById, ruleGroupOf, byStatus),
  )
  const attentionGroups: ItemGroup<PendingLink>[] =
    toPick.length > 0
      ? [
          {
            ...STATUS_PLACES.needsAttention,
            items: arrange(toPick, arrangement, pendingFacts, null).flatMap(({ items }) => items),
          },
        ]
      : []
  // Ungrouped, the rest gets a heading of its own under Needs Attention, so it doesn't seem to belong there.
  const groups =
    grouped || toPick.length === 0
      ? arranged
      : arranged.map((only) => ({ ...only, key: "otherLinks", label: strings.pending.otherLinks }))
  const headed = grouped || toPick.length > 0
  // Each heading's whole group, for batch heading actions.
  const wholeGroups = itemsByPath([...attentionGroups, ...groups])
  const dropTargetsByPath = collectPendingDropTargets([...attentionGroups, ...groups], rules, packagesById)
  const allDropTargets = new Map(dropTargetsByPath)
  for (const pkg of packagesById.values()) {
    allDropTargets.set(packageDropTargetId(pkg.id), { kind: "package", packageId: pkg.id, label: pkg.name })
  }

  // Going to a group unfolds any status section holding it.
  const folds = useFoldedGroups("pending")
  const { scrollRef, markShown } = useChapters({
    view: "pending",
    chapters: annotateDropChapters(
      [...chaptersOf(attentionGroups), ...(headed ? chaptersOf(groups) : [])],
      dropTargetsByPath,
    ),
    reveal: (id) => {
      const holder = groupPath("", id.split("/")[1])
      if (holder !== id && folds.collapsed.has(holder)) folds.toggle(holder)
    },
    place: virtualized ? (id) => place(id) : undefined,
  })
  const sections: VirtualGroupSection<PendingLink>[] = [
    ...(attentionGroups.length > 0 ? [{ groups: attentionGroups, grouped: true }] : []),
    ...(groups.length > 0 ? [{ groups, grouped: headed }] : []),
  ]
  const { entries: virtualEntries, rows: virtualRows, listBox, bindHead, bindList, place } = useVirtualGroupedList({
    enabled: virtualized && links.length > 0,
    scroller: scrollRef,
    sections,
    collapsed: folds.collapsed,
    keyOf: (link) => link.id,
    bundleKeyOf: pendingBundleKey,
    keepSingle: isPackageBundleKey,
    dropTargetId: (_group, path) => (dropTargetsByPath.has(path) ? path : undefined),
    bundleDropTargetId: (_bundleKey, bundleItems) => {
      const pkgId = bundleItems[0]?.packageId
      return pkgId !== null && pkgId !== undefined && packagesById.has(pkgId)
        ? packageDropTargetId(pkgId)
        : undefined
    },
    tileView: tiles,
    tileSize: layout.size,
    galleryRatio: links.every((link) => link.preview?.video.post) ? 1 : 16 / 9,
    rowEstimate: 108,
    stickyHeaders: true,
  })
  // In Masonry and Gallery, the link whose row shows in the details panel, one for the whole view.
  const tileRows = useShownRow<PendingOpening>(scrollRef)
  const shownLink = tiles && tileRows.shown ? links.find((link) => link.id === tileRows.shown?.id) : undefined
  const showsBatch = !shownLink && selected.length >= 2

  const orderedKeys = [...attentionGroups, ...groups].flatMap((group) => {
    const collect = (entry: ItemGroup<PendingLink>, prefix: string): string[] => {
      const path = `${prefix}/${entry.key}`
      if (folds.isFolded(path)) return []
      return entry.subgroups
        ? entry.subgroups.flatMap((sub) => collect(sub, path))
        : entry.items.map((link) => String(link.id))
    }
    return collect(group, "")
  })

  const { bindContainer, bindOverlay, handleToggle } = useMarqueeSelection({
    enabled: links.length > 0,
    scrollRef,
    orderedKeys,
    isSelected: (key) => selection.has(Number(key)),
    ignorePointerDown: isPendingDragElement,
    onCommit: (keys, on) => {
      setSelection((current) => {
        const next = new Set(current)
        for (const key of keys) {
          const id = Number(key)
          if (on) next.add(id)
          else next.delete(id)
        }
        return next
      })
    },
  })

  const { bindDragContainer, dragOverlayRef, activeDrag } = usePendingDrag({
    enabled: links.length > 0 && !busy,
    scrollRef,
    links,
    selection,
    dropTargets: allDropTargets,
    destinationOf,
    rules,
    onDrop: (_target, _dragged, plan) => {
      void run(async () => {
        if (plan.clearFolderIds.length > 0) await setPendingFolders(plan.clearFolderIds, null)
        if (plan.clearPackageIds.length > 0) await setPendingPackages(plan.clearPackageIds, null)
        if (plan.setRule) await setPendingRules(plan.setRule.ids, plan.setRule.ruleId)
        if (plan.setFolder) await setPendingFolders(plan.setFolder.ids, plan.setFolder.folder)
        if (plan.setPackage) await setPendingPackages(plan.setPackage.ids, plan.setPackage.packageId)
      })
    },
  })

  async function run(action: () => Promise<void>) {
    setBusy(true)
    setError(null)
    try {
      await action()
    } catch (caught) {
      setError(describeDownloadError(caught))
    } finally {
      setBusy(false)
    }
  }

  async function start(toStart: PendingLink[]) {
    if (!presetId || toStart.length === 0) return
    const { direct, ask } = partitionAskPendingLinks(toStart, resolvedPresetObj)
    const replacing = direct.filter((link) => replacesFile(link, followedPreset(link), presets)).length
    if (
      replacing > 0 &&
      !(await confirmWithUser({
        title: strings.pending.overwriteTitle,
        message: strings.pending.overwriteMessage(replacing),
        confirmLabel: strings.pending.overwriteConfirm,
        cancelLabel: strings.dialogs.cancel,
      }))
    ) {
      return
    }
    if (direct.length > 0) {
      await run(async () => {
        await startPendingLinks(
          direct.map((link) => link.id),
          presetId,
        )
        // Links that start once they're read stay, unticked.
        setSelection(new Set())
      })
    } else if (ask.length > 0) {
      setSelection(new Set())
    }
    if (ask.length > 0) {
      setQualityQueue({ links: ask, index: 0, fallbackPresetId: presetId })
    }
  }

  function openNewPackageDialog(targetLinks: readonly PendingLink[]) {
    const folders = targetLinks.map((link) => {
      if (link.folder) return link.folder
      if (link.packageId !== null) return packagesById.get(link.packageId)?.folder ?? null
      return destinationOf.get(link.id)?.folder ?? null
    })
    setCreatingPackage({
      ids: targetLinks.map((link) => link.id),
      initialBaseFolder: sharedBaseFolder(folders, presets?.defaultFolder ?? ""),
    })
  }

  async function handleDissolvePackage(pkg: Package) {
    const stoppedCount = queueItems.filter((item) => item.packageId === pkg.id && item.state === "stopped").length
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
    await run(() => dissolvePackage(pkg.id))
  }

  /** Builds the shared batch menu for a group heading or multi-selected links. */
  function buildBatchMenu(targetLinks: readonly PendingLink[]): HeadingAction[] {
    return pendingBatchMenuItems({
      links: targetLinks,
      rules,
      ruleLabel,
      packages: packagesOverview,
      disabled: busy,
      canStart: Boolean(presetId),
      onStart: (these) => void start(these),
      onDownloadAgain: (these) => void start(these),
      onPrefetch: (ids, forceRefresh) => void run(() => prefetchPendingLinks(ids, forceRefresh).then(() => undefined)),
      onCancelPrefetch: (ids) => void run(() => cancelPendingPrefetch(ids)),
      onTryAgain: (ids) => void run(() => Promise.all(ids.map(readPendingLinkAgain)).then(() => undefined)),
      onChooseRule: (ids, ruleId) => void run(() => setPendingRules(ids, ruleId)),
      onChooseFolder: (ids, defaultPath) => {
        void (async () => {
          try {
            const folder = await pickFolder(strings.pending.batch.chooseFolderTitle(ids.length), defaultPath)
            if (folder) await run(() => setPendingFolders(ids, folder))
          } catch (caught) {
            setError(describeDownloadError(caught))
          }
        })()
      },
      onResetFolder: (ids) => void run(() => setPendingFolders(ids, null)),
      onSelectPackage: (ids, packageId) => void run(() => setPendingPackages(ids, packageId).then(() => undefined)),
      onNewPackage: (pkgLinks) => openNewPackageDialog(pkgLinks),
      onCopyLinks: (these) => copy(these.map(pageOf).join("\n"), strings.copyLinks(these.length)),
      // As Remove Selected: Undo brings them back.
      onRemove: (ids) => void run(() => removeLinks(ids)),
    })
  }

  /** A group heading's actions, on the links of its whole group each fits: its right-click menu, the obvious ones also
   * icons after it. */
  function groupActions(group: ItemGroup<PendingLink>, path: string): HeadingAction[] {
    return buildBatchMenu(wholeGroups.get(path) ?? group.items)
  }

  const batchContextMenu =
    selected.length >= 2
      ? {
          label: strings.pending.batch.menu(selected.length),
          items: () => buildBatchMenu(selected),
        }
      : null

  /** A group heading's box: ticks or unticks every link in the group. */
  function selectAllOf(groupLinks: readonly PendingLink[], on: boolean) {
    setSelection((current) => {
      const next = new Set(current)
      for (const link of groupLinks) {
        if (on) next.add(link.id)
        else next.delete(link.id)
      }
      return next
    })
  }

  function toggle(id: number, on: boolean) {
    handleToggle(String(id), on)
  }

  const watchSwitch = (
    <span data-tooltip={strings.pending.watchClipboardHint} className="mr-2 text-fg-secondary">
      <Checkbox
        label={strings.pending.watchClipboard}
        checked={watching}
        disabled={!adding.options}
        onChange={(checked) => void adding.save({ watchClipboard: checked })}
      />
    </span>
  )

  const removeSelectedRef = useRef<HTMLButtonElement>(null)
  const selectedIds = selected.map((link) => link.id)
  const removeSelectedConfirm = useTwoStepConfirm({
    targetKey: confirmTargetForIds(selectedIds),
    enabled: selected.length > 0 && !busy,
    containerRef: removeSelectedRef,
  })
  // The removed links stay in the selection, out of sight, so Undo brings them back ticked.
  const removeSelected = () => void run(() => removeLinks(selectedIds))
  const triggerRemoveSelected = () => removeSelectedConfirm.trigger(removeSelected)
  // Delete outside a text field arms Remove Selected on first press and removes on the second.
  useDeleteKey(selected.length > 0 && !busy ? triggerRemoveSelected : null)
  useRenameKey(shownLink?.id ?? null, selectedIds, (id) => {
    const link = links.find((candidate) => candidate.id === id)
    if (link && pendingRenameTarget(link)) setRenaming(link)
  })
  const confirmRemoveSelectedLabel = strings.pending.confirmRemove(selected.length)

  const buttons =
    selected.length > 0 ? (
      <>
        <Button
          ref={removeSelectedRef}
          size="sm"
          variant={removeSelectedConfirm.armed ? "dangerTint" : "ghost"}
          disabled={busy}
          data-tooltip={removeSelectedConfirm.armed ? confirmRemoveSelectedLabel : strings.pending.removeSelected}
          data-tooltip-keys={strings.shortcuts.delete}
          onClick={triggerRemoveSelected}
        >
          {removeSelectedConfirm.armed ? confirmRemoveSelectedLabel : strings.pending.removeSelected}
        </Button>
        <Button size="sm" variant="primary" loading={busy} disabled={!presetId} onClick={() => void start(selected)}>
          {strings.pending.startSelected}
        </Button>
      </>
    ) : (
      links.length > 0 && (
        <Button
          size="sm"
          variant="primary"
          loading={busy}
          disabled={!presetId || startable.length === 0}
          onClick={() => void start(startable)}
        >
          {strings.pending.startAll}
        </Button>
      )
    )


  const setListRef = useCallback(
    (node: HTMLDivElement | null) => {
      bindContainer(node)
      bindDragContainer(node)
      bindList(node)
    },
    [bindContainer, bindDragContainer, bindList],
  )

  const pendingRow = (link: PendingLink, shownFor?: { shown: ShownRow<PendingOpening>; hide: () => void }) => (
    <PendingRow
      key={shownFor?.shown.opened}
      link={link}
      presets={presets}
      packages={packagesOverview}
      allPresetId={followedPreset(link)}
      batchPresetId={presetId}
      rulePreset={rulePresetOf.get(link.id) ?? null}
      destination={destinationOf.get(link.id)}
      destinationResolved={needsDestinations}
      folderInHeading={group === "destination"}
      selected={selection.has(link.id)}
      batchMenu={!shownFor && selection.has(link.id) ? batchContextMenu : null}
      onSelect={(on) => toggle(link.id, on)}
      onStart={() => void start([link])}
      onChooseQuality={canChoosePendingQuality(link) && !busy ? () => openChooseQuality(link) : null}
      onRename={() => setRenaming(link)}
      onNewPackage={() => openNewPackageDialog([link])}
      onAddToSkipRule={() => setSkipRuleLink(link)}
      busy={busy}
      filesOpen={shownFor ? undefined : openFiles.has(link.id)}
      onToggleFiles={shownFor ? undefined : () => toggleFiles(link.id)}
      opens={shownFor?.shown.opens}
      onHide={shownFor?.hide}
    />
  )

  const renderTilesRun = (run: readonly PendingLink[]) => (
    <PendingTiles
      links={run}
      view={tiles!}
      size={layout.size}
      rows={tileRows}
      packages={packagesOverview}
      onRename={setRenaming}
      onNewPackage={(link) => openNewPackageDialog([link])}
      onAddToSkipRule={setSkipRuleLink}
      tileOf={(link) => ({
        byStatus,
        selected: selection.has(link.id),
        anySelected: selected.length > 0,
        busy,
        batchMenu: selection.has(link.id) ? batchContextMenu : null,
        onSelect: (on) => toggle(link.id, on),
        onStart: startsFromTile(link) && presetId && !busy ? () => void start([link]) : null,
        onChooseQuality: canChoosePendingQuality(link) && !busy ? () => openChooseQuality(link) : null,
      })}
    />
  )

  const pendingBundle: Bundling<PendingLink> = {
    keyOf: pendingBundleKey,
    keepSingle: isPackageBundleKey,
    render: ({ items: bundleItems, folded, onFold, rows }) => {
      const pkgId = bundleItems[0]?.packageId
      const pkg = pkgId !== null && pkgId !== undefined ? packagesById.get(pkgId) : undefined
      if (!pkg) return rows
      return (
        <PendingPackageGroup
          pkg={pkg}
          items={bundleItems}
          folded={folded}
          onFold={onFold}
          selection={{ isSelected: (link) => selection.has(link.id), onSelect: selectAllOf }}
          busy={busy}
          canStart={Boolean(presetId)}
          onStartItems={(these) => void start(these)}
          onTryAgainItems={(ids) => void run(() => Promise.all(ids.map(readPendingLinkAgain)).then(() => undefined))}
          onRemoveItems={(ids) => void run(() => removeLinks(ids))}
          onEdit={(target) => setEditingPackage(target)}
          onDissolve={(target) => void handleDissolvePackage(target)}
          dropId={packageDropTargetId(pkg.id)}
          rows={rows}
        />
      )
    },
  }

  return (
    <SizeOfContext value={showSizeTotals ? pendingLinkBytes : null}>
      <Page
        title={strings.nav.pending}
        actions={
          <>
            {watchSwitch}
            {buttons}
          </>
        }
        viewControls={links.length > 0 && <PickerViewControls layout={layout} onChange={changeLayout} />}
        quickSettings="pending"
        scrollRef={scrollRef}
        onScroll={markShown}
      >
        {links.length === 0 ? (
          <>
            {adding.error && <StatusMessage tone="danger" {...adding.error} />}
            {[
              checking.copied > 0 && strings.pending.checkingCopied(checking.copied),
              checking.fromFiles > 0 && strings.pending.checkingFiles(checking.fromFiles),
              checking.fromPages > 0 && strings.pending.checkingPages(checking.fromPages),
            ].map(
              (line) =>
                line && (
                  <p key={line} className="mb-3 flex items-center gap-1.5 text-fg-secondary">
                    <Loader2 size={14} className="shrink-0 animate-spin" />
                    {line}
                  </p>
                ),
            )}
            <EmptyState icon={Inbox} title={strings.pending.emptyTitle} body={strings.pending.emptyBody}>
              <WaysToAdd ways={PENDING_WAYS} />
            </EmptyState>
          </>
        ) : (
          <div className="flex flex-col gap-3">
            <div ref={bindHead} className="flex flex-col gap-3">
              {adding.error && <StatusMessage tone="danger" {...adding.error} />}
              {[
                checking.copied > 0 && strings.pending.checkingCopied(checking.copied),
                checking.fromFiles > 0 && strings.pending.checkingFiles(checking.fromFiles),
                checking.fromPages > 0 && strings.pending.checkingPages(checking.fromPages),
              ].map(
                (line) =>
                  line && (
                    <p key={line} className="flex items-center gap-1.5 text-fg-secondary">
                      <Loader2 size={14} className="shrink-0 animate-spin" />
                      {line}
                    </p>
                  ),
              )}
              <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
                <label className="flex items-center gap-2 text-fg-secondary">
                  <input
                    type="checkbox"
                    className="size-4 accent-accent"
                    aria-label={strings.pending.selectAll}
                    data-tooltip={strings.pending.selectAll}
                    checked={allSelected}
                    onChange={(event) => setSelection(new Set(event.target.checked ? links.map((link) => link.id) : []))}
                  />
                  {strings.pending.count(links.length)}
                  <SizeTotalLabel items={links} separated />
                </label>
                <ArrangeControls
                  arrangement={arrangement}
                  groups={LIST_GROUPS}
                  sorts={LIST_SORTS}
                  disabled={!ready}
                  onChange={(changes) => void changeArrangement(changes)}
                />
                <label
                  className="ml-auto flex items-center gap-2 text-fg-secondary"
                  data-tooltip={strings.pending.videosStartAsHint}
                >
                  {strings.pending.videosStartAs}
                  <SelectInput
                    value={presetId ?? ""}
                    disabled={!presets}
                    onChange={(event) => setChosenPresetId(event.target.value)}
                  >
                    {presets?.presets.map((preset) => (
                      <option key={preset.id} value={preset.id}>
                        {preset.name}
                      </option>
                    ))}
                  </SelectInput>
                </label>
              </div>
              {arrangeError && <StatusMessage tone="danger" {...arrangeError} />}
              {error && <StatusMessage tone="danger" {...error} />}
            </div>
            <div ref={setListRef} className="flex flex-col gap-3">
              {virtualized ? (
                <VirtualGroupedListBody
                  entries={virtualEntries}
                  rows={virtualRows}
                  folds={folds}
                  selection={{ isSelected: (link) => selection.has(link.id), onSelect: selectAllOf }}
                  dropTargetId={(_group, path) => (dropTargetsByPath.has(path) ? path : undefined)}
                  groupActions={groupActions}
                  renderBundleHeader={({ items: bundleItems, folded, onFold }) => {
                    const pkgId = bundleItems[0]?.packageId
                    const pkg = pkgId !== null && pkgId !== undefined ? packagesById.get(pkgId) : undefined
                    if (!pkg) return null
                    return (
                      <PendingPackageHeader
                        pkg={pkg}
                        items={bundleItems}
                        folded={folded}
                        onFold={onFold}
                        selection={{ isSelected: (link) => selection.has(link.id), onSelect: selectAllOf }}
                        busy={busy}
                        canStart={Boolean(presetId)}
                        onStartItems={(these) => void start(these)}
                        onTryAgainItems={(ids) =>
                          void run(() => Promise.all(ids.map(readPendingLinkAgain)).then(() => undefined))
                        }
                        onRemoveItems={(ids) => void run(() => removeLinks(ids))}
                        onEdit={(target) => setEditingPackage(target)}
                        onDissolve={(target) => void handleDissolvePackage(target)}
                      />
                    )
                  }}
                  renderItem={(link) => pendingRow(link)}
                  renderTiles={tiles ? renderTilesRun : undefined}
                  stickyHeaders
                  listTop={listBox.top}
                />
              ) : (
                sections.map(
                  (section, index) =>
                    section.groups.length > 0 && (
                      <GroupedList
                        key={index}
                        view="pending"
                        listKey={index === 0 && attentionGroups.length > 0 ? "pending:attention" : "pending"}
                        groups={section.groups}
                        grouped={section.grouped}
                        keyOf={(link) => link.id}
                        selection={{ isSelected: (link) => selection.has(link.id), onSelect: selectAllOf }}
                        dropTargetId={(_group, path) => (dropTargetsByPath.has(path) ? path : undefined)}
                        groupActions={groupActions}
                        bundles={pendingBundle}
                        renderItem={(link) => pendingRow(link)}
                        renderItems={tiles ? renderTilesRun : undefined}
                        folds={folds}
                        stickyHeaders
                      />
                    ),
                )
              )}
            </div>
            <MarqueeOverlay boxRef={bindOverlay} />
            <PendingDragOverlay overlayRef={dragOverlayRef} active={activeDrag} />
          </div>
        )}
        <DetailsDock>
          {shownLink && tileRows.shown ? (
            pendingRow(shownLink, { shown: tileRows.shown, hide: tileRows.hide })
          ) : showsBatch ? (
            <PendingBatchPanel
              selected={selected}
              presets={presets}
              busy={busy}
              onClearSelection={() => setSelection(new Set())}
              onNewPackage={(targetLinks) => openNewPackageDialog(targetLinks)}
            />
          ) : null}
        </DetailsDock>
        {renaming && (
          <RenameDialog
            key={renaming.id}
            target={pendingRenameTarget(renaming)!}
            onRename={async (newName) => {
              await renamePendingLink(renaming.id, newName)
              await queryClient.invalidateQueries({ queryKey: queryKeys.pending })
            }}
            onClose={() => setRenaming(null)}
          />
        )}
        {creatingPackage && (
          <PackageDialog
            mode="create"
            initialBaseFolder={creatingPackage.initialBaseFolder}
            onCreated={async (created) => {
              await setPendingPackages(creatingPackage.ids, created.id)
            }}
            onClose={() => setCreatingPackage(null)}
          />
        )}
        {editingPackage && (
          <PackageDialog
            mode="edit"
            pkg={editingPackage}
            doneCount={
              queueItems.filter((item) => item.packageId === editingPackage.id && item.state === "done").length
            }
            runningCount={
              queueItems.filter((item) => item.packageId === editingPackage.id && item.state === "running").length
            }
            onSaved={() => {}}
            onClose={() => setEditingPackage(null)}
          />
        )}
        {skipRuleLink && (
          <AddToSkipRuleDialog
            key={skipRuleLink.id}
            link={skipRuleLink}
            allPendingLinks={links}
            onRemoveLinks={removeLinks}
            onClose={() => setSkipRuleLink(null)}
          />
        )}
        {qualityQueue && qualityQueue.links[qualityQueue.index]?.preview?.video && (
          <QualityPickerModal
            video={qualityQueue.links[qualityQueue.index].preview!.video}
            basePreset={resolvedPresetObj(qualityQueue.links[qualityQueue.index])}
            cookieSource={qualityQueue.links[qualityQueue.index].cookieSource}
            ruleId={qualityQueue.links[qualityQueue.index].ruleId}
            isOverwrite={Boolean(qualityQueue.links[qualityQueue.index].preview?.lastDownload)}
            batchProgress={{ current: qualityQueue.index + 1, total: qualityQueue.links.length }}
            onSkip={
              qualityQueue.links.length > 1
                ? () =>
                    setQualityQueue((current) =>
                      current && current.index + 1 < current.links.length
                        ? { ...current, index: current.index + 1 }
                        : null,
                    )
                : undefined
            }
            onConfirm={async (selection: QualitySelection) => {
              const currentLink = qualityQueue.links[qualityQueue.index]
              const last = currentLink.preview?.lastDownload
              if (
                last &&
                last.preset === selection.summary &&
                !(await confirmWithUser({
                  title: strings.pending.overwriteTitle,
                  message: strings.pending.overwriteMessage(1),
                  confirmLabel: strings.pending.overwriteConfirm,
                  cancelLabel: strings.dialogs.cancel,
                }))
              ) {
                return
              }
              const baseId = currentLink.presetId ?? followedPreset(currentLink) ?? qualityQueue.fallbackPresetId
              await startPendingLinkWithQuality(currentLink.id, baseId, selection)
              setQualityQueue((current) =>
                current && current.index + 1 < current.links.length
                  ? { ...current, index: current.index + 1 }
                  : null,
              )
            }}
            onConfirmFallback={async () => {
              const currentLink = qualityQueue.links[qualityQueue.index]
              await startPendingLinks([currentLink.id], "best-video")
              setQualityQueue((current) =>
                current && current.index + 1 < current.links.length
                  ? { ...current, index: current.index + 1 }
                  : null,
              )
            }}
            onClose={() => setQualityQueue(null)}
          />
        )}
      </Page>
    </SizeOfContext>
  )
}

interface PendingRowProps {
  link: PendingLink
  presets: PresetsOverview | undefined
  packages: PackagesOverview | undefined
  /** The preset a link follows until it gets its own: the one a rule picks, else the one picked for them all. */
  allPresetId: string | null
  /** The preset a rule picks for the link, and which rule. */
  rulePreset: RulePreset | null
  /** Pre-resolved destination from Pending's batched lookup. */
  destination?: Destination
  destinationResolved?: boolean
  /** Videos Start As: a row whose preset is that one shows Default. */
  batchPresetId: string | null
  /** Grouped by folder: the heading shows the folder, so the row shows only what picked it. */
  folderInHeading: boolean
  selected: boolean
  batchMenu: { label: string; items: () => ContextMenuItem[] } | null
  onSelect: (selected: boolean) => void
  onStart: () => void
  onChooseQuality?: (() => void) | null
  onRename: () => void
  onNewPackage: () => void
  onAddToSkipRule: () => void
  busy: boolean
  filesOpen?: boolean
  onToggleFiles?: () => void
  /** Shown for a picture: what it opens with (its files, or its password field). */
  opens?: PendingOpening
  /** Shown for a picture: hides the row again, with a button of its own. */
  onHide?: () => void
}

/** What a link's row opens with, when it's shown for a picture in Masonry or Gallery: its files to pick, or the field
 * for its password. */
type PendingOpening = "files" | "password" | null

function PendingRow({
  link,
  presets,
  packages,
  allPresetId,
  rulePreset,
  destination,
  destinationResolved = false,
  batchPresetId,
  folderInHeading,
  selected,
  batchMenu,
  onSelect,
  onStart,
  onChooseQuality = null,
  onRename,
  onNewPackage,
  onAddToSkipRule,
  busy,
  filesOpen,
  onToggleFiles,
  opens = null,
  onHide,
}: PendingRowProps) {
  const linkPackage = link.packageId !== null ? (packageMap(packages).get(link.packageId) ?? null) : null
  const [lookingForFiles, setLookingForFiles] = useState(false)
  const [actionError, setActionError] = useState<ErrorDescription | null>(null)
  const [inspectingZip, setInspectingZip] = useState(false)
  const [zipFallback, setZipFallback] = useState<RemoteZipFallback | null>(null)
  const { data: cookieSources = [] } = useBrowserCookieSources()
  const removeLinks = useRemoveLinks()
  const copyLink = useCopyLink()
  const { pickFromPending, previewImages, explainRule } = useAppActions()
  const { data: rules } = useFolderRules()
  const ruleLabel = useRuleLabel()
  const listed = useListed(link)
  const preview = link.preview
  const video = preview?.video ?? null
  const gallery = video ? videoGalleryInfo(video) : null
  const openGallery =
    gallery && video
      ? () =>
          previewImages({
            title,
            subtitle: joinDetails([video.uploader, video.siteName]),
            url: pageOf(link),
            images: gallery.images,
            fanboxUrl: gallery.fanboxOnDemand ? pageOf(link) : null,
            cacheOnDisk: true,
          })
      : undefined
  // The post's own picture, else its creator's, as long as it can't be read or has none of its own.
  const picture = pendingPicture(link)
  const thumbnail = picture?.kind === "thumbnail" ? cachedPreviewSource(picture.url) : null
  const presetId = link.presetId ?? allPresetId
  // Videos Start As's preset shows as Default, unless a rule picks the link's preset, which the rule's link says.
  const showsDefault = presetId !== null && presetId === batchPresetId && !rulePreset
  const batchPresetName = presets?.presets.find((preset) => preset.id === batchPresetId)?.name
  const [localShowsFiles, setLocalShowsFiles] = useState(opens === "files")
  const showsFiles = filesOpen ?? localShowsFiles
  const toggleShownFiles = onToggleFiles ?? (() => setLocalShowsFiles((shown) => !shown))
  const sharedFiles = video?.sharedFiles ?? []
  const readOnlyArchive = isReadOnlyRemoteArchive(video)
  const picksFiles = picksFilesOf(link)
  const showInspectRemoteZip =
    link.state === "ready" &&
    !preview?.inQueue &&
    !link.startWhenRead &&
    canInspectRemoteZip(video) &&
    (zipFallback === null || zipFallback === "network")
  const inspectZip = () => {
    setActionError(null)
    setZipFallback(null)
    setInspectingZip(true)
    inspectPendingRemoteZip(link.id)
      .then((outcome) => {
        if (outcome.kind === "inspected") {
          if (!showsFiles) toggleShownFiles()
        } else {
          setZipFallback(outcome.reason)
        }
      })
      .catch((error: unknown) => setActionError(describeDownloadError(error)))
      .finally(() => setInspectingZip(false))
  }
  const nothingPicked = video !== null && nothingPickedIn(video)
  const hold =
    link.state === "waiting" || link.prefetchState === "queued" || link.loadMoreState === "queued" ? link.hold : null
  const holdTimeLeft = useTimeLeft(hold?.until ?? null)
  const menu = useContextMenu()

  const act = (action: () => Promise<void>) => {
    setActionError(null)
    action().catch((error: unknown) => setActionError(describeDownloadError(error)))
  }

  const title = listed?.listing.title ?? video?.title ?? linkLabel(link.link)
  const canStart =
    link.state !== "needsPicking" &&
    link.state !== "failed" &&
    link.state !== "needsPassword" &&
    !preview?.inQueue &&
    !link.startWhenRead &&
    !busy &&
    Boolean(presetId) &&
    !nothingPicked
  const renameTarget = pendingRenameTarget(link)
  const rowMenuItems = (): ContextMenuItem[] => [
    ...(link.state === "needsPicking"
      ? [{ label: strings.pending.pick, icon: ListChecks, onSelect: () => pickFromPending(link.id, link.link, link.cookieSource) }]
      : []),
    ...singlePendingPrefetchMenu(link, act),
    ...(openGallery ? [{ label: strings.imageGallery.previewImages, icon: Images, onSelect: openGallery }] : []),
    ...(link.state === "failed"
      ? [{ label: strings.pending.tryAgain, icon: RefreshCw, onSelect: () => act(() => readPendingLinkAgain(link.id)) }]
      : []),
    ...(canStart
      ? [
          {
            label: preview?.lastDownload ? strings.pending.downloadAgain : strings.pending.start,
            icon: Download,
            onSelect: onStart,
          },
        ]
      : []),
    ...(onChooseQuality
      ? [
          {
            label: strings.qualityPicker.chooseQuality,
            icon: SlidersHorizontal,
            onSelect: onChooseQuality,
          },
        ]
      : []),
    ...(picksFiles
      ? [
          {
            label: showsFiles
              ? strings.postFiles.hideFiles
              : readOnlyArchive
                ? strings.remoteZip.showFiles
                : strings.postFiles.pickFiles,
            icon: ListChecks,
            onSelect: toggleShownFiles,
          },
        ]
      : []),
    ...(showInspectRemoteZip
      ? [
          {
            label: strings.remoteZip.inspectContents,
            icon: FolderSearch,
            onSelect: inspectZip,
          },
        ]
      : []),
    ...(renameTarget
      ? [
          {
            label: renameTarget.kind === "file" ? strings.rename.renameFile : strings.rename.renameFolder,
            icon: Pencil,
            onSelect: onRename,
          },
        ]
      : []),
    ...singlePendingDestinationMenu(link, rules, ruleLabel, packages, onNewPackage, busy, act),
    ...singlePendingCookiesMenu(link, cookieSources, act),
    ...(link.state !== "needsPicking"
      ? switchMirrorMenuItems({
          mirrors: link.mirrors,
          activeUrl: pageOf(link),
          activeHostName: video?.siteName,
          onSwitch: (url) => act(() => switchPendingMirror(link.id, url)),
        })
      : []),
    { label: strings.openLink, icon: ExternalLink, onSelect: () => act(() => openWebPage(pageOf(link))) },
    { label: strings.copyLink.label, icon: Link, onSelect: () => copyLink(pageOf(link)) },
    { label: strings.pending.skipRule.menuLabel, icon: Ban, onSelect: onAddToSkipRule },
    moreExplainSubmenu(explainRule, { kind: "pending", id: link.id }),
    { label: strings.pending.remove, icon: Trash2, danger: true, onSelect: () => act(() => removeLinks([link.id])) },
  ]

  const opensPicker = opensPickerOnDoubleClick(link)

  return (
    <>
      <Card
        data-select-key={onHide ? undefined : String(link.id)}
        data-pending-drag-id={onHide || !acceptsBatchRuleOrFolder(link) ? undefined : String(link.id)}
        // A click focuses it, for F2, though Tab goes past it.
        tabIndex={openGallery ? 0 : -1}
        className={classes(
          "flex items-start gap-3 p-3",
          openGallery ? "focus-visible:outline-2 focus-visible:outline-accent" : "outline-none",
        )}
        onContextMenu={menu.onContextMenu}
        onKeyDown={(event) => {
          if (openGallery && event.key === " " && !event.altKey && !event.ctrlKey && !event.metaKey && !onAControl(event.target)) {
            event.preventDefault()
            openGallery()
            return
          }
          menu.openFromKey(event)
        }}
        onDoubleClick={(event) => {
          if (opensPicker && !onAControl(event.target)) pickFromPending(link.id, link.link, link.cookieSource)
        }}
        // Its double-click opens the picker rather than selecting a word of its title.
        onMouseDown={(event) => {
          if (opensPicker && event.detail > 1 && !onAControl(event.target)) event.preventDefault()
        }}
      >
        <input
          type="checkbox"
          className="mt-1 size-4 shrink-0 accent-accent"
          aria-label={strings.pending.select}
          data-tooltip={strings.pending.select}
          checked={selected}
          onChange={(event) => onSelect(event.target.checked)}
        />
        {listed ? (
          <div className="flex aspect-video w-24 shrink-0 items-center justify-center">
            <ListingPicture listing={listed.listing} size="row" cacheOnDisk={Boolean(link.savedListing)} />
          </div>
        ) : picture?.kind === "creator" ? (
          <CreatorThumbnail url={picture.url} className="w-24" />
        ) : !picture ? (
          // Nothing of its own nor of its creator's: its site's icon.
          <SiteThumbnail page={video?.url ?? link.link} site={video?.siteName ?? hostOf(link.link)} className="w-24" />
        ) : (
          <Thumbnail
            key={picture.url}
            url={thumbnail?.url ?? picture.url}
            fallbackUrl={thumbnail?.fallbackUrl}
            className="w-24"
          />
        )}
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <div className="flex min-w-0 items-center gap-2">
            <p className="min-w-0 truncate font-medium" data-tooltip={listed ? link.link : (video?.title ?? link.link)}>
              {listed?.listing.title ?? video?.title ?? linkLabel(link.link)}
            </p>
            {(link.cookieSource !== null || (link.state === "failed" && link.error?.kind === "signInRequired")) && (
              <CookieSourceSwitcher
                compact
                value={link.cookieSource}
                cookieSources={cookieSources}
                onChange={(next) =>
                  act(async () => {
                    await setPendingCookieSource(link.id, next)
                    if (link.state === "failed") {
                      await readPendingLinkAgain(link.id)
                    }
                  })
                }
              />
            )}
            {link.state === "failed" && link.error?.kind === "browserClosed" && (
              <Badge tone="warning">{strings.waitingForBrowser.badge(link.error.browser)}</Badge>
            )}
          </div>
          {listed ? (
            <p className="truncate text-xs text-fg-secondary tabular-nums">{listed.details}</p>
          ) : video ? (
            <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
              <p className="min-w-0 truncate text-xs text-fg-secondary tabular-nums">
                {joinDetails([
                  video.uploader,
                  !isNamedAfterLink(video) && video.siteName,
                  video.durationSeconds !== null && formatDuration(video.durationSeconds),
                  video.uploadDate && formatCalendarDate(video.uploadDate),
                  pickSummary(video) ??
                    formatContents(video) ??
                    (video.bestHeight === null ? strings.preview.audioOnly : strings.preview.quality(video.bestHeight)),
                ])}
              </p>
              <MirrorsPill
                mirrors={link.mirrors}
                activeUrl={pageOf(link)}
                activeHostName={video.siteName}
                onSwitch={(url) => act(() => switchPendingMirror(link.id, url))}
              />
            </div>
          ) : (
            <>
              {link.creator?.name && <p className="truncate text-xs text-fg-secondary">{link.creator.name}</p>}
              <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                <ReadingStatus link={link} />
                {link.state !== "needsPicking" && (
                  <MirrorsPill
                    mirrors={link.mirrors}
                    activeUrl={pageOf(link)}
                    onSwitch={(url) => act(() => switchPendingMirror(link.id, url))}
                  />
                )}
              </div>
            </>
          )}
          {hold && <StatusMessage tone="neutral" message={describeSiteWait(hold)} detail={holdTimeLeft ?? undefined} />}
          {video && !preview?.inQueue && (
            <PendingDestination
              folderInHeading={folderInHeading}
              video={video}
              presetId={presetId}
              chosenFolder={link.folder}
              onChoose={(folder) => act(() => setPendingFolder(link.id, folder))}
              packageInfo={linkPackage}
              packages={packages}
              onChoosePackage={(pkgId) => act(() => setPendingPackages([link.id], pkgId).then(() => undefined))}
              onNewPackage={onNewPackage}
              chosenRuleId={link.ruleId}
              onChooseRule={(ruleId) => act(() => setPendingRule(link.id, ruleId))}
              resolved={destinationResolved}
              provided={destination}
            />
          )}
          {!video && link.state !== "needsPicking" && (link.folder || link.ruleId || linkPackage) && (
            <UnreadDestination
              folder={link.folder}
              packageInfo={linkPackage}
              ruleId={link.ruleId}
              folderInHeading={folderInHeading}
            />
          )}
          {preview?.lastDownload && (
            <StatusMessage
              tone="warning"
              message={strings.preview.alreadyDownloaded(
                formatDay(preview.lastDownload.downloadedAt),
                preview.lastDownload.preset,
              )}
            />
          )}
          {preview?.inQueue && <StatusMessage tone="neutral" message={strings.pending.inQueue} />}
          {link.removedBefore && <StatusMessage tone="neutral" message={strings.pending.removedBeforeLabel} />}
          {video && picksFiles && showsFiles && (
            <div data-pending-drag-ignore>
              {sharedFiles.length > 0 ? (
                <SavedSharedFiles
                  video={video}
                  downloadedBefore={!!preview?.lastDownload}
                  save={(picked) => setPendingSharedFiles(link.id, [...picked])}
                  onError={(error) => setActionError(describeDownloadError(error))}
                />
              ) : (
                <PendingPostFiles
                  video={video}
                  downloadedBefore={!!preview?.lastDownload}
                  save={(picked) => setPendingPostFiles(link.id, [...picked])}
                  onError={(error) => setActionError(describeDownloadError(error))}
                />
              )}
            </div>
          )}
          {link.state === "needsPassword" && (
            <div data-pending-drag-ignore>
              <PendingPassword
                link={link}
                autoFocus={opens === "password"}
                onUnlock={(password) => act(() => unlockPendingLink(link.id, password))}
              />
            </div>
          )}
          {link.state === "needsPicking" && (
            <div className="flex flex-col gap-0.5">
              <p className="flex items-center gap-1.5 text-xs text-fg-secondary">
                <ListChecks size={12} className="shrink-0" />
                {strings.pending.toPick[link.listing ?? "other"]}
              </p>
              {link.loadMoreState === "loading" && (
                <p className="flex items-center gap-1.5 text-xs text-accent">
                  <Loader2 size={12} className="shrink-0 animate-spin" />
                  {strings.pending.loadingMore}
                </p>
              )}
              {link.loadMoreState === "queued" && (
                <p className="flex items-center gap-1.5 text-xs text-fg-secondary">
                  <Clock size={12} className="shrink-0" />
                  {strings.pending.loadMoreQueued}
                </p>
              )}
              {!link.loadMoreState && link.loadMoreError && (
                <p className="flex items-center gap-1.5 text-xs text-warning">
                  <CircleAlert size={12} className="shrink-0" />
                  {strings.pending.loadMoreFailed(describePreviewError(link.loadMoreError).message)}
                </p>
              )}
              {!link.loadMoreState && link.prefetchState === "fetching" && (
                <p className="flex items-center gap-1.5 text-xs text-accent">
                  <Loader2 size={12} className="shrink-0 animate-spin" />
                  {strings.pending.prefetching}
                </p>
              )}
              {!link.loadMoreState && link.prefetchState === "queued" && (
                <p className="flex items-center gap-1.5 text-xs text-fg-secondary">
                  <Clock size={12} className="shrink-0" />
                  {strings.pending.prefetchQueued}
                </p>
              )}
              {!link.loadMoreState && !link.prefetchState && link.prefetchError && (
                <p className="flex items-center gap-1.5 text-xs text-warning">
                  <CircleAlert size={12} className="shrink-0" />
                  {strings.pending.prefetchFailed(describePreviewError(link.prefetchError).message)}
                </p>
              )}
            </div>
          )}
          {link.state === "failed" && link.error?.kind === "browserClosed" && (
            <WaitingForBrowser browser={link.error.browser} waits="link" />
          )}
          {link.state === "failed" && link.error && link.error.kind !== "browserClosed" && (
            <StatusMessage
              tone={hasNothingToDownload(link.error) ? "neutral" : "danger"}
              {...describePreviewError(link.error)}
            >
              {(fixFor(link.error) ||
                mayHoldPageFiles(link.error) ||
                alternateMirrors(link.mirrors, pageOf(link)).length > 0) && (
                <FailureFixes
                  error={link.error}
                  link={link.link}
                  mirrors={link.mirrors}
                  activeUrl={pageOf(link)}
                  activeHostName={video?.siteName}
                  onTryAnotherMirror={() => act(() => tryNextPendingMirror(link.id))}
                  onSwitchMirror={(url) => act(() => switchPendingMirror(link.id, url))}
                  onLookForFiles={() => setLookingForFiles(true)}
                  // The row has Try Again of its own; setting up gallery-dl reads the link again by itself.
                  onRetry={
                    fixFor(link.error) === "signIn" ? undefined : () => act(() => readPendingLinkAgain(link.id))
                  }
                  onSignInDone={() => act(() => readPendingLinkAgain(link.id))}
                />
              )}
            </StatusMessage>
          )}
          {actionError && <StatusMessage tone="danger" {...actionError} />}
          {zipFallback && <StatusMessage tone="neutral" message={remoteZipFallbackMessage(zipFallback)} />}
        </div>
        <div className="flex shrink-0 flex-wrap items-center justify-end gap-1">
          {video && !video.post && !video.files && !preview?.inQueue && (
            <>
              <PresetRuleLink rule={rulePreset && rulePreset.presetId === presetId ? rulePreset.rule : null} />
              <SelectInput
                aria-label={strings.pending.preset}
                data-tooltip={
                  showsDefault && batchPresetName ? strings.pending.defaultPresetHint(batchPresetName) : strings.pending.preset
                }
                value={showsDefault ? DEFAULT_PRESET : (presetId ?? "")}
                disabled={!presets}
                onChange={(event) => {
                  const chosen = event.target.value
                  act(() =>
                    setPendingPreset(link.id, chosen === DEFAULT_PRESET || chosen === allPresetId ? null : chosen),
                  )
                }}
              >
                {batchPresetId && !rulePreset && <option value={DEFAULT_PRESET}>{strings.pending.defaultPreset}</option>}
                {presets?.presets.map((preset) => (
                  <option key={preset.id} value={preset.id}>
                    {preset.name}
                  </option>
                ))}
              </SelectInput>
            </>
          )}
          {gallery && openGallery && <ImagesBadge variant="row" count={gallery.count} onClick={openGallery} />}
          {picksFiles && (
            <IconButton
              label={
                showsFiles
                  ? strings.postFiles.hideFiles
                  : readOnlyArchive
                    ? strings.remoteZip.showFiles
                    : strings.postFiles.pickFiles
              }
              icon={ListChecks}
              aria-expanded={showsFiles}
              onClick={toggleShownFiles}
            />
          )}
          {showInspectRemoteZip && (
            <IconButton
              label={inspectingZip ? strings.remoteZip.inspecting : strings.remoteZip.inspectContents}
              icon={inspectingZip ? Loader2 : FolderSearch}
              disabled={busy || inspectingZip}
              onClick={inspectZip}
            />
          )}
          {link.state === "needsPicking" ? (
            <IconButton
              label={strings.pending.pick}
              icon={ListChecks}
              variant="secondary"
              onClick={() => pickFromPending(link.id, link.link, link.cookieSource)}
            />
          ) : link.state === "failed" ? (
            <IconButton
              label={strings.pending.tryAgain}
              icon={RefreshCw}
              variant="secondary"
              onClick={() => act(() => readPendingLinkAgain(link.id))}
            />
          ) : (
            link.state !== "needsPassword" &&
            !preview?.inQueue &&
            !link.startWhenRead && (
              <>
                {onChooseQuality && (
                  <IconButton
                    label={strings.qualityPicker.chooseQuality}
                    icon={SlidersHorizontal}
                    disabled={busy}
                    onClick={onChooseQuality}
                  />
                )}
                <IconButton
                  label={preview?.lastDownload ? strings.pending.downloadAgain : strings.pending.start}
                  icon={Download}
                  variant="secondary"
                  disabled={busy || !presetId || nothingPicked}
                  onClick={onStart}
                />
              </>
            )
          )}
          <IconButton label={strings.copyLink.label} icon={Link} onClick={() => copyLink(pageOf(link))} />
          <IconButton label={strings.pending.remove} icon={Trash2} onClick={() => act(() => removeLinks([link.id]))} />
          {onHide && <IconButton label={strings.tiles.hideDetails} icon={PanelBottomClose} onClick={onHide} />}
        </div>
        {menu.at && (
          <ContextMenu
            label={batchMenu ? batchMenu.label : strings.tiles.menu(title)}
            items={batchMenu ? withThisItem(batchMenu.items(), rowMenuItems()) : rowMenuItems()}
            at={menu.at}
            onClose={menu.close}
          />
        )}
      </Card>
      {/* Outside the row, whose menu and keys would otherwise take the dialog's. */}
      {lookingForFiles && (
        <PageFilesPicker link={link.link} pendingId={link.id} onClose={() => setLookingForFiles(false)} />
      )}
    </>
  )
}

/** A link that needs picking, once its picker listed it (persisted in SQLite as `savedListing` across restarts, or
 * in memory via `keptPickers`): its picture, title, and "Account · pixiv.net · Newest 60 works · 12 picked". */
function useListed(link: PendingLink): { listing: Pick<Listing, "kind" | "title" | "thumbnailUrl">; details: string } | null {
  const kept = useKeptPicker(link.state === "needsPicking" ? link.id : null)
  if (link.savedListing) {
    const saved = link.savedListing
    const summary: Pick<Listing, "kind" | "title" | "thumbnailUrl" | "siteName"> = {
      kind: saved.kind,
      title: saved.title,
      siteName: saved.siteName,
      thumbnailUrl: saved.thumbnailUrl,
    }
    const noun = strings.picker.nouns[nounOf(summary)]
    const picked = kept?.ticks ? kept.ticks.selection.size : saved.pickedCount
    return {
      listing: summary,
      details: joinDetails([
        strings.picker.kinds[saved.kind],
        saved.siteName,
        strings.picker.listed(saved.itemCount, noun, saved.newestOnly && saved.hasMore, saved.total),
        picked !== null && strings.picker.picked(picked),
      ]),
    }
  }
  const listing = kept?.listing
  if (!listing) return null
  const noun = strings.picker.nouns[nounOf(listing)]
  return {
    listing,
    details: joinDetails([
      strings.picker.kinds[listing.kind],
      listing.siteName,
      strings.picker.listed(listing.items.length, noun, listing.newestOnly && listing.more !== null, listing.total),
      kept.ticks && strings.picker.picked(kept.ticks.selection.size),
    ]),
  }
}

function singlePendingPrefetchMenu(link: PendingLink, act: (action: () => Promise<void>) => void): ContextMenuItem[] {
  if (link.state !== "needsPicking") return []
  if (link.loadMoreState) {
    return [
      {
        label: strings.pending.cancelLoadingMore,
        icon: X,
        onSelect: () => act(() => cancelPendingLoadMore([link.id])),
      },
    ]
  }
  if (link.prefetchState) {
    return [
      {
        label: strings.pending.cancelPrefetch,
        icon: X,
        onSelect: () => act(() => cancelPendingPrefetch([link.id])),
      },
    ]
  }
  const forceRefresh = link.savedListing !== null
  return [
    {
      label: forceRefresh ? strings.pending.refetch : strings.pending.prefetch,
      icon: RefreshCw,
      onSelect: () => act(() => prefetchPendingLinks([link.id], forceRefresh).then(() => undefined)),
    },
  ]
}

/** Shared `Cookies From` submenu for List rows and Masonry/Gallery tiles. */
function singlePendingCookiesMenu(
  link: PendingLink,
  cookieSources: readonly DiscoveredCookieSource[],
  act: (action: () => Promise<void>) => void,
): ContextMenuItem[] {
  if (cookieSources.length === 0 && link.cookieSource === null) return []
  const changeTo = (next: CookieSource | null) =>
    act(async () => {
      await setPendingCookieSource(link.id, next)
      if (link.state === "failed") {
        await readPendingLinkAgain(link.id)
      }
    })
  const groups = groupDiscoveredCookieSources(cookieSources)
  const items: ContextMenuItem[] = [
    {
      label: strings.cookieSources.automatic,
      icon: link.cookieSource === null ? Check : undefined,
      onSelect: () => changeTo(null),
    },
    ...groups.flatMap((group) =>
      group.items.map((item) => ({
        label: formatCookieSourceOption(item),
        group: group.label,
        icon: sameCookieSource(link.cookieSource, item.source) ? Check : undefined,
        onSelect: () => changeTo(item.source),
      })),
    ),
  ]
  return [{ label: strings.cookieSources.menuLabel, icon: Cookie, items }]
}

/** Shared single-link rule and folder right-click menu builder for List rows and Masonry/Gallery tiles. */
function singlePendingDestinationMenu(
  link: PendingLink,
  rules: ReturnType<typeof useFolderRules>["data"],
  ruleLabel: (number: number) => string,
  packages: PackagesOverview | undefined,
  onNewPackage: () => void,
  busy: boolean,
  act: (action: () => Promise<void>) => void,
): ContextMenuItem[] {
  return pendingDestinationMenuItems({
    links: [link],
    scope: "item",
    rules,
    ruleLabel,
    packages,
    disabled: busy,
    onChooseRule: (_, ruleId) => act(() => setPendingRule(link.id, ruleId)),
    onChooseFolder: (_, defaultPath) =>
      act(async () => {
        const folder = await pickFolder(strings.preview.chooseFolderTitle, defaultPath)
        if (folder) await setPendingFolder(link.id, folder)
      }),
    onResetFolder: () => act(() => setPendingFolder(link.id, null)),
    onSelectPackage: (_, packageId) => act(() => setPendingPackages([link.id], packageId).then(() => undefined)),
    onNewPackage: () => onNewPackage(),
  })
}

/** The page Copy Link copies: the one reading found (a short link's destination), else the link as it was added. */
function pageOf(link: PendingLink): string {
  return link.preview?.video.url ?? link.link
}

/** Whether a link's files can be picked: a post of several, or a file host's folder, not in Downloads already. */
function picksFilesOf(link: PendingLink): boolean {
  const video = link.preview?.video
  if (!video || link.preview?.inQueue) return false
  // A post of one file has nothing to pick; a file host's link lists its files only when it holds several.
  return (video.postFiles?.length ?? 0) > 1 || (video.sharedFiles?.length ?? 0) > 0
}

/** What a link's picture needs from the view. */
interface PendingTileFacts {
  /** Grouped by where links stand: the heading says it, so the picture doesn't, unless it says more (being read or
   * waiting its turn, under Not Read Yet). */
  byStatus: boolean
  selected: boolean
  /** Whether anything is ticked, which shows every picture's tick box. */
  anySelected: boolean
  busy: boolean
  batchMenu: { label: string; items: () => ContextMenuItem[] } | null
  onSelect: (selected: boolean) => void
  /** Starts it, or null when it can't start from here now. */
  onStart: (() => void) | null
  onChooseQuality?: (() => void) | null
}

interface PendingTilesProps {
  links: readonly PendingLink[]
  view: "masonry" | "gallery"
  /** The step of the size buttons (`TILE_WIDTHS`). */
  size: number
  /** The view's link whose row shows in the details panel. */
  rows: TileRows<PendingOpening>
  packages: PackagesOverview | undefined
  onRename: (link: PendingLink) => void
  onNewPackage: (link: PendingLink) => void
  onAddToSkipRule: (link: PendingLink) => void
  tileOf: (link: PendingLink) => PendingTileFacts
}

/** Links as pictures (`ItemTiles`), each showing its row in the details panel when clicked. Gallery cuts them to
 * squares when they're all posts, else to 16:9. */
function PendingTiles({ links, view, size, rows, packages, onRename, onNewPackage, onAddToSkipRule, tileOf }: PendingTilesProps) {
  const [error, setError] = useState<ErrorDescription | null>(null)
  const galleryRatio = links.every((link) => link.preview?.video.post) ? 1 : 16 / 9
  return (
    <div className="flex flex-col gap-2">
      {error && <StatusMessage tone="danger" {...error} />}
      <ItemTiles
        items={links}
        view={view}
        size={size}
        keyOf={(link) => link.id}
        galleryRatio={galleryRatio}
        shownId={rows.shown?.id ?? null}
        estimateHeight={(link, tileWidth) => {
          const picture = pendingPicture(link)
          if (picture?.kind !== "thumbnail") return 96
          const thumbUrl = cachedPreviewSource(picture.url).url
          if (!thumbUrl) return 96
          const shape = knownTileShapes.get(thumbUrl) ?? (link.preview?.video.post != null ? 4 / 5 : 16 / 9)
          return tileWidth / shape
        }}
        renderTile={(link, place) => (
          <PendingTile
            link={link}
            place={place}
            facts={tileOf(link)}
            packages={packages}
            onShow={(opens) => rows.show(link.id, opens)}
            onHide={rows.hide}
            onRename={() => onRename(link)}
            onNewPackage={() => onNewPackage(link)}
            onAddToSkipRule={() => onAddToSkipRule(link)}
            onError={setError}
          />
        )}
      />
    </div>
  )
}

/** The icon in a link's picture for where it stands, and its color; none when it's ready to start. */
const STATUS_ICONS: Partial<Record<PendingStatus | "reading" | "waiting", { icon: LucideIcon; className: string }>> = {
  reading: { icon: Loader2, className: "animate-spin text-fg-secondary" },
  waiting: { icon: Clock, className: "text-fg-secondary" },
  needsAttention: { icon: ListChecks, className: "text-accent" },
  needsPassword: { icon: KeyRound, className: "text-warning" },
  needsAccount: { icon: Lock, className: "text-warning" },
  failed: { icon: CircleAlert, className: "text-danger" },
  nothingToDownload: { icon: CircleSlash, className: "text-fg-secondary" },
  inQueue: { icon: ListVideo, className: "text-fg-secondary" },
  downloadedBefore: { icon: History, className: "text-warning" },
  removedBefore: { icon: Trash2, className: "text-fg-muted" },
}

/** A link as its picture: where it stands in its corner, its row's actions in its right-click menu. */
function PendingTile({
  link,
  place,
  facts,
  packages,
  onShow,
  onHide,
  onRename,
  onNewPackage,
  onAddToSkipRule,
  onError,
}: {
  link: PendingLink
  place: TilePlace
  facts: PendingTileFacts
  packages: PackagesOverview | undefined
  onShow: (opens: PendingOpening) => void
  onHide: () => void
  onRename: () => void
  onNewPackage: () => void
  onAddToSkipRule: () => void
  onError: (error: ErrorDescription | null) => void
}) {
  const removeLinks = useRemoveLinks()
  const copyLink = useCopyLink()
  const { pickFromPending, previewImages, explainRule } = useAppActions()
  const { data: rules } = useFolderRules()
  const ruleLabel = useRuleLabel()
  const listed = useListed(link)
  const video = link.preview?.video ?? null
  const gallery = video ? videoGalleryInfo(video) : null
  const picture = pendingPicture(link)
  const thumbnail = picture?.kind === "thumbnail" ? cachedPreviewSource(picture.url) : null
  const status = pendingStatus(link)
  const shownStatus = status === "notRead" ? (link.state === "reading" ? "reading" : "waiting") : status
  // Needs Attention is always a heading of its own.
  const headingSaysIt = (facts.byStatus || status === "needsAttention") && shownStatus === status
  const loadMoreIcon =
    link.loadMoreState === "loading"
      ? { icon: Loader2, className: "animate-spin text-accent" }
      : link.loadMoreState === "queued"
        ? { icon: Clock, className: "text-fg-secondary" }
        : link.loadMoreError
          ? { icon: CircleAlert, className: "text-warning" }
          : undefined
  const prefetchIcon =
    link.prefetchState === "fetching"
      ? { icon: Loader2, className: "animate-spin text-accent" }
      : link.prefetchState === "queued"
        ? { icon: Clock, className: "text-fg-secondary" }
        : link.prefetchError
          ? { icon: CircleAlert, className: "text-warning" }
          : undefined
  const statusIcon = loadMoreIcon ?? prefetchIcon ?? (headingSaysIt ? undefined : STATUS_ICONS[shownStatus])
  const title = listed?.listing.title ?? video?.title ?? linkLabel(link.link)
  const details = listed
    ? listed.details
    : video
      ? joinDetails([
          video.uploader,
          !isNamedAfterLink(video) && video.siteName,
          video.durationSeconds !== null && formatDuration(video.durationSeconds),
          pickSummary(video) ?? formatContents(video),
        ])
      : joinDetails([link.creator?.name, hostOf(link.link)])
  const opensPicker = opensPickerOnDoubleClick(link)
  const openGallery =
    gallery && video
      ? () =>
          previewImages({
            title,
            subtitle: joinDetails([video.uploader, video.siteName]),
            url: pageOf(link),
            images: gallery.images,
            fanboxUrl: gallery.fanboxOnDemand ? pageOf(link) : null,
            cacheOnDisk: true,
          })
      : undefined
  const loadMoreStatusText =
    link.loadMoreState === "loading"
      ? strings.pending.loadingMore
      : link.loadMoreState === "queued"
        ? strings.pending.loadMoreQueued
        : link.loadMoreError
          ? strings.pending.loadMoreFailed(describePreviewError(link.loadMoreError).message)
          : null
  const prefetchStatusText =
    link.prefetchState === "fetching"
      ? strings.pending.prefetching
      : link.prefetchState === "queued"
        ? strings.pending.prefetchQueued
        : link.prefetchError
          ? strings.pending.prefetchFailed(describePreviewError(link.prefetchError).message)
          : null
  const statusText =
    loadMoreStatusText ?? prefetchStatusText ?? (shownStatus === "reading" ? strings.pending.reading : strings.pending.groups[status])
  // Its whole link while not read, the picture showing it shortened.
  const hint = [
    listed || video ? title : link.link,
    details,
    statusText,
    opensPicker && strings.pending.pickHint,
    strings.tiles.hint,
  ]
    .filter(Boolean)
    .join("\n")
  const act = (action: () => Promise<void>) => {
    onError(null)
    action().catch((error: unknown) => onError(describeDownloadError(error)))
  }
  const { data: cookieSources = [] } = useBrowserCookieSources()
  const tileRename = pendingRenameTarget(link)
  const menuItems = (): ContextMenuItem[] => [
    ...(link.state === "needsPicking"
      ? [{ label: strings.pending.pick, icon: ListChecks, onSelect: () => pickFromPending(link.id, link.link, link.cookieSource) }]
      : []),
    ...singlePendingPrefetchMenu(link, act),
    ...(openGallery ? [{ label: strings.imageGallery.previewImages, icon: Images, onSelect: openGallery }] : []),
    ...(link.state === "failed"
      ? [{ label: strings.pending.tryAgain, icon: RefreshCw, onSelect: () => act(() => readPendingLinkAgain(link.id)) }]
      : []),
    ...(link.state === "needsPassword"
      ? [{ label: strings.queue.enterPassword, icon: KeyRound, onSelect: () => onShow("password") }]
      : []),
    ...(facts.onStart
      ? [
          {
            label: link.preview?.lastDownload ? strings.pending.downloadAgain : strings.pending.start,
            icon: Download,
            onSelect: facts.onStart,
          },
        ]
      : []),
    ...(facts.onChooseQuality
      ? [
          {
            label: strings.qualityPicker.chooseQuality,
            icon: SlidersHorizontal,
            onSelect: facts.onChooseQuality,
          },
        ]
      : []),
    ...(picksFilesOf(link) ? [{ label: strings.postFiles.pickFiles, icon: ListChecks, onSelect: () => onShow("files") }] : []),
    ...(tileRename
      ? [
          {
            label: tileRename.kind === "file" ? strings.rename.renameFile : strings.rename.renameFolder,
            icon: Pencil,
            onSelect: onRename,
          },
        ]
      : []),
    ...singlePendingDestinationMenu(link, rules, ruleLabel, packages, onNewPackage, facts.busy, act),
    ...singlePendingCookiesMenu(link, cookieSources, act),
    ...(link.state !== "needsPicking"
      ? switchMirrorMenuItems({
          mirrors: link.mirrors,
          activeUrl: pageOf(link),
          activeHostName: video?.siteName,
          onSwitch: (url) => act(() => switchPendingMirror(link.id, url)),
        })
      : []),
    { label: strings.openLink, icon: ExternalLink, onSelect: () => act(() => openWebPage(pageOf(link))) },
    { label: strings.copyLink.label, icon: Link, onSelect: () => copyLink(pageOf(link)) },
    { label: strings.pending.skipRule.menuLabel, icon: Ban, onSelect: onAddToSkipRule },
    place.shown
      ? { label: strings.tiles.hideDetails, icon: PanelBottomClose, onSelect: onHide }
      : { label: strings.tiles.showDetails, icon: PanelBottomOpen, onSelect: () => onShow(null) },
    moreExplainSubmenu(explainRule, { kind: "pending", id: link.id }),
    { label: strings.pending.remove, icon: Trash2, danger: true, onSelect: () => act(() => removeLinks([link.id])) },
  ]
  const isPost = video?.post != null
  const hasMirrors = link.state !== "needsPicking" && alternateMirrors(link.mirrors, pageOf(link)).length > 0
  return (
    <ItemTile
      id={link.id}
      dragId={acceptsBatchRuleOrFolder(link) ? String(link.id) : undefined}
      place={place}
      title={title}
      thumbnailUrl={thumbnail?.url ?? null}
      fallbackThumbnailUrl={thumbnail?.fallbackUrl ?? null}
      // Once listed, its own small picture, as the picker's folded line shows it, rather than the whole of it; a
      // creator's, round, for a post without a picture of its own.
      picture={
        listed ? (
          <ListingPicture listing={listed.listing} size="small" cacheOnDisk={Boolean(link.savedListing)} />
        ) : (
          picture?.kind === "creator" && (
            <ListingPicture listing={{ kind: "channel", thumbnailUrl: picture.url }} size="small" />
          )
        )
      }
      fallbackIcon={isPost ? Images : Film}
      siteIcon={<SiteIcon page={video?.url ?? link.link} site={video?.siteName ?? hostOf(link.link)} />}
      shape={isPost ? 4 / 5 : 16 / 9}
      hint={hint}
      ariaLabel={joinDetails([title, statusText])}
      dimmed={!video && !listed}
      failed={status === "failed"}
      corner={
        statusIcon && (
          <TileLabel>
            <statusIcon.icon size={12} className={statusIcon.className} />
          </TileLabel>
        )
      }
      bottomRight={
        (hasMirrors || openGallery) && (
          <>
            {hasMirrors && (
              <MirrorsPill
                variant="tile"
                mirrors={link.mirrors}
                activeUrl={pageOf(link)}
                activeHostName={video?.siteName}
                onSwitch={(url) => act(() => switchPendingMirror(link.id, url))}
              />
            )}
            {gallery && openGallery && <ImagesBadge variant="tile" count={gallery.count} onClick={openGallery} />}
          </>
        )
      }
      selection={{
        selected: facts.selected,
        showing: facts.anySelected,
        label: strings.pending.select,
        onSelect: facts.onSelect,
      }}
      menuLabel={facts.batchMenu ? facts.batchMenu.label : strings.tiles.menu(title)}
      menuItems={() => (facts.batchMenu ? withThisItem(facts.batchMenu.items(), menuItems()) : menuItems())}
      onToggle={place.shown ? onHide : () => onShow(null)}
      onOpen={opensPicker ? () => pickFromPending(link.id, link.link, link.cookieSource) : undefined}
      onPreview={openGallery}
    />
  )
}

/** A read post's files to pick from, as on the preview card: a strip, or a list for a post of files. The ticks are the
 * link's own, saved as they change; a post downloaded before starts with the files left out then. */
function PendingPostFiles({
  video,
  downloadedBefore,
  save,
  onError,
}: {
  video: VideoInfo
  downloadedBefore: boolean
  save: (picked: Set<number>) => Promise<void>
  onError: (error: unknown) => void
}) {
  const { data: leftOut } = useLeftOutFiles(video, downloadedBefore)
  const files = video.postFiles
  const saved = useMemo(() => pickedOf(files ?? []), [files])
  const [picked, change] = useHeldTicks(saved, save, onError)
  return (
    <div className="flex flex-col gap-2 pt-1">
      {leftOut && <StatusMessage tone="neutral" message={postLeftOutMessage(leftOut, picked)} />}
      <PostFilesPicker
        asList={listsPostFiles(video)}
        files={files ?? []}
        picked={picked}
        leftOut={leftOut ?? null}
        downloadedBefore={downloadedBefore}
        cacheThumbnails
        onChange={change}
      />
    </div>
  )
}

/** Quietly shows a custom folder, package, or picked rule assigned to an unread, failed, or password-locked link before it's read. */
function UnreadDestination({
  folder,
  packageInfo,
  ruleId,
  folderInHeading,
}: {
  folder: string | null
  packageInfo?: Package | null
  ruleId: string | null
  folderInHeading: boolean
}) {
  const { data: rules } = useFolderRules()
  const ruleLabel = useRuleLabel()
  const pickedNumber = (rules?.findIndex((rule) => rule.id === ruleId) ?? -1) + 1
  const pickedRule = ruleId && pickedNumber > 0 ? ruleLabel(pickedNumber) : null
  const effectiveFolder = folder ?? packageInfo?.folder ?? null
  const shownFolder = !folderInHeading ? effectiveFolder : null
  if (!shownFolder && !pickedRule && (!packageInfo || folder !== null)) return null
  const sources = strings.preview.destinationSources
  return (
    <div className="flex min-w-0 items-center gap-1.5 text-xs text-fg-secondary">
      {shownFolder && (
          <>
            <Folder size={14} className="shrink-0" aria-hidden />
            <span className="truncate" data-tooltip={strings.preview.savesIn(shownFolder)}>
              {shownFolder}
            </span>
          </>
      )}
      {packageInfo && folder === null && (
        <span className="shrink-0 text-fg-muted" data-tooltip={shownFolder ? undefined : strings.preview.savesIn(packageInfo.folder)}>
          {shownFolder ? strings.preview.destinationFrom(sources.package(packageInfo.name)) : sources.package(packageInfo.name)}
        </span>
      )}
      {pickedRule && (
        <span className="shrink-0 text-fg-muted" data-tooltip={strings.preview.pickedRuleHint(pickedRule)}>
          {shownFolder || packageInfo
            ? strings.preview.destinationFrom(sources.pickedRule(pickedRule))
            : sources.pickedRule(pickedRule)}
        </span>
      )}
    </div>
  )
}

/** Where a read link will be saved, and what picked the folder, as the preview card shows it: with the preset it would
 * start with, or none for a post or a file host's files, and the rule picked for it, with a warning under it when that's
 * a manual rule that doesn't match the link. Nothing until it's known. */
function PendingDestination({
  video,
  presetId,
  chosenFolder,
  chosenRuleId,
  folderInHeading,
  onChoose,
  packageInfo = null,
  packages,
  onChoosePackage,
  onNewPackage,
  onChooseRule,
  resolved = false,
  provided,
}: {
  video: VideoInfo
  presetId: string | null
  chosenFolder: string | null
  chosenRuleId: string | null
  folderInHeading: boolean
  onChoose: (folder: string | null) => void
  packageInfo?: Package | null
  packages?: PackagesOverview
  onChoosePackage?: (packageId: number | null) => void
  onNewPackage?: () => void
  onChooseRule: (ruleId: string | null) => void
  resolved?: boolean
  provided?: Destination
}) {
  const request = destinationRequest(video, presetId, chosenRuleId, !resolved)
  const { data: queried } = useDownloadDestination(
    request.video,
    request.presetId,
    request.enabled,
    request.ruleId,
  )
  const destination = resolved ? provided : queried
  return destination || chosenFolder || packageInfo ? (
    <>
      <DestinationLine
        destination={destination}
        chosenFolder={chosenFolder}
        folderShown={!folderInHeading}
        onChoose={onChoose}
        packageInfo={packageInfo}
        packages={packages}
        onChoosePackage={onChoosePackage}
        onNewPackage={onNewPackage}
        chosenRuleId={chosenRuleId}
        onChooseRule={onChooseRule}
      />
      <PickedRuleWarning destination={destination} />
    </>
  ) : null
}

/** Removes links, then offers for a few seconds to put them back as they were. */
function useRemoveLinks(): (ids: number[]) => Promise<void> {
  const offerUndo = useOfferUndo()
  return async (ids) => {
    const removed = await removePendingLinks(ids)
    if (removed > 0) {
      offerUndo({
        message: strings.pending.removed(removed),
        undo: restoreRemovedPendingLinks,
        describeError: describeDownloadError,
      })
    }
  }
}

/** Asks where a read link will be saved: with the preset it would start with, or none for a post or a file host's
 * files, which don't use one, and the rule picked for it. A video waits for a preset. */
function destinationRequest(
  video: VideoInfo,
  presetId: string | null,
  ruleId: string | null,
  enabled = true,
): DestinationRequest {
  const usesPreset = !video.post && !video.files
  return {
    video,
    presetId: usesPreset ? presetId : null,
    ruleId,
    enabled: enabled && (!usesPreset || presetId !== null),
  }
}

/** For a link that needs a password: why it waits, whether a password tried was wrong, and the field to unlock it,
 * which reads it again with the password. */
function PendingPassword({
  link,
  autoFocus,
  onUnlock,
}: {
  link: PendingLink
  autoFocus: boolean
  onUnlock: (password: string) => void
}) {
  const wrong = needsPassword(link.error) && link.error.wrong
  return (
    <div className="flex flex-col gap-1.5">
      <p className={classes("flex items-center gap-1.5 text-xs", wrong ? "text-danger" : "text-fg-secondary")}>
        <KeyRound size={12} className="shrink-0" />
        {joinDetails([
          link.error && describePreviewError(link.error).message,
          link.startWhenRead && strings.pending.startsWhenUnlocked,
        ])}
      </p>
      <PasswordForm size="sm" autoFocus={autoFocus} onUnlock={onUnlock} />
    </div>
  )
}

/** For a link not read yet: whether it waits its turn or is being read, and whether it starts once read. */
function ReadingStatus({ link }: { link: PendingLink }) {
  if (link.state === "failed" || link.state === "needsPassword" || link.state === "needsPicking") return null
  return (
    <p className="flex items-center gap-1.5 text-xs text-fg-secondary">
      {link.state === "reading" && <Loader2 size={12} className="shrink-0 animate-spin" />}
      {joinDetails([
        link.state === "reading" ? strings.pending.reading : strings.pending.waiting,
        link.startWhenRead && strings.pending.startsWhenRead,
      ])}
    </p>
  )
}

type PendingStatus = keyof typeof strings.pending.groups

/** Where links stand, in the order their groups come: Needs Attention, which shows above the rest whatever the
 * grouping, then those Start All takes. */
const PENDING_STATUSES: readonly PendingStatus[] = [
  "needsAttention",
  "ready",
  "downloadedBefore",
  "notRead",
  "needsPassword",
  "needsAccount",
  "failed",
  "nothingToDownload",
  "inQueue",
  "removedBefore",
]

function pendingStatus(link: PendingLink): PendingStatus {
  if (link.preview?.inQueue) return "inQueue"
  if (link.removedBefore) return "removedBefore"
  if (link.state === "needsPicking") return "needsAttention"
  if (link.state === "failed") {
    // It's read by itself once that browser is open.
    if (link.error?.kind === "browserClosed") return "notRead"
    if (needsAccount(link.error)) return "needsAccount"
    return hasNothingToDownload(link.error) ? "nothingToDownload" : "failed"
  }
  if (link.state === "needsPassword") return "needsPassword"
  if (!link.preview) return "notRead"
  return link.preview.lastDownload ? "downloadedBefore" : "ready"
}

/** Whether a link couldn't be read because the site wants an account: a sign-in (Tsundoku's own for Pixiv and Fanbox,
 * a browser's elsewhere) or a subscription it doesn't have (a Fanbox plan, a Patreon tier, 1fichier's subscribers). */
function needsAccount(error: PreviewError | null): boolean {
  return (
    error !== null &&
    (error.kind === "signInRequired" ||
      error.kind === "pixivSignInNeeded" ||
      error.kind === "fanboxSignInNeeded" ||
      error.kind === "fanboxLocked" ||
      error.kind === "patreonLocked" ||
      error.kind === "subscribersOnly")
  )
}

/** Whether a link was read and holds nothing to download: a post of text only, a page with no video. Not a failure,
 * so it isn't shown as one; a copied link of this kind never stays (the core's `nothing_to_download`). */
function hasNothingToDownload(error: PreviewError | null): boolean {
  return error !== null && error.kind === "noVideo"
}

/** Until it's read, a link is sorted by its address, with no uploader or site. */
function pendingFacts(link: PendingLink): SortFacts {
  const video = link.preview?.video
  return {
    id: link.id,
    addedAt: link.addedAt,
    title: video?.title ?? link.savedListing?.title ?? link.link,
    uploader: video?.uploader ?? null,
    site: video?.siteName ?? link.savedListing?.siteName ?? null,
  }
}

/** Each status's group. */
const STATUS_PLACES = Object.fromEntries(
  PENDING_STATUSES.map((status, rank) => [status, { key: status, label: strings.pending.groups[status], rank }]),
) as Record<PendingStatus, GroupPlace>

/** The group of where a link stands. */
function pendingStatusGroup(link: PendingLink): GroupPlace {
  return STATUS_PLACES[pendingStatus(link)]
}

/**
 * The group a link falls in: its folder, its site, or what picks its folder. Without one known yet (not read, or
 * couldn't be read), it goes under no heading of its own when grouped by status too, else by where it stands, after
 * the others.
 */
function pendingGroup(
  link: PendingLink,
  group: Exclude<ListGroup, "none">,
  destination: Destination | undefined,
  packagesById: ReadonlyMap<number, Package>,
  ruleGroupOf: ((destination: Destination) => GroupPlace) | null,
  byStatus: boolean,
): GroupPlace {
  const video = link.preview?.video
  const pkg = link.packageId !== null ? packagesById.get(link.packageId) : undefined
  const shown: Destination | undefined = link.folder
    ? { folder: link.folder, source: { kind: "chosen" } }
    : pkg
      ? { folder: pkg.folder, source: { kind: "package", id: pkg.id, name: pkg.name } }
      : destination
  if (group === "destination" && shown) return folderGroup(shown.folder)
  if (group === "rule" && shown && ruleGroupOf) return ruleGroupOf(shown)
  if (group === "site" && video) return { key: `site:${video.site}`, label: video.siteName, rank: 0 }
  if (byStatus) return NO_GROUP
  const status = pendingStatusGroup(link)
  return { ...status, rank: AFTER_GROUPS + status.rank }
}

/** Whether starting the link replaces a file: a video downloaded before with the preset it would start with. A post
 * or a file host's link only fetches the files that are missing. */
function replacesFile(link: PendingLink, followedPresetId: string | null, presets: PresetsOverview | undefined): boolean {
  const last = link.preview?.lastDownload
  const video = link.preview?.video
  if (!last || video?.post || video?.files) return false
  const preset = presets?.presets.find((candidate) => candidate.id === (link.presetId ?? followedPresetId))
  if (!preset || preset.output.kind === "ask") return false
  return preset.name === last.preset
}
