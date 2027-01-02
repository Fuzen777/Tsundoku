import { useEffect, useMemo, useRef, useState, type MouseEvent } from "react"
import { middleClickClearProps } from "../middleClickClear"
import { useQueryClient } from "@tanstack/react-query"
import {
  CheckCheck,
  CircleStop,
  ClipboardCopy,
  Download,
  Eye,
  Files,
  FolderOpen,
  FolderPen,
  FolderSearch,
  FolderTree,
  ListChecks,
  Loader2,
  Magnet,
  PanelBottomClose,
  PanelBottomOpen,
  Pause,
  Pencil,
  Play,
  RefreshCw,
  RotateCcw,
  Search,
  Trash2,
  Undo2,
  X,
  type LucideIcon,
} from "lucide-react"
import {
  confirmWithUser,
  locateTorrentFiles,
  openTorrent,
  pickFolder,
  queryKeys,
  removeTorrents,
  renameTorrent,
  torrentRenameMove,
  restoreRemovedTorrents,
  resumeSeeding,
  resumeSeedingTorrents,
  resumeTorrent,
  resumeTorrents,
  restartTorrent,
  setTorrentFolder,
  setTorrentFolders,
  setTorrentRule,
  setTorrentRules,
  showTorrentInFolder,
  startTorrent,
  startTorrents,
  stopSeeding,
  stopSeedingTorrents,
  stopTorrent,
  stopTorrents,
  tryTorrentAgain,
  tryTorrentsAgain,
} from "../api"
import type { Torrent } from "../bindings/Torrent"
import type { TorrentLayout } from "../bindings/TorrentLayout"
import type { ButtonVariant } from "../components/Button"
import { Card } from "../components/Card"
import { ContextMenu, type ContextMenuItem } from "../components/ContextMenu"
import { Button } from "../components/Button"
import { chaptersOf, groupPath, groupSortedNested, sortedBy, type ItemGroup } from "../arrange"
import { useFilterChapters } from "../chapters"
import { ArrangeControls, GroupedList, type HeadingAction } from "../components/ArrangedList"
import { VirtualGroupedListBody } from "../components/VirtualGroupedList"
import { DetailsDock } from "../components/DetailsDock"
import { RenameDialog } from "../components/RenameDialog"
import { torrentRenameTarget } from "../rename"
import { DestinationLine, PickedRuleWarning } from "../components/DestinationLine"
import { EmptyState } from "../components/EmptyState"
import { TextInput } from "../components/Field"
import { IconButton } from "../components/IconButton"
import { MarqueeOverlay } from "../components/MarqueeOverlay"
import { Menu, type MenuItem } from "../components/Menu"
import { Page } from "../components/Page"
import { StatusMessage } from "../components/StatusMessage"
import { TorrentBatchPanel } from "../components/TorrentBatchPanel"
import { TorrentDetailsPanel } from "../components/TorrentDetailsPanel"
import { TorrentFilesPicker } from "../components/TorrentFilesPicker"
import { TorrentRootBanner } from "../components/TorrentRootBanner"
import {
  COMPACT_COLUMNS_HEIGHT,
  TORRENT_COLUMNS,
  TorrentChips,
  TorrentColumnCells,
  TorrentColumnsHeader,
  TorrentCompactName,
  TorrentHealthDot,
  TorrentKindIcon,
  TorrentNameLine,
  TorrentEdgeBar,
  TorrentProgressPill,
  TorrentRing,
  TorrentStatSlots,
  TorrentTile,
} from "../components/TorrentRowParts"
import { SegmentedControl } from "../components/SegmentedControl"
import { classes } from "../components/styles"
import { WaysToAdd, type WayToAdd } from "../components/WaysToAdd"
import { describeDownloadError, describeTorrentError, type ErrorDescription } from "../errors"
import { canOpenOrPreviewTorrent } from "../filePreview"
import { formatDay, joinDetails } from "../format"
import { useFoldedGroups } from "../foldedGroups"
import { useNowEverySecond } from "../holds"
import { useMarqueeSelection } from "../marqueeSelection"
import { useAppActions } from "../navigation"
import { explainRuleMenuItem, moreExplainSubmenu } from "../explainRule"
import { withThisItem } from "../thisItemMenu"
import { ruleChoices } from "../ruleChoices"
import { classifyTorrent, useDoubleClickAction } from "../doubleClickAction"
import {
  useAddingOptions,
  useAppearanceOptions,
  useFolderRules,
  useRuleGroupOf,
  useRuleLabel,
  useTorrentArrangement,
  useTorrentOptions,
  useTorrents,
} from "../queries"
import { useTorrentProgress, useTorrentsComputed } from "../queueEvents"
import { onAControl } from "../queueItems"
import { useDeleteKey, useRenameKey, isTextEntry } from "../shortcuts"
import { strings } from "../strings"
import {
  applyTorrentMarquee,
  clearTorrentSelection,
  clickTorrentRow,
  isTorrentEscapeKey,
  isTorrentSelectAllKey,
  reconcileTorrentSelection,
  selectAllTorrents,
  toggleTorrentGroupSelection,
  type TorrentSelectionState,
} from "../torrentSelection"
import {
  TORRENT_FILTERS,
  canLocateFiles,
  canRestart,
  canResumeSeeding,
  canStop,
  canTryAgain,
  filesChangedNotice,
  filterCounts,
  fitsFilter,
  hasStarted,
  isUnfinished,
  isTorrentFilter,
  picksFiles,
  readingStatus,
  torrentHasEdgeBar,
  showsFiles,
  torrentContents,
  torrentDestinationInfo,
  torrentFolder,
  torrentHold,
  torrentNameShowsKind,
  torrentRowButtonVariant,
  torrentTitle,
  type TorrentFilter,
} from "../torrents"
import { matchesTorrentSearch, torrentBatchActions, torrentRemoval, type TorrentRemoval } from "../torrentBatch"
import { showTooltipNow } from "../tooltips"
import { useTorrentCopies } from "../torrentCopies"
import { useTorrentMoves } from "../torrentMoves"
import { TORRENT_GROUPS, TORRENT_SORTS, torrentGroup, torrentSortKey, torrentStatusGroup } from "../torrentList"
import { useTwoStepConfirm } from "../twoStepConfirm"
import { useOfferUndo } from "../undo"
import { useContextMenu } from "../useContextMenu"
import { useDebouncedValue } from "../useDebouncedValue"
import { DEFAULT_VIRTUALIZE_ABOVE, useVirtualGroupedList, type VirtualGroupSection } from "../virtualGroups"
import { SizeTotalLabel } from "../components/SizeTotalLabel"
import { SizeOfContext, torrentBytes } from "../sizeTotals"

/** The ways to add a torrent the empty view offers: a magnet link pasted, or copied while the watcher is on. */
const TORRENT_WAYS: readonly WayToAdd[] = ["paste", "watch"]

/** The switch at the view's top right, in its order. */
const LAYOUTS: readonly { value: TorrentLayout; label: string; hint: string }[] = [
  { value: "slots", label: strings.torrents.layouts.slots, hint: strings.torrents.layouts.slotsHint },
  { value: "rings", label: strings.torrents.layouts.rings, hint: strings.torrents.layouts.ringsHint },
  { value: "compact", label: strings.torrents.layouts.compact, hint: strings.torrents.layouts.compactHint },
]

const TORRENT_ROW_ESTIMATES: Record<TorrentLayout, number> = {
  slots: 100,
  rings: 96,
  compact: 36,
}

/** The filter picked last, kept while the app runs, as other views keep their folded groups. */
let keptFilter: TorrentFilter = "all"

/**
 * Magnet links and .torrent files, from the moment they're added until they're removed: a magnet link while its file
 * list is asked of its peers, then each torrent with its files, its size and where the rules send it, Start, and once
 * started how its download comes along; or why it needs attention. The sidebar lists its filters with their counts; the
 * torrents the one picked shows are grouped and sorted as the toolbar says (by their latest progress for a sort that
 * follows it, such as Download Speed), and, grouped, the sidebar lists their groups under the filter. A torrent clicked
 * shows its details in the panel along the bottom. Pick Files (or Show Files) opens its files in the files picker, in
 * full page or as a card over the list (Settings → Adding Links' Pick in Full Page, as for a listing).
 */
export function TorrentsView() {
  const queryClient = useQueryClient()
  const { showRules } = useAppActions()
  const { data: torrents = [] } = useTorrents()
  const { data: appearance } = useAppearanceOptions()
  const showSizeTotals = appearance?.showSizeTotals ?? true
  const virtualizeAbove = appearance?.virtualizeAbove ?? DEFAULT_VIRTUALIZE_ABOVE
  const [renaming, setRenaming] = useState<Torrent | null>(null)
  const { data: rules } = useFolderRules()
  const ruleLabel = useRuleLabel()
  const remove = useRemoveTorrents()
  const [filter, setFilter] = useState<TorrentFilter>(keptFilter)
  useEffect(() => {
    keptFilter = filter
  }, [filter])
  const [search, setSearch] = useState("")
  const debouncedSearch = useDebouncedValue(search, 150)
  // The torrent whose files the picker shows.
  const [filesOf, setFilesOf] = useState<number | null>(null)
  const [batchBusy, setBatchBusy] = useState(false)
  const [batchError, setBatchError] = useState<ErrorDescription | null>(null)
  const { data: addingOptions } = useAddingOptions()
  const { arrangement, ready, change: changeArrangement, error: arrangeError } = useTorrentArrangement()
  const { group, byStatus, sort, descending, layout } = arrangement
  const ruleGroupOf = useRuleGroupOf(group === "rule")
  const scrollRef = useRef<HTMLDivElement>(null)
  const searchedTorrents = useMemo(
    () => torrents.filter((torrent) => matchesTorrentSearch(torrent, debouncedSearch)),
    [torrents, debouncedSearch],
  )
  const counted = useTorrentsComputed((progressOf) => JSON.stringify(filterCounts(searchedTorrents, progressOf)))
  const counts = JSON.parse(counted) as Record<TorrentFilter, number>
  // The torrents the filter and search show, in the sort's order, worked out again as their progress comes: the view
  // draws again only when that order changes.
  const ordered = useTorrentsComputed((progressOf) =>
    sortedBy(
      searchedTorrents.filter((torrent) => fitsFilter(torrent, progressOf(torrent), filter)),
      descending,
      (torrent) => torrentSortKey(torrent, progressOf(torrent), sort),
    )
      .map((torrent) => torrent.id)
      .join(","),
  )
  const shown = useMemo(() => {
    const map = new Map(searchedTorrents.map((torrent) => [torrent.id, torrent]))
    return ordered
      .split(",")
      .filter(Boolean)
      .flatMap((id) => map.get(Number(id)) ?? [])
  }, [searchedTorrents, ordered])
  const grouped = group !== "none" || byStatus
  const virtualized = shown.length > virtualizeAbove
  const stickyTop = layout === "compact" ? COMPACT_COLUMNS_HEIGHT : 0
  const groups = groupSortedNested(
    shown,
    byStatus ? torrentStatusGroup : null,
    group === "none" ? null : (torrent) => torrentGroup(torrent, group, ruleGroupOf, byStatus),
  )
  const folds = useFoldedGroups("torrents")
  const { markShown } = useFilterChapters({
    view: "torrents",
    filters: TORRENT_FILTERS.map((id) => ({ id, title: strings.torrents.filters[id], count: counts[id] })),
    picked: filter,
    defaultFilterId: "all",
    onPick: (id) => {
      if (isTorrentFilter(id)) setFilter(id)
    },
    scrollRef,
    // The top-level groups: the sidebar holds two levels, the filters and these.
    groups: grouped ? chaptersOf(groups).map((chapter) => ({ ...chapter, subchapters: undefined })) : undefined,
    reveal: (id) => {
      const holder = groupPath("", id.split("/")[1])
      if (holder !== id && folds.collapsed.has(holder)) folds.toggle(holder)
    },
    place: virtualized ? (id) => place(id) : undefined,
    topOffset: stickyTop,
  })
  const sections: VirtualGroupSection<Torrent>[] = groups.length > 0 ? [{ groups, grouped }] : []
  const { entries: virtualEntries, rows: virtualRows, listBox, bindHead, bindList, place } = useVirtualGroupedList({
    enabled: virtualized && shown.length > 0,
    scroller: scrollRef,
    sections,
    collapsed: folds.collapsed,
    keyOf: (torrent) => `${layout}:${torrent.id}`,
    tileView: null,
    tileSize: 0,
    galleryRatio: 16 / 9,
    rowEstimate: TORRENT_ROW_ESTIMATES[layout],
    stickyHeaders: true,
    stickyTop,
    measureKey: layout,
  })

  // Changing search or filter drops hidden torrents from the active selection so off-screen items aren't acted on.
  const filterKey = `${filter}\0${debouncedSearch.trim().toLowerCase()}`
  const anchorKeyRef = useRef<string | null>(null)
  const [selState, setSelState] = useState<TorrentSelectionState & { filterKey: string }>(() => ({
    filterKey,
    ...clearTorrentSelection(),
  }))
  const visibleIds = useMemo(() => shown.map((torrent) => torrent.id), [shown])
  const currentSelection = useMemo(
    () => reconcileTorrentSelection(selState, visibleIds),
    [selState, visibleIds],
  )
  const selection = currentSelection.ids
  const detailsId = currentSelection.detailsId
  if (selState.filterKey !== filterKey) {
    setSelState({ filterKey, ...currentSelection })
  }
  useEffect(() => {
    anchorKeyRef.current = currentSelection.anchorId === null ? null : String(currentSelection.anchorId)
  }, [currentSelection.anchorId])

  const selected = shown.filter((torrent) => selection.has(torrent.id))
  const selectedIds = selected.map((torrent) => torrent.id)
  const allSelected = shown.length > 0 && selected.length === shown.length

  const updateSelectionState = (
    update: (current: TorrentSelectionState) => TorrentSelectionState,
  ) => {
    setSelState((prev) => {
      const base: TorrentSelectionState =
        prev.filterKey === filterKey ? prev : reconcileTorrentSelection(prev, visibleIds)
      const next = update(base)
      anchorKeyRef.current = next.anchorId === null ? null : String(next.anchorId)
      return { filterKey, ...next }
    })
  }

  const orderedKeys = groups.flatMap((entry) => {
    const collect = (node: ItemGroup<Torrent>, prefix: string): string[] => {
      const path = `${prefix}/${node.key}`
      if (grouped && folds.isFolded(path)) return []
      return node.subgroups
        ? node.subgroups.flatMap((sub) => collect(sub, path))
        : node.items.map((torrent) => String(torrent.id))
    }
    return collect(entry, "")
  })
  const orderedIds = useMemo(() => orderedKeys.map(Number), [orderedKeys])

  const { bindContainer, bindOverlay } = useMarqueeSelection({
    enabled: shown.length > 0,
    scrollRef,
    anchorRef: anchorKeyRef,
    orderedKeys,
    isSelected: (key) => selection.has(Number(key)),
    onCommit: (keys, on, lastTouched) => {
      const committedIds = keys.map(Number)
      const lastId = lastTouched ? Number(lastTouched) : null
      updateSelectionState((current) => applyTorrentMarquee(current, committedIds, on, lastId))
    },
  })

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || renaming || filesOf !== null) return
      if (isTextEntry(document.activeElement)) return
      if (isTorrentSelectAllKey(event) && visibleIds.length > 0) {
        if (document.querySelector('[role="dialog"]')) return
        event.preventDefault()
        updateSelectionState(() => selectAllTorrents(visibleIds))
        return
      }
      if (isTorrentEscapeKey(event) && (selection.size > 0 || detailsId !== null)) {
        if (document.querySelector('[role="dialog"], [role="menu"]')) return
        event.preventDefault()
        updateSelectionState(() => clearTorrentSelection())
      }
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  })

  async function runBatch(action: () => Promise<unknown>) {
    setBatchBusy(true)
    setBatchError(null)
    try {
      await action()
    } catch (caught) {
      setBatchError(describeDownloadError(caught))
    } finally {
      setBatchBusy(false)
    }
  }

  /** Remove as each torrent stands: the unfinished ones with their files, then the others, which Undo puts back. */
  async function removeAsTheyStand({ withFiles, keepingFiles }: TorrentRemoval) {
    try {
      if (withFiles.length > 0) await removeTorrents(withFiles, true)
    } finally {
      await removeKeepingFiles(keepingFiles)
    }
  }

  async function removeKeepingFiles(ids: number[]) {
    if (ids.length === 0) return
    await remove(ids)
  }

  async function removeWithFiles(targets: readonly Torrent[]) {
    if (targets.length === 0) return
    const started = targets.filter(hasStarted)
    if (started.length === 0) return
    const confirmed =
      targets.length === 1
        ? await confirmWithUser({
            title: strings.torrents.removeWithFilesTitle,
            message: strings.torrents.removeWithFilesMessage(
              torrentTitle(targets[0]),
              targets[0].downloadFolder ?? "",
            ),
            confirmLabel: strings.torrents.deleteFiles,
            cancelLabel: strings.dialogs.cancel,
          })
        : await confirmWithUser({
            title: strings.torrents.removeManyWithFilesTitle(targets.length),
            message: strings.torrents.removeManyWithFilesMessage(targets.length, started.length),
            confirmLabel: strings.torrents.deleteFiles,
            cancelLabel: strings.dialogs.cancel,
          })
    if (confirmed) await removeTorrents(targets.map((torrent) => torrent.id), true)
  }

  // Settings → Torrents → Torrent Folder not chosen yet: the banner asks, above everything (TSUN-083 / TSUN-095).
  const { data: torrentOptions } = useTorrentOptions()
  const rootNotChosen = torrentOptions?.root.kind === "notChosen"
  const batchMenuFor = (batchTorrents: readonly Torrent[]): HeadingAction[] =>
    torrentBatchActions({
      torrents: batchTorrents,
      rules,
      ruleLabel,
      disabled: batchBusy,
      startBlocked: rootNotChosen,
      onStart: (ids) => void runBatch(() => startTorrents(ids)),
      onPause: (ids) => void runBatch(() => stopTorrents(ids)),
      onResume: (ids) => void runBatch(() => resumeTorrents(ids)),
      onStopSeeding: (ids) => void runBatch(() => stopSeedingTorrents(ids)),
      onResumeSeeding: (ids) => void runBatch(() => resumeSeedingTorrents(ids)),
      onTryAgain: (ids) => void runBatch(() => tryTorrentsAgain(ids)),
      onChooseRule: (ids, ruleId) => void runBatch(() => setTorrentRules(ids, ruleId)),
      onChooseFolder: (ids, defaultPath) => {
        void (async () => {
          try {
            const folder = await pickFolder(strings.torrents.batch.chooseFolderTitle(ids.length), defaultPath)
            if (folder) await runBatch(() => setTorrentFolders(ids, folder))
          } catch (caught) {
            setBatchError(describeDownloadError(caught))
          }
        })()
      },
      onResetFolder: (ids) => void runBatch(() => setTorrentFolders(ids, null)),
      onRemove: (removal) => void runBatch(() => removeAsTheyStand(removal)),
      onRemoveKeepingFiles: (ids) => void runBatch(() => removeKeepingFiles(ids)),
      onRemoveWithFiles: (targets) => void runBatch(() => removeWithFiles(targets)),
    })

  const removeSelectedRef = useRef<HTMLButtonElement>(null)
  const selectedRemoval = torrentRemoval(selected)
  const removeSelectedConfirm = useTwoStepConfirm({
    targetKey: selectedRemoval.confirmTarget,
    enabled: selected.length > 0 && !batchBusy,
    containerRef: removeSelectedRef,
  })
  const triggerRemoveSelected = () =>
    removeSelectedConfirm.trigger(() => void runBatch(() => removeAsTheyStand(selectedRemoval)))
  useDeleteKey(selected.length > 0 && !batchBusy ? triggerRemoveSelected : null)
  const confirmRemoveSelectedLabel = selectedRemoval.confirmLabel

  const groupActionsFor = (groupTorrents: readonly Torrent[]): HeadingAction[] => {
    const groupIds = groupTorrents.map((torrent) => torrent.id)
    const allInGroupSelected = groupIds.length > 0 && groupIds.every((id) => selection.has(id))
    const selectAction: HeadingAction = allInGroupSelected
      ? {
          label: strings.torrents.batches.deselectGroup,
          icon: X,
          inline: true,
          onSelect: () => updateSelectionState((current) => toggleTorrentGroupSelection(current, groupIds, false)),
        }
      : {
          label: strings.torrents.batches.selectGroup,
          icon: CheckCheck,
          inline: true,
          onSelect: () => updateSelectionState((current) => toggleTorrentGroupSelection(current, groupIds, true)),
        }
    return [selectAction, ...batchMenuFor(groupTorrents)]
  }

  const handleEmptyAreaClick = (event: MouseEvent<HTMLDivElement>) => {
    if (event.defaultPrevented || (selection.size === 0 && detailsId === null)) return
    const target = event.target as Element | null
    if (!target) return
    if (
      target.closest(
        '[data-select-key], [data-sticky-columns], button, a, input, select, textarea, [role="menu"], [role="menuitem"], [role="dialog"]',
      )
    ) {
      return
    }
    updateSelectionState(() => clearTorrentSelection())
  }

  // Gone from the list, its details close, and so does its files picker.
  const detailed = torrents.find((torrent) => torrent.id === detailsId) ?? null
  // With several selected, the panel shows what they have in common rather than one's details.
  useRenameKey(selected.length >= 2 ? null : (detailed?.id ?? null), selectedIds, (id) => {
    const torrent = torrents.find((candidate) => candidate.id === id)
    if (torrent && torrentRenameTarget(torrent)) setRenaming(torrent)
  })
  const filesShown = torrents.find((torrent) => torrent.id === filesOf) ?? null
  const toggleDetails = (id: number) =>
    updateSelectionState((current) =>
      current.detailsId === id
        ? { ...current, detailsId: null }
        : { ids: new Set([id]), detailsId: id, anchorId: id },
    )
  const hasSearchQuery = debouncedSearch.trim() !== ""
  const renderTorrentRow = (torrent: Torrent) => (
    <TorrentRow
      torrent={torrent}
      layout={layout}
      selected={selection.has(torrent.id)}
      selectedCount={selected.length}
      batchMenuItems={selection.has(torrent.id) && selected.length >= 2 ? batchMenuFor(selected) : null}
      startBlocked={rootNotChosen}
      detailsShown={torrent.id === detailsId}
      onRowClick={(event) =>
        updateSelectionState((current) =>
          clickTorrentRow(current, torrent.id, {
            ctrl: event.ctrlKey || event.metaKey,
            shift: event.shiftKey,
            orderedIds,
          }),
        )
      }
      onToggleDetails={() => toggleDetails(torrent.id)}
      onShowFiles={() => setFilesOf(torrent.id)}
      onRename={() => setRenaming(torrent)}
      onRemoveWithFiles={() => void removeWithFiles([torrent])}
    />
  )

  return (
    <SizeOfContext value={showSizeTotals ? torrentBytes : null}>
      <Page
        title={strings.nav.torrents}
        scrollRef={scrollRef}
        onScroll={markShown}
        actions={
          <>
            {selected.length > 0 && (
              <Button
                ref={removeSelectedRef}
                size="sm"
                variant={removeSelectedConfirm.armed ? "dangerTint" : "ghost"}
                disabled={batchBusy}
                data-tooltip={
                  removeSelectedConfirm.armed ? confirmRemoveSelectedLabel : strings.torrents.removeSelected
                }
                data-tooltip-keys={strings.shortcuts.delete}
                onClick={triggerRemoveSelected}
              >
                {removeSelectedConfirm.armed ? confirmRemoveSelectedLabel : strings.torrents.removeSelected}
              </Button>
            )}
            <Button size="sm" variant="ghost" onClick={() => showRules("torrents")}>
              <FolderTree size={14} aria-hidden />
              {strings.torrents.torrentRules}
            </Button>
          </>
        }
        top={
          (rootNotChosen || filesShown) && (
            <div className="flex min-h-0 flex-col gap-3">
              {rootNotChosen && <TorrentRootBanner />}
              {filesShown && (
                <TorrentFilesPicker
                  // A picker of its own for each torrent, starting as Settings says.
                  key={filesShown.id}
                  torrent={filesShown}
                  startFullPage={addingOptions?.pickInFullPage ?? true}
                  startBlocked={rootNotChosen}
                  onClose={() => setFilesOf(null)}
                />
              )}
            </div>
          )
        }
        viewControls={
          torrents.length > 0 && (
            <SegmentedControl
              label={strings.torrents.layouts.label}
              options={LAYOUTS}
              value={layout}
              disabled={!ready}
              onChange={(chosen) => void changeArrangement({ layout: chosen })}
            />
          )
        }
        quickSettings="torrents"
      >
        {torrents.length === 0 ? (
          <EmptyState icon={Magnet} title={strings.torrents.emptyTitle} body={strings.torrents.emptyBody}>
            <WaysToAdd ways={TORRENT_WAYS} />
          </EmptyState>
        ) : (
          <div className="flex min-h-full flex-col gap-3" onClick={handleEmptyAreaClick}>
            <div ref={bindHead} className="flex flex-col gap-3">
              <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
                <div className="flex items-center gap-2 text-fg-secondary">
                  <span className="tabular-nums">
                    {strings.torrents.count(shown.length)}
                    <SizeTotalLabel items={shown} separated />
                    {selected.length > 0 && strings.separator + strings.torrents.selectedCount(selected.length)}
                  </span>
                  {selected.length > 0 && (
                    <div className="flex items-center gap-1">
                      {!allSelected && (
                        <Button
                          size="sm"
                          variant="ghost"
                          onClick={() => updateSelectionState(() => selectAllTorrents(visibleIds))}
                        >
                          {strings.torrents.selectAll}
                        </Button>
                      )}
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() => updateSelectionState(() => clearTorrentSelection())}
                      >
                        {strings.torrents.clearSelection}
                      </Button>
                    </div>
                  )}
                </div>
                <div className="relative min-w-48 flex-1 sm:max-w-xs">
                  <Search
                    size={14}
                    aria-hidden
                    className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-fg-muted"
                  />
                  <TextInput
                    type="search"
                    aria-label={strings.torrents.searchPlaceholder}
                    placeholder={strings.torrents.searchPlaceholder}
                    value={search}
                    onChange={(event) => setSearch(event.target.value)}
                    {...middleClickClearProps(() => setSearch(""), { active: search.length > 0 })}
                    className="w-full pl-8"
                  />
                </div>
                <ArrangeControls
                  arrangement={arrangement}
                  groups={TORRENT_GROUPS}
                  sorts={TORRENT_SORTS}
                  disabled={!ready}
                  onChange={(changes) => void changeArrangement(changes)}
                />
              </div>
              {arrangeError && <StatusMessage tone="danger" {...arrangeError} />}
              {batchError && <StatusMessage tone="danger" {...batchError} />}
            </div>
            {shown.length === 0 ? (
              <div className="flex flex-wrap items-center gap-2 text-sm text-fg-muted">
                <p>{hasSearchQuery ? strings.torrents.noneInSearch : strings.torrents.noneInFilter}</p>
                {hasSearchQuery && (
                  <Button size="sm" variant="ghost" onClick={() => setSearch("")}>
                    {strings.torrents.clearSearch}
                  </Button>
                )}
              </div>
            ) : (
              // Padded so the ring of the row whose details show isn't cut off at the top. Compact's columns leave some out
              // where the list is narrow (a container query on it), and its header names them.
              <>
                <div ref={bindContainer} className="flex flex-1 flex-col gap-1.5 pt-0.5 @container">
                  {layout === "compact" && <TorrentColumnsHeader sticky />}
                  <div ref={bindList} className="flex-1">
                    {virtualized ? (
                      <VirtualGroupedListBody
                        entries={virtualEntries}
                        rows={virtualRows}
                        folds={folds}
                        groupActions={(groupItems) => groupActionsFor(groupItems.items)}
                        renderItem={renderTorrentRow}
                        stickyHeaders
                        stickyTop={stickyTop}
                        listTop={listBox.top}
                      />
                    ) : (
                      <GroupedList
                        view="torrents"
                        groups={groups}
                        grouped={grouped}
                        keyOf={(torrent) => torrent.id}
                        folds={folds}
                        groupActions={(groupItems) => groupActionsFor(groupItems.items)}
                        renderItem={renderTorrentRow}
                        stickyHeaders
                        stickyTop={stickyTop}
                      />
                    )}
                  </div>
                </div>
                <MarqueeOverlay boxRef={bindOverlay} />
              </>
            )}
          </div>
        )}
        <DetailsDock>
          {selected.length >= 2 ? (
            <TorrentBatchPanel
              selected={selected}
              busy={batchBusy}
              startBlocked={rootNotChosen}
              onRemove={(removal) => runBatch(() => removeAsTheyStand(removal))}
              onRemoveKeepingFiles={(ids) => runBatch(() => removeKeepingFiles(ids))}
              onRemoveWithFiles={(targets) => runBatch(() => removeWithFiles(targets))}
              onClearSelection={() => updateSelectionState(() => clearTorrentSelection())}
            />
          ) : (
            detailed && (
              <TorrentDetailsPanel
                torrent={detailed}
                onShowFiles={() => setFilesOf(detailed.id)}
                onHide={() => updateSelectionState((current) => ({ ...current, detailsId: null }))}
              />
            )
          )}
        </DetailsDock>
        {renaming && (
          <RenameDialog
            key={renaming.id}
            target={torrentRenameTarget(renaming)!}
            previewMove={(newName) => torrentRenameMove(renaming.id, newName)}
            onRename={async (newName, followRules) => {
              await renameTorrent(renaming.id, newName, followRules)
              await Promise.all([
                queryClient.invalidateQueries({ queryKey: queryKeys.torrents }),
                queryClient.invalidateQueries({ queryKey: queryKeys.torrentDetails }),
                queryClient.invalidateQueries({ queryKey: queryKeys.history }),
              ])
            }}
            onClose={() => setRenaming(null)}
          />
        )}
      </Page>
    </SizeOfContext>
  )
}

interface TorrentRowProps {
  torrent: Torrent
  /** How it shows: Slots, Rings or Compact. */
  layout: TorrentLayout
  selected: boolean
  selectedCount: number
  /** Multi-select menu when right-clicking any selected row while 2+ torrents are selected. */
  batchMenuItems: readonly HeadingAction[] | null
  /** True while Settings → Torrents → Torrent Folder isn't chosen yet. */
  startBlocked: boolean
  /** Whether the details panel currently displays this torrent. */
  detailsShown: boolean
  onRowClick: (event: MouseEvent<HTMLDivElement>) => void
  /** Shows its details in the panel, or hides them. */
  onToggleDetails: () => void
  /** Pick Files, or Show Files once it started: opens the files picker on it. */
  onShowFiles: () => void
  onRename: () => void
  onRemoveWithFiles: () => void
}

/** One of a torrent's actions: in its right-click menu, and on its row as an icon button, in More Actions, or in the
 * right-click menu only (`menu`). */
interface RowAction extends MenuItem {
  icon: LucideIcon
  on: "button" | "more" | "menu"
  variant?: ButtonVariant
}

/** A torrent's row: its name, what it holds or how its file list is read; before it starts, where it goes, with Pick
 * Files (the files picker) and Start; once started, Show Files in its right-click menu for several files, how far it is, its speeds, peers, ratio and time left, with Pause or Resume; why it
 * needs attention; then Show Details, Copy (its magnet link, name, hashes, folder and trackers) and Remove. A click
 * anywhere but a control shows its details too. Its right-click menu (or the menu key's, or Shift+F10's) has the
 * same actions, Copy as a submenu. As `layout` says (DESIGN.md → layout 13): Slots, a tile and its stats in slots under
 * its name; Rings, a ring in place of the tile, and its stats as chips; Compact, one line in the list's columns, with
 * how far it is as a pill and what needs saying under it. In each, its bar runs along the card's bottom edge
 * (`TorrentEdgeBar`): its pieces while it downloads, else how far it's checked or moved (not in Rings, whose ring says
 * it). */
function TorrentRow({
  torrent,
  layout,
  selected,
  selectedCount,
  batchMenuItems,
  startBlocked,
  detailsShown,
  onRowClick,
  onToggleDetails,
  onShowFiles,
  onRename,
  onRemoveWithFiles,
}: TorrentRowProps) {
  const [actionError, setActionError] = useState<ErrorDescription | null>(null)
  const { previewFile, explainRule } = useAppActions()
  const doubleClick = useDoubleClickAction()
  const doubleClickKey = `torrent:${torrent.id}`
  const launchWarning = doubleClick.armedWarning(doubleClickKey)
  const copies = useTorrentCopies(torrent)
  const menu = useContextMenu()
  const remove = useRemoveTorrents()
  const progress = useTorrentProgress(torrent)
  const reading = torrent.state === "gettingFileList"
  const now = useNowEverySecond(reading && torrent.readingSince !== null)
  const title = torrentTitle(torrent)
  const contents = torrentContents(torrent)
  const video = torrent.video
  const pickable = picksFiles(torrent)
  const started = hasStarted(torrent)
  const unfinished = isUnfinished(torrent)
  const destination = torrent.destination ?? undefined
  const hold = torrentHold(torrent)
  const filesChanged = filesChangedNotice(torrent)
  const canOpen = canOpenOrPreviewTorrent(torrent)
  const openBuiltInPreview = () => previewFile({ kind: "torrent", torrentId: torrent.id, fileIndex: null })

  const act = (action: () => Promise<unknown>) => {
    setActionError(null)
    action().catch((error: unknown) => setActionError(describeDownloadError(error)))
  }
  const restart = () => restartTorrent(torrent.id)
  const locateFiles = async () => {
    const folder = await pickFolder(
      strings.torrents.locateFilesTitle,
      torrent.downloadFolder ?? torrentFolder(torrent) ?? undefined,
    )
    if (folder) await locateTorrentFiles(torrent.id, folder)
  }
  const { data: rules } = useFolderRules()
  const ruleLabel = useRuleLabel()
  const destinationInfo = torrentDestinationInfo(torrent, rules, ruleLabel)
  const moves = useTorrentMoves(torrent, act)

  const actions: RowAction[] = [
    ...(pickable
      ? [
          {
            // Its files are ticked in the files picker, which this opens.
            label: strings.postFiles.pickFiles,
            icon: ListChecks,
            on: "button" as const,
            onSelect: onShowFiles,
          },
        ]
      : started && showsFiles(torrent)
        ? [{ label: strings.torrents.showFiles, icon: Files, on: "menu" as const, onSelect: onShowFiles }]
        : []),
    ...(torrent.state === "ready" || (reading && !torrent.startWhenRead)
      ? [
          {
            label: torrent.lastDownload ? strings.torrents.downloadAgain : strings.torrents.start,
            icon: Download,
            on: "button" as const,
            variant: "secondary" as const,
            disabled: startBlocked,
            tooltip: startBlocked ? strings.torrents.startNeedsRoot : undefined,
            onSelect: () => act(() => startTorrent(torrent.id)),
          },
        ]
      : []),
    ...(canStop(torrent)
      ? [
          {
            label: strings.torrents.pause,
            icon: Pause,
            on: "button" as const,
            variant: "secondary" as const,
            onSelect: () => act(() => stopTorrent(torrent.id)),
          },
        ]
      : []),
    ...(torrent.state === "stopped"
      ? [
          {
            label: strings.torrents.resume,
            icon: Play,
            on: "button" as const,
            variant: "secondary" as const,
            onSelect: () => act(() => resumeTorrent(torrent.id)),
          },
        ]
      : []),
    ...(torrent.state === "seeding"
      ? [
          {
            label: strings.torrents.stopSeeding,
            icon: CircleStop,
            on: "button" as const,
            variant: "secondary" as const,
            onSelect: () => act(() => stopSeeding(torrent.id)),
          },
        ]
      : []),
    ...(canResumeSeeding(torrent)
      ? [
          {
            label: strings.torrents.resumeSeeding,
            icon: Play,
            on: "button" as const,
            variant: "secondary" as const,
            onSelect: () => act(() => resumeSeeding(torrent.id)),
          },
        ]
      : []),
    ...(canLocateFiles(torrent)
      ? [
          {
            label: strings.torrents.locateFiles,
            icon: FolderSearch,
            on: "button" as const,
            variant: "secondary" as const,
            onSelect: () => act(locateFiles),
          },
        ]
      : []),
    ...(canTryAgain(torrent)
      ? [
          {
            label: strings.torrents.tryAgain,
            icon: RefreshCw,
            on: "button" as const,
            variant: "secondary" as const,
            onSelect: () => act(() => tryTorrentAgain(torrent.id)),
          },
        ]
      : []),
    ...(canOpen
      ? [
          {
            label: strings.torrents.preview,
            icon: Eye,
            on: "button" as const,
            variant: "secondary" as const,
            onSelect: openBuiltInPreview,
          },
          {
            label: strings.torrents.openFile,
            icon: Play,
            on: "button" as const,
            onSelect: () => act(() => openTorrent(torrent.id)),
          },
          {
            label: strings.torrents.showInFolder,
            icon: FolderOpen,
            on: "button" as const,
            onSelect: () => act(() => showTorrentInFolder(torrent.id)),
          },
        ]
      : []),
    {
      label: detailsShown ? strings.tiles.hideDetails : strings.torrents.showDetails,
      icon: detailsShown ? PanelBottomClose : PanelBottomOpen,
      on: "more",
      onSelect: onToggleDetails,
    },
  ]
  const renameTarget = torrentRenameTarget(torrent)
  const removals: RowAction[] = [
    ...(renameTarget
      ? [
          {
            label: renameTarget.kind === "file" ? strings.rename.renameFile : strings.rename.renameFolder,
            icon: Pencil,
            on: "more" as const,
            onSelect: onRename,
          },
        ]
      : []),
    ...(canRestart(torrent)
      ? [
          {
            label: strings.torrents.restart,
            icon: RotateCcw,
            on: "more" as const,
            confirmLabel: strings.torrents.confirmRestart,
            confirmTarget: `restart-torrent:${torrent.id}`,
            onSelect: () => act(restart),
          },
        ]
      : []),
    // An unfinished torrent goes with its files, after a second click; any other keeps them, with Undo.
    ...(unfinished
      ? [
          {
            label: strings.torrents.removeWithFiles,
            icon: Trash2,
            on: "button" as const,
            danger: true,
            confirmLabel: strings.torrents.confirmRemoveWithFiles(1),
            confirmTarget: `remove-with-files:${torrent.id}`,
            onSelect: () => act(() => removeTorrents([torrent.id], true)),
          },
        ]
      : []),
    {
      label: started ? strings.torrents.removeKeepingFiles : strings.torrents.remove,
      icon: Trash2,
      on: unfinished ? "more" : "button",
      danger: true,
      onSelect: () => act(() => remove([torrent.id])),
    },
    ...(started && !unfinished
      ? [
          {
            label: strings.torrents.removeWithFiles,
            icon: Trash2,
            on: "more" as const,
            danger: true,
            onSelect: onRemoveWithFiles,
          },
        ]
      : []),
  ]

  const readingLead = reading ? (
    <p className="flex min-w-0 items-center gap-1.5 text-xs text-fg-secondary tabular-nums">
      {torrent.readingSince !== null && <Loader2 size={12} className="shrink-0 animate-spin" />}
      <span className="truncate">
        {joinDetails([
          readingStatus(torrent.readingSince, now),
          torrent.startWhenRead && strings.torrents.startsWhenRead,
        ])}
      </span>
    </p>
  ) : null
  const compactLead =
    readingLead ?? (!started && contents && <p className="truncate text-xs text-fg-secondary tabular-nums">{contents}</p>)
  const warnsDownloaded = Boolean(torrent.lastDownload) && !started
  const placing = Boolean(video) && torrent.state === "ready"
  const waitingForRoot = torrent.state === "ready" && torrent.startWhenRead && startBlocked
  const problem = torrent.state === "needsAttention" ? torrent.problem : null
  const refused = torrent.state === "downloading" ? (progress?.refused ?? null) : null
  const hasEdgeBar = torrentHasEdgeBar(torrent, progress, layout === "rings")
  const hasPickedMismatch = Boolean(placing && destination?.pickedMismatch)
  const hasBanners = Boolean(
    warnsDownloaded ||
      hasPickedMismatch ||
      waitingForRoot ||
      hold ||
      filesChanged ||
      problem ||
      refused ||
      torrent.unpackProblem ||
      launchWarning ||
      actionError,
  )
  const chooseReadyFolder = () => {
    void pickFolder(strings.preview.chooseFolderTitle, torrent.folder ?? destination?.folder ?? undefined).then(
      (folder) => {
        if (folder) act(() => setTorrentFolder(torrent.id, folder))
      },
    )
  }
  const readyRuleItems: MenuItem[] | null = rules
    ? [
        ...ruleChoices(rules, ruleLabel, (ruleId) => act(() => setTorrentRule(torrent.id, ruleId)), {
          prioritizeTorrents: true,
        }),
        ...(torrent.ruleId
          ? [
              {
                label: strings.preview.matchingRules,
                icon: Undo2,
                separatorBefore: true,
                onSelect: () => act(() => setTorrentRule(torrent.id, null)),
              },
            ]
          : []),
      ]
    : null
  const readyResetItems: MenuItem[] = placing
    ? [
        ...(torrent.folder
          ? [
              {
                label: strings.preview.usualFolder,
                icon: Undo2,
                onSelect: () => act(() => setTorrentFolder(torrent.id, null)),
              },
            ]
          : []),
        ...(torrent.ruleId
          ? [
              {
                label: strings.preview.matchingRules,
                icon: Undo2,
                onSelect: () => act(() => setTorrentRule(torrent.id, null)),
              },
            ]
          : []),
      ]
    : []
  const readyContextMoveItems: ContextMenuItem[] = placing
    ? [
        { label: strings.preview.chooseFolder, icon: FolderPen, onSelect: chooseReadyFolder },
        ...(readyRuleItems && readyRuleItems.length > 0
          ? [{ label: strings.preview.applyRule, icon: FolderTree, items: readyRuleItems }]
          : []),
        ...readyResetItems,
      ]
    : []
  const destinationLine = placing ? (
    <DestinationLine
      destination={destination}
      chosenFolder={torrent.folder}
      onChoose={(folder) => act(() => setTorrentFolder(torrent.id, folder))}
      chosenRuleId={torrent.ruleId}
      onChooseRule={(ruleId) => act(() => setTorrentRule(torrent.id, ruleId))}
      prioritizeTorrents
    />
  ) : null
  const banners = (
    <>
      {warnsDownloaded && torrent.lastDownload && (
        <StatusMessage
          tone="warning"
          message={strings.preview.alreadyDownloaded(
            formatDay(torrent.lastDownload.downloadedAt),
            torrent.lastDownload.preset,
          )}
        />
      )}
      {hasPickedMismatch && <PickedRuleWarning destination={destination} />}
      {waitingForRoot && <StatusMessage tone="neutral" message={strings.torrents.startsWhenRootChosen} />}
      {hold && <StatusMessage tone="neutral" message={hold} />}
      {filesChanged && <StatusMessage tone="warning" message={strings.torrents.filesChanged} detail={filesChanged} />}
      {problem && <StatusMessage tone="danger" {...describeTorrentError(problem)} />}
      {refused && <StatusMessage tone="warning" {...describeTorrentError(refused)} />}
      {torrent.unpackProblem && <StatusMessage tone="danger" {...describeDownloadError(torrent.unpackProblem)} />}
      {launchWarning && <StatusMessage tone="warning" message={launchWarning} />}
      {actionError && <StatusMessage tone="danger" {...actionError} />}
    </>
  )
  const buttonSize = layout === "compact" ? "iconSm" : "icon"
  const moreActions: MenuItem[] = [
    ...actions.filter((action) => action.on === "more"),
    ...removals.filter((action) => action.on === "more" && !action.danger),
    ...readyResetItems,
    ...copies.map((item) => ({ ...item, group: strings.torrents.copy.label })),
    explainRuleMenuItem(explainRule, { kind: "torrent", id: torrent.id }),
    ...removals.filter((action) => action.on === "more" && action.danger),
  ]
  const buttons = (
    <div className={classes("flex shrink-0 flex-nowrap items-center justify-end", layout === "compact" ? "gap-0.5" : "gap-1")}>
      <RowButtons actions={actions} layout={layout} />
      {layout === "compact" && placing && (
        <>
          <IconButton
            label={strings.preview.chooseFolder}
            tooltip={
              destinationInfo
                ? `${strings.preview.chooseFolder}\n${destinationInfo.folder}`
                : strings.preview.chooseFolder
            }
            icon={FolderPen}
            iconClassName={torrent.folder ? "text-accent" : undefined}
            size="iconSm"
            variant="ghost"
            onClick={chooseReadyFolder}
          />
          {readyRuleItems && readyRuleItems.length > 0 && (
            <Menu
              label={strings.preview.applyRule}
              tooltip={
                destinationInfo?.source
                  ? `${strings.preview.applyRule}\n${destinationInfo.source}`
                  : strings.preview.applyRule
              }
              icon={FolderTree}
              iconClassName={torrent.ruleId ? "text-accent" : undefined}
              size="iconSm"
              items={readyRuleItems}
            />
          )}
        </>
      )}
      <RowButtons actions={removals} layout={layout} />
      {moreActions.length > 0 && <Menu label={strings.torrents.moreActions} size={buttonSize} items={moreActions} />}
    </div>
  )
  const itemMenuItems = (): ContextMenuItem[] => [
    ...actions,
    ...moves.menuItems,
    ...readyContextMoveItems,
    ...(copies.length > 0 ? [{ label: strings.torrents.copy.label, icon: ClipboardCopy, items: copies }] : []),
    moreExplainSubmenu(explainRule, { kind: "torrent", id: torrent.id }),
    ...removals,
  ]
  const contextMenu = menu.at && (
    <ContextMenu
      label={batchMenuItems ? strings.torrents.batch.menu(selectedCount) : strings.tiles.menu(title)}
      items={batchMenuItems ? withThisItem(batchMenuItems, itemMenuItems()) : itemMenuItems()}
      at={menu.at}
      onClose={menu.close}
    />
  )
  const cardEvents = {
    // A click focuses it, for F2, though Tab goes past it.
    tabIndex: canOpen ? 0 : -1,
    onClick: (event: MouseEvent<HTMLDivElement>) => {
      if (event.detail < 2 && !onAControl(event.target)) onRowClick(event)
    },
    onDoubleClick: (event: MouseEvent<HTMLDivElement>) => {
      if (!canOpen || onAControl(event.target)) return
      doubleClick.trigger({
        targetKey: doubleClickKey,
        classification: classifyTorrent(torrent),
        onInApp: openBuiltInPreview,
        onSystem: () => act(() => openTorrent(torrent.id)),
        onFolder: () => act(() => showTorrentInFolder(torrent.id)),
      })
    },
    onBlur: doubleClick.onBlurDisarm(doubleClickKey),
    onMouseDown: (event: MouseEvent<HTMLDivElement>) => {
      if ((event.shiftKey || (canOpen && (event.detail > 1 || event.button === 1))) && !onAControl(event.target)) {
        event.preventDefault()
      }
    },
    onAuxClick: (event: MouseEvent<HTMLDivElement>) => {
      if (canOpen && event.button === 1 && !onAControl(event.target)) {
        event.preventDefault()
        openBuiltInPreview()
      }
    },
    onContextMenu: menu.onContextMenu,
    onKeyDown: (event: Parameters<typeof menu.openFromKey>[0]) => {
      if (canOpen && event.key === " " && !event.altKey && !event.ctrlKey && !event.metaKey && !onAControl(event.target)) {
        event.preventDefault()
        openBuiltInPreview()
        return
      }
      menu.openFromKey(event)
    },
  }
  const focusable = canOpen ? "focus-visible:outline-2 focus-visible:outline-accent" : "outline-none"

  if (layout === "compact") {
    return (
      <Card
        selected={selected}
        aria-selected={selected}
        data-selected={selected ? "true" : undefined}
        data-select-key={String(torrent.id)}
        className={classes(
          "relative flex flex-col transition-colors",
          hasEdgeBar && "pb-[var(--progress-bar-height,4px)]",
          focusable,
        )}
        {...cardEvents}
      >
        <div
          data-tooltip={destinationInfo?.tooltip}
          className={classes(TORRENT_COLUMNS, "py-0.5 pr-3 pl-4")}
        >
          <TorrentHealthDot torrent={torrent} progress={progress} />
          <TorrentKindIcon torrent={torrent} />
          {started ? <TorrentProgressPill torrent={torrent} progress={progress} /> : <span />}
          {started ? (
            <>
              <TorrentCompactName torrent={torrent} title={title} />
              <TorrentColumnCells torrent={torrent} progress={progress} />
            </>
          ) : (
            <div className="col-[4/-2] flex min-w-0 items-center gap-3">
              <div className="min-w-0 flex-1">
                <TorrentCompactName torrent={torrent} title={title} />
              </div>
              {compactLead && <div className="shrink-0">{compactLead}</div>}
            </div>
          )}
          {buttons}
        </div>
        {hasBanners && <div className="flex flex-col gap-1.5 pr-3 pb-2 pl-[100px]">{banners}</div>}
        <TorrentEdgeBar torrent={torrent} progress={progress} />
        {contextMenu}
      </Card>
    )
  }
  const nameDetails = layout === "rings" ? "all" : "tracker"
  return (
    <Card
      selected={selected}
      aria-selected={selected}
      data-selected={selected ? "true" : undefined}
      data-select-key={String(torrent.id)}
      className={classes(
        "relative flex flex-col gap-2 transition-colors",
        hasEdgeBar ? "px-3 pt-3 pb-[calc(0.75rem+var(--progress-bar-height,4px))]" : "p-3",
        focusable,
      )}
      {...cardEvents}
    >
      <div className="flex items-center gap-3">
        {layout === "rings" ? (
          <TorrentRing torrent={torrent} progress={progress} />
        ) : (
          <TorrentTile torrent={torrent} progress={progress} />
        )}
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <TorrentNameLine
            torrent={torrent}
            title={title}
            details={nameDetails}
            showKind={torrentNameShowsKind(torrent, progress, nameDetails)}
            unstarted={!started && !reading}
          />
          {started ? (
            layout === "rings" ? (
              <TorrentChips torrent={torrent} progress={progress} />
            ) : (
              <TorrentStatSlots torrent={torrent} progress={progress} />
            )
          ) : (
            readingLead
          )}
          {destinationLine}
        </div>
        {buttons}
      </div>
      {hasBanners && <div className="flex flex-col gap-1.5">{banners}</div>}
      <TorrentEdgeBar torrent={torrent} progress={progress} piecesOnly={layout === "rings"} />
      {contextMenu}
    </Card>
  )
}

/** A row's actions shown as icon buttons. */
function RowButtons({ actions, layout }: { actions: readonly RowAction[]; layout: TorrentLayout }) {
  return actions
    .filter((action) => action.on === "button")
    .map((action) => <RowButton key={action.label} action={action} layout={layout} />)
}

/** One of them. With `confirmLabel`, the first click arms it in danger red and says so; the second does it. */
function RowButton({ action, layout }: { action: RowAction; layout: TorrentLayout }) {
  const { label, tooltip, icon, disabled, confirmLabel, confirmTarget, onSelect } = action
  const buttonRef = useRef<HTMLButtonElement>(null)
  const confirm = useTwoStepConfirm({
    targetKey: confirmTarget ?? label,
    enabled: Boolean(confirmLabel) && !disabled,
    containerRef: buttonRef,
  })
  useEffect(() => {
    if (confirm.armed) showTooltipNow(buttonRef.current)
  }, [confirm.armed])
  return (
    <IconButton
      ref={buttonRef}
      label={confirm.armed && confirmLabel ? confirmLabel : (tooltip ?? label)}
      icon={icon}
      size={layout === "compact" ? "iconSm" : "icon"}
      variant={confirm.armed ? "dangerTint" : torrentRowButtonVariant(layout, action.variant)}
      disabled={disabled}
      onClick={() => (confirmLabel ? confirm.trigger(onSelect) : onSelect())}
    />
  )
}

/** Removes torrents, keeping their files, then offers for a few seconds to put them back as they were. */
function useRemoveTorrents(): (ids: number[]) => Promise<void> {
  const offerUndo = useOfferUndo()
  return async (ids) => {
    const removed = await removeTorrents(ids)
    if (removed > 0) {
      offerUndo({
        message: strings.torrents.removed(removed),
        undo: restoreRemovedTorrents,
        describeError: describeDownloadError,
      })
    }
  }
}
