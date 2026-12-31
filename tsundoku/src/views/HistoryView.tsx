import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react"
import { middleClickClearProps } from "../middleClickClear"
import { useQueryClient, type QueryClient } from "@tanstack/react-query"
import {
  BarChart3,
  Calendar,
  ChevronDown,
  Download,
  ExternalLink,
  Eye,
  FileSpreadsheet,
  FileText,
  Film,
  FolderInput,
  FolderSearch,
  FolderOpen,
  Globe,
  History,
  Images,
  Link,
  PanelBottomClose,
  PanelBottomOpen,
  Pencil,
  Play,
  RotateCcw,
  Search,
  SlidersHorizontal,
  Trash2,
  TriangleAlert,
  X,
} from "lucide-react"
import {
  chooseHistoryExportPath,
  confirmWithUser,
  countHistoryFolders,
  exportHistoryFile,
  exportHistoryLinks,
  forgetVideo,
  forgetVideos,
  getHistoryIds,
  keptThumbnailUrl,
  locateHistoryFiles,
  moveHistoryFiles,
  openDownload,
  openDownloadFile,
  openWebPage,
  pickFolder,
  queryKeys,
  renameHistoryItem,
  showDownloadFileInFolder,
  showDownloadInFolder,
  showVideosInFolders,
} from "../api"
import type { DownloadKind } from "../bindings/DownloadKind"
import type { FileState } from "../bindings/FileState"
import type { HistoryAlias } from "../bindings/HistoryAlias"
import type { HistoryExportFormat } from "../bindings/HistoryExportFormat"
import type { HistoryFile } from "../bindings/HistoryFile"
import type { HistoryOrigin } from "../bindings/HistoryOrigin"
import type { HistoryQuery } from "../bindings/HistoryQuery"
import type { HistoryVideo } from "../bindings/HistoryVideo"
import type { MovedFiles } from "../bindings/MovedFiles"
import type { PastDownload } from "../bindings/PastDownload"
import { useChapters } from "../chapters"
import { useCopy, useCopyLink } from "../copyLink"
import { ArrangeControls, GroupHeading } from "../components/ArrangedList"
import { Button } from "../components/Button"
import { Card } from "../components/Card"
import { ContextMenu, type ContextMenuItem } from "../components/ContextMenu"
import { DetailsDock } from "../components/DetailsDock"
import { EmptyState } from "../components/EmptyState"
import { HistoryDatePopover } from "../components/HistoryDatePopover"
import { ExpandToggle } from "../components/LinkButton"
import { SelectInput, TextInput } from "../components/Field"
import { IconButton } from "../components/IconButton"
import { ImagesBadge } from "../components/ImagesBadge"
import { ItemTile, ItemTiles, type TilePlace } from "../components/ItemTiles"
import { TileLabel } from "../components/MediaTiles"
import { Menu, type MenuItem } from "../components/Menu"
import { MenuButton } from "../components/MenuButton"
import { Page } from "../components/Page"
import { PickerViewControls } from "../components/PickerViewControls"
import { RenameDialog } from "../components/RenameDialog"
import { SegmentedControl } from "../components/SegmentedControl"
import { StickyGroupBreadcrumb } from "../components/StickyGroupBreadcrumb"
import { StatusMessage, type StatusTone } from "../components/StatusMessage"
import { StorageInsightsDialog } from "../components/StorageInsightsDialog"
import { classes } from "../components/styles"
import { Thumbnail } from "../components/Thumbnail"
import { CreatorThumbnail } from "../components/CreatorThumbnail"
import { ListingPicture } from "../components/ListingPicker"
import { historyCreatorPicture } from "../creatorPictures"
import { knownTileShapes } from "../masonryLayout"
import { historyGalleryInfo } from "../multiImagePreview"
import { historyDownloadMirrors, sanitizeMirrorUrlForDisplay } from "../mirrors"
import { onAControl } from "../queueItems"
import { historyRenameTarget } from "../rename"
import { useRenameKey } from "../shortcuts"
import { describeHistoryError, type ErrorDescription } from "../errors"
import { groupPath } from "../arrange"
import { useFoldedGroups } from "../foldedGroups"
import { formatBytes, formatContents, formatDay, formatDuration, joinDetails } from "../format"
import { dateBounds, formatCustomDateSummary, type DateBounds, type DateRange } from "../historyDates"
import {
  buildActiveFilterChips,
  countSecondaryFilters,
  hasAnyActiveFilter,
  type FileStateChoice,
  type HistoryFilterChipId,
  type HistoryOriginTab,
} from "../historyFilters"
import {
  formatHistorySizeSummary,
  HISTORY_GROUPS,
  HISTORY_SORTS,
  historyBatchMenuItems,
  historyChapters,
  historyEntries,
  historyExportButtonLabel,
  historyExportFilename,
  historyGroups,
  type HistoryEntry,
} from "../historyList"
import { type HistoryTarget, useAppActions } from "../navigation"
import { explainRuleMenuItem, moreExplainSubmenu } from "../explainRule"
import { withThisItem } from "../thisItemMenu"
import { columnsFor, TILE_GAP, tileWidthIn } from "../pickerLayout"
import { classifyFileName, classifyHistoryVideo, useDoubleClickAction } from "../doubleClickAction"
import {
  useDownloadFiles,
  useHistory,
  useHistoryArrangement,
  useHistoryDataSize,
  useHistoryFilters,
  useHistoryGroups,
  useHistoryInsights,
  useHistorySize,
  usePickerLayout,
  useVideoDownloads,
  useWatchedSources,
} from "../queries"
import { strings } from "../strings"
import { useShownRow } from "../tileRows"
import { confirmTargetForIds, useTwoStepConfirm } from "../twoStepConfirm"
import { useMarqueeSelection } from "../marqueeSelection"
import { MarqueeOverlay } from "../components/MarqueeOverlay"
import { useContextMenu } from "../useContextMenu"
import { useDebouncedValue } from "../useDebouncedValue"
import { useOfferToast } from "../undo"
import { activeLinearStickyHeading } from "../virtualGroups"
import { useToggledIds, useVirtualRows } from "../virtualRows"
import { sourceLabels } from "../watchedSources"
import { DOWNLOAD_KINDS } from "./rules/ruleLabels"
import { SiteIcon } from "../components/SiteIcon"
import { SiteThumbnail } from "../components/SiteThumbnail"

const text = strings.history

/** Showing more folders than this asks first, since each opens a window. */
const FOLDERS_WITHOUT_ASKING = 5

/** A row's height before it's measured: a card with a 112 px thumbnail, and the 12 px under it (`pb-3`). */
const ROW_ESTIMATE = 102
/** A group's heading's height before it's measured, with the space around it. */
const HEADING_ESTIMATE = 40
/** How far past each edge of the screen rows are drawn, in pixels. */
const OVERSCAN = 600
/** How close to the end of what's read, in pixels, the list reads the next page. */
const LOAD_AHEAD = 3000
/** How many lines of pictures a block of the list holds in Masonry and Gallery: a block is drawn whole, and Masonry's
 * columns start again level at each. */
const LINES_PER_BLOCK = 4
/** The room around a block's pictures, for their focus outline (`ItemTiles`' `p-1`), in pixels. */
const TILES_PADDING = 8

/**
 * Every video downloaded, newest first, with search, filters, grouping and sorting, as rows (List) or pictures (Masonry,
 * Gallery), chosen in the header so the choice stays in sight. The history is read a page at a time as the list
 * scrolls, grouped and sorted by the core, and only what's on screen is drawn, so a history of thousands stays quick.
 * Grouped, the sidebar lists the groups as chapters, and going to one reads the history up to it. Which rows are
 * expanded is kept here, so a row scrolled away and back keeps its lists open. Opened from a watched source (`target`),
 * it shows only that source's items, and from a badge on a web page, only what its search finds.
 */
export function HistoryView({ target = null }: { target?: HistoryTarget | null }) {
  const queryClient = useQueryClient()
  const { data: watchedSources = [] } = useWatchedSources()
  const watchedLabels = sourceLabels(watchedSources)
  const [watchedSource, setWatchedSource] = useState<number | null>(target?.watchedSource ?? null)
  const [renaming, setRenaming] = useState<HistoryVideo | null>(null)
  const [origin, setOrigin] = useState<HistoryOrigin | null>(null)
  const [search, setSearch] = useState(target?.search?.text ?? "")
  const [site, setSite] = useState<string | null>(null)
  const [preset, setPreset] = useState<string | null>(null)
  const [kind, setKind] = useState<DownloadKind | null>(null)
  const [files, setFiles] = useState<FileState | null>(null)
  const [folder, setFolder] = useState<{ key: string; label: string } | null>(null)
  const [filtersOpen, setFiltersOpen] = useState(false)
  const [datePopoverOpen, setDatePopoverOpen] = useState(false)
  const dateButtonRef = useRef<HTMLButtonElement>(null)
  const [insightsOpen, setInsightsOpen] = useState(false)
  const [dates, setDates] = useState<{ range: DateRange; from: string; to: string; bounds: DateBounds }>({
    range: "any",
    from: "",
    to: "",
    bounds: { from: null, until: null },
  })
  const { arrangement, ready, change: changeArrangement, error: arrangeError } = useHistoryArrangement()
  const { group, sort, descending } = arrangement
  // The search runs once typing pauses rather than on every key.
  const settledSearch = useDebouncedValue(search.trim(), 250)
  const query: HistoryQuery = {
    origin,
    search: settledSearch || null,
    site,
    preset,
    kind,
    files,
    downloadedFrom: dates.bounds.from,
    downloadedUntil: dates.bounds.until,
    watchedSource,
    folder: folder?.key ?? null,
    group,
    sort,
    descending,
  }
  const queryKey = JSON.stringify(query)
  const { data, hasNextPage, isFetchingNextPage, fetchNextPage, isPlaceholderData: pagesAreOld } = useHistory(query)
  const { data: groupCounts, isPlaceholderData: groupsAreOld } = useHistoryGroups(query)
  const { data: filters } = useHistoryFilters()
  const { data: size, isPlaceholderData: sizeIsOld } = useHistorySize(query)
  const { data: insights, isLoading: insightsLoading } = useHistoryInsights(query, insightsOpen)
  const { data: ownData } = useHistoryDataSize()
  const { layout, change: changeLayout } = usePickerLayout("history")
  const tiles = layout.view === "list" ? null : layout.view
  const secondaryFilterCount = countSecondaryFilters({
    site,
    preset,
    kind,
    watchedSource,
    dates,
    files,
    folder,
  })
  const hasActiveFilters = hasAnyActiveFilter({
    origin,
    search,
    site,
    preset,
    kind,
    watchedSource,
    dates,
    files,
    folder,
  })
  const isFiltered = origin !== null || query.search !== null || secondaryFilterCount > 0

  // The dates are worked out when they're picked, so the query doesn't change while the view is open.
  const changeDates = (range: DateRange, from = dates.from, to = dates.to) =>
    setDates({ range, from, to, bounds: dateBounds(range, new Date(), from, to) })
  const clearSecondaryFilters = () => {
    setSite(null)
    setPreset(null)
    setKind(null)
    setWatchedSource(null)
    setDates({ range: "any", from: "", to: "", bounds: { from: null, until: null } })
    setFiles(null)
    setFolder(null)
    setDatePopoverOpen(false)
  }
  const clearFilters = () => {
    setOrigin(null)
    setSearch("")
    clearSecondaryFilters()
  }
  const activeChips = buildActiveFilterChips(
    { site, preset, kind, watchedSource, dates, files, folder },
    {
      filterLabels: text.filterLabels,
      siteName: filters?.sites.find((option) => option.site === site)?.siteName,
      kindLabel: kind ? text.kinds[kind] : null,
      sourceLabel: watchedSource !== null ? watchedLabels.get(watchedSource) : null,
      dateLabel: text.dateRanges[dates.range],
      customDateLabels: text.datePicker,
      fileLabel: files ? text.fileStates[files] : null,
    },
  )
  const removeChip = (id: HistoryFilterChipId) => {
    switch (id) {
      case "site":
        setSite(null)
        break
      case "preset":
        setPreset(null)
        break
      case "kind":
        setKind(null)
        break
      case "source":
        setWatchedSource(null)
        break
      case "dates":
        changeDates("any", "", "")
        break
      case "files":
        setFiles(null)
        break
      case "folder":
        setFolder(null)
        break
    }
  }
  const dateButtonSummary =
    dates.range === "custom"
      ? formatCustomDateSummary(dates.from, dates.to, text.datePicker)
      : text.dateRanges[dates.range]
  const videos = useMemo(() => uniqueVideos(data?.pages.flatMap((page) => page.videos) ?? []), [data])
  const total = data?.pages[0]?.total
  const [openFiles, toggleFiles] = useToggledIds()
  const [openDownloads, toggleDownloads] = useToggledIds()
  const [openMirrors, toggleMirrors] = useToggledIds()

  const head = useRef<HTMLDivElement>(null)
  const list = useRef<HTMLDivElement>(null)
  // Where the list starts in the scrolled content, under the toolbar, which wraps at narrow widths, and how wide it
  // is: read whenever either's size changes, which also happens once as soon as they're observed.
  const [listBox, setListBox] = useState({ top: 0, width: 0 })

  // Grouped, the groups' counts place each group's videos among those read: only while both answer the same query
  // (neither is the last query's, kept while the new one is read) and agree on how many there are. Meanwhile the list
  // keeps what it showed.
  // The last query's groups, kept while this one's are read, belong to its grouping, which may not be this one.
  const groupsShown = useMemo(
    () => (group === "none" || !groupCounts || groupsAreOld ? null : historyGroups(group, groupCounts)),
    [group, groupCounts, groupsAreOld],
  )
  const inStep =
    group === "none" ||
    (groupsShown !== null && !pagesAreOld && groupsShown.reduce((sum, shown) => sum + shown.count, 0) === total)
  const folds = useFoldedGroups("history")
  const tileColumns = columnsFor(listBox.width - TILES_PADDING, layout.size)
  const perBlock = tiles === "gallery" ? tileColumns * LINES_PER_BLOCK : tiles === "masonry" ? Number.POSITIVE_INFINITY : null
  const builtEntries = useMemo(
    () => (inStep ? historyEntries({ videos, groups: groupsShown, folded: folds.collapsed, perBlock }) : null),
    [inStep, videos, groupsShown, folds.collapsed, perBlock],
  )
  const [lastEntries, setLastEntries] = useState<HistoryEntry[]>([])
  if (builtEntries && builtEntries !== lastEntries) setLastEntries(builtEntries)
  const entries = builtEntries ?? lastEntries
  const entryKeys = useMemo(() => entries.map((entry) => entry.key), [entries])

  // Gallery cuts the pictures to squares when they're all posts, else to 16:9; Masonry is guessed at 16:9 until drawn.
  const galleryRatio = videos.length > 0 && videos.every((video) => video.post !== null) ? 1 : 16 / 9
  const lineHeight = tileWidthIn(listBox.width - TILES_PADDING, tileColumns) / galleryRatio + TILE_GAP
  const estimate = useCallback(
    (index: number) => {
      const entry = entries[index]
      if (entry.kind === "heading") return HEADING_ESTIMATE
      if (entry.kind === "row") return ROW_ESTIMATE
      return Math.ceil(entry.videos.length / tileColumns) * lineHeight + TILES_PADDING
    },
    [entries, tileColumns, lineHeight],
  )

  // Going to a group not read yet reads the history up to it, for that query only.
  const [readTarget, setReadTarget] = useState({ queryKey, upTo: 0 })
  const readUpTo = readTarget.queryKey === queryKey ? readTarget.upTo : 0
  const chapters = useMemo(() => (groupsShown && inStep ? historyChapters(groupsShown) : []), [groupsShown, inStep])
  const { scrollRef: scroller, markShown } = useChapters({
    view: "history",
    chapters,
    reveal: (id) => {
      const shown = groupsShown?.find((candidate) => groupPath("", candidate.key) === id)
      if (shown) setReadTarget({ queryKey, upTo: shown.start + 1 })
    },
    // Asked after the list is laid out, never while it's drawn.
    place: (id) => {
      const index = entries.findIndex((entry) => entry.kind === "heading" && entry.chapter === id)
      const start = index === -1 ? undefined : rows.layout.starts[index]
      if (start === undefined) return null
      const topPad = index > 0 ? 8 : 0
      return start + listBox.top + topPad
    },
  })

  useEffect(() => {
    if (!head.current || !list.current) return
    const observer = new ResizeObserver(() => {
      if (!scroller.current || !list.current) return
      const box = list.current.getBoundingClientRect()
      const top = box.top - scroller.current.getBoundingClientRect().top + scroller.current.scrollTop
      setListBox({ top: Math.round(top), width: box.width })
    })
    observer.observe(head.current)
    observer.observe(list.current)
    return () => observer.disconnect()
  }, [scroller])

  const rows = useVirtualRows({
    keys: entryKeys,
    scroller,
    offset: listBox.top,
    estimate,
    overscan: OVERSCAN,
  })
  const pinnedHeading =
    group !== "none"
      ? activeLinearStickyHeading(
          entries,
          rows.layout.starts,
          rows.layout.total,
          listBox.top,
          rows.scrollTop,
          (index) => (index > 0 ? 8 : 0),
        )
      : null
  const distanceToBottom = Math.max(
    0,
    rows.layout.total - (rows.scrollTop - listBox.top + rows.viewportHeight),
  )
  useEffect(() => {
    if (hasNextPage && !isFetchingNextPage && (distanceToBottom < LOAD_AHEAD || videos.length < readUpTo)) {
      void fetchNextPage()
    }
  }, [hasNextPage, isFetchingNextPage, distanceToBottom, videos.length, readUpTo, fetchNextPage])

  // A new search, filter, grouping or sort starts from the top of its results, with nothing ticked: ticked rows the
  // new results don't show could otherwise be forgotten unseen.
  useEffect(() => {
    scroller.current?.scrollTo({ top: 0 })
  }, [queryKey, scroller])
  const [ticked, setTicked] = useState<{ queryKey: string; ids: ReadonlySet<number> }>({ queryKey, ids: new Set() })
  const selected = ticked.queryKey === queryKey ? ticked.ids : NOTHING_TICKED
  const allSelected = total !== undefined && total > 0 && selected.size === total
  const orderedKeys = useMemo(
    () =>
      entries.flatMap((entry) =>
        entry.kind === "row"
          ? [String(entry.video.id)]
          : entry.kind === "tiles"
            ? entry.videos.map((video) => String(video.id))
            : [],
      ),
    [entries],
  )
  const { bindContainer, bindOverlay, handleToggle: handleMarqueeToggle } = useMarqueeSelection({
    enabled: entries.length > 0,
    scrollRef: scroller,
    orderedKeys,
    isSelected: (key) => selected.has(Number(key)),
    onCommit: (keys, on) =>
      setTicked((current) => {
        const ids = new Set(current.queryKey === queryKey ? current.ids : [])
        for (const key of keys) {
          const id = Number(key)
          if (on) ids.add(id)
          else ids.delete(id)
        }
        return { queryKey, ids }
      }),
  })
  const setListRef = useCallback(
    (node: HTMLDivElement | null) => {
      list.current = node
      bindContainer(node)
    },
    [bindContainer],
  )
  const tick = useCallback((id: number, on: boolean) => handleMarqueeToggle(String(id), on), [handleMarqueeToggle])
  const copy = useCopy()
  const offerToast = useOfferToast()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorDescription | null>(null)
  // In Masonry and Gallery, the video whose row shows in the details panel, kept across the list's blocks.
  const tileRows = useShownRow<null>(list)
  const shownVideo = tiles && tileRows.shown ? videos.find((video) => video.id === tileRows.shown?.id) : undefined
  useRenameKey(shownVideo?.id ?? null, selected.size === 1 ? [...selected] : [], (id) => {
    const video = videos.find((candidate) => candidate.id === id)
    if (video && historyRenameTarget(video)) setRenaming(video)
  })

  async function act(action: () => Promise<void>) {
    setBusy(true)
    setError(null)
    try {
      await action()
    } catch (caught) {
      setError(describeHistoryError(caught))
    } finally {
      setBusy(false)
    }
  }

  const [moveNotice, setMoveNotice] = useState<MoveNotice | null>(null)
  // Stable, since every row gets it and rows only draw again when what they show changes.
  const moveFiles = useCallback(
    async (ids: number[]) => {
      const folder = await pickFolder(text.moveFilesTitle(ids.length))
      if (!folder) return
      setBusy(true)
      setError(null)
      setMoveNotice(null)
      try {
        setMoveNotice(movedFilesNotice(await moveHistoryFiles(ids, folder)))
        await queryClient.invalidateQueries({ queryKey: queryKeys.history })
      } catch (caught) {
        setError(describeHistoryError(caught))
      } finally {
        setBusy(false)
      }
    },
    [queryClient],
  )
  // Locate Files…, for an item whose files were moved outside Tsundoku: History follows them to the folder picked.
  const locateFiles = useCallback(
    async (videoId: number) => {
      const folder = await pickFolder(text.locateFilesTitle)
      if (!folder) return
      setBusy(true)
      setError(null)
      setMoveNotice(null)
      try {
        await locateHistoryFiles(videoId, folder)
        setMoveNotice({ tone: "success", message: text.locatedFiles })
        await queryClient.invalidateQueries({ queryKey: queryKeys.history })
      } catch (caught) {
        setError(describeHistoryError(caught))
      } finally {
        setBusy(false)
      }
    },
    [queryClient],
  )

  const tickAll = (on: boolean) =>
    act(async () => {
      const ids = on ? await getHistoryIds(query) : []
      setTicked({ queryKey, ids: new Set(ids) })
    })

  const forgetButtonRef = useRef<HTMLButtonElement>(null)
  const selectedIdsKey = confirmTargetForIds([...selected].sort((a, b) => a - b))
  const forgetConfirm = useTwoStepConfirm({
    targetKey: selectedIdsKey,
    enabled: !busy && selected.size > 0,
    containerRef: forgetButtonRef,
  })

  const forgetSelected = () =>
    act(async () => {
      const ids = [...selected]
      await forgetVideos(ids)
      setTicked({ queryKey, ids: new Set() })
      await queryClient.invalidateQueries({ queryKey: queryKeys.history })
      await queryClient.invalidateQueries({ queryKey: queryKeys.historyFilters })
    })

  const showSelected = () =>
    act(async () => {
      const ids = [...selected]
      const folders = await countHistoryFolders(ids)
      if (folders === 0) {
        setError({ message: text.noFilesLeft })
        return
      }
      if (
        folders > FOLDERS_WITHOUT_ASKING &&
        !(await confirmWithUser({
          title: text.openFoldersTitle(folders),
          message: text.openFoldersMessage(folders),
          confirmLabel: text.openFolders,
          cancelLabel: strings.dialogs.cancel,
        }))
      ) {
        return
      }
      await showVideosInFolders(ids)
    })

  const exportIds = selected.size > 0 ? [...selected] : null

  const copyExportLinks = () =>
    act(async () => {
      const urls = await exportHistoryLinks(query, exportIds)
      if (urls.length === 0) {
        offerToast({ message: text.export.nothingToExport })
        return
      }
      copy(urls.join("\n"), strings.copyLinks(urls.length))
    })

  const saveExportFile = (format: HistoryExportFormat) =>
    act(async () => {
      const title = format === "csv" ? text.export.saveCsvTitle : text.export.saveTxtTitle
      const filterName = format === "csv" ? text.export.csvFilter : text.export.txtFilter
      const path = await chooseHistoryExportPath(title, historyExportFilename(format), filterName, format)
      if (!path) return
      const count = await exportHistoryFile(query, exportIds, format, path)
      offerToast({ message: text.export.exportedItems(count) })
    })

  const exportMenuItems: MenuItem[] = [
    { label: text.export.copyLinks, icon: Link, onSelect: () => void copyExportLinks() },
    { label: text.export.exportTxt, icon: FileText, onSelect: () => void saveExportFile("txt") },
    { label: text.export.exportCsv, icon: FileSpreadsheet, onSelect: () => void saveExportFile("csv") },
  ]

  const canExport = selected.size > 0 || (total ?? 0) > 0
  const headerActions = (selected.size > 0 || canExport) && (
    <>
      {selected.size > 0 && (
        <>
          <Button
            ref={forgetButtonRef}
            size="sm"
            variant={forgetConfirm.armed ? "dangerTint" : "ghost"}
            disabled={busy}
            onClick={() => forgetConfirm.trigger(() => void forgetSelected())}
          >
            {forgetConfirm.armed ? text.confirmForgetMany(selected.size) : text.forgetSelected}
          </Button>
          <Button size="sm" variant="ghost" disabled={busy} onClick={() => void moveFiles([...selected])}>
            {text.moveSelected}
          </Button>
          <Button size="sm" variant="secondary" disabled={busy} onClick={() => void showSelected()}>
            {text.showSelectedInFolder}
          </Button>
        </>
      )}
      {canExport && (
        <MenuButton
          size="sm"
          variant="secondary"
          showLabel
          label={historyExportButtonLabel(selected.size)}
          icon={Download}
          disabled={busy}
          items={exportMenuItems}
        />
      )}
    </>
  )

  const batchMenu =
    selected.size >= 2
      ? {
          label: text.batch.menu(selected.size),
          items: () =>
            historyBatchMenuItems({
              selectedIds: selected,
              loadedVideos: videos,
              disabled: busy,
              onShowInFolder: () => void showSelected(),
              onCopyLinks: (urls) => copy(urls.join("\n"), strings.copyLinks(urls.length)),
              onMoveFiles: (ids) => void moveFiles(ids),
              onForget: () => void forgetSelected(),
            }),
        }
      : null

  const historyRow = (video: HistoryVideo, onHide?: () => void) => (
    <HistoryRow
      video={video}
      selected={selected.has(video.id)}
      batchMenu={!onHide && selected.has(video.id) ? batchMenu : null}
      onSelect={tick}
      filesOpen={openFiles.has(video.id)}
      onToggleFiles={toggleFiles}
      downloadsOpen={openDownloads.has(video.id)}
      onToggleDownloads={toggleDownloads}
      mirrorsOpen={openMirrors.has(video.id)}
      onToggleMirrors={toggleMirrors}
      onMoveFiles={moveFiles}
      onLocateFiles={locateFiles}
      onRename={setRenaming}
      onHide={onHide}
    />
  )
  const drawEntry = (entry: HistoryEntry) => {
    switch (entry.kind) {
      case "heading":
        return (
          <GroupHeading
            group={entry.group}
            count={entry.group.count}
            folded={folds.collapsed.has(entry.chapter)}
            onFold={() => folds.toggle(entry.chapter)}
          />
        )
      case "row":
        return historyRow(entry.video)
      case "tiles":
        return (
          tiles && (
            <ItemTiles
              items={entry.videos}
              view={tiles}
              size={layout.size}
              keyOf={(video) => video.id}
              galleryRatio={galleryRatio}
              shownId={tileRows.shown?.id ?? null}
              estimateHeight={(video, tileWidth) => {
                if (historyCreatorPicture(video)) return 96
                const thumbUrl = (video.thumbnailFile && keptThumbnailUrl(video.thumbnailFile)) || video.thumbnailUrl
                if (!thumbUrl) return 96
                const shape = knownTileShapes.get(thumbUrl) ?? (video.post !== null ? 4 / 5 : 16 / 9)
                return tileWidth / shape
              }}
              renderTile={(video, place) => (
                <HistoryTile
                  video={video}
                  place={place}
                  selected={selected.has(video.id)}
                  anySelected={selected.size > 0}
                  batchMenu={selected.has(video.id) ? batchMenu : null}
                  onSelect={tick}
                  onShow={() => tileRows.show(video.id, null)}
                  onHide={tileRows.hide}
                  onMoveFiles={moveFiles}
                  onLocateFiles={locateFiles}
                  onRename={setRenaming}
                  onError={setError}
                />
              )}
            />
          )
        )
    }
  }

  return (
    <Page
      title={strings.nav.history}
      actions={headerActions}
      viewControls={<PickerViewControls layout={layout} onChange={changeLayout} />}
      quickSettings="history"
      scrollRef={scroller}
      onScroll={markShown}
    >
      <div className="flex flex-col gap-3">
        <div ref={head} className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center gap-2">
            <SegmentedControl<HistoryOriginTab>
              label={text.origins.label}
              value={origin ?? "all"}
              onChange={(next) => setOrigin(next === "all" ? null : next)}
              middleClickClear={{ active: origin !== null, onClear: () => setOrigin(null) }}
              options={[
                { value: "all", label: text.origins.all },
                { value: "tsundoku", label: text.origins.tsundoku },
                { value: "browser", label: text.origins.browser },
                { value: "torrent", label: text.origins.torrent },
              ]}
            />
            <div className="relative min-w-48 flex-1">
              <Search
                size={14}
                className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-fg-muted"
              />
              <TextInput
                type="search"
                aria-label={text.searchPlaceholder}
                placeholder={text.searchPlaceholder}
                value={search}
                onChange={(event) => setSearch(event.target.value)}
                {...middleClickClearProps(() => setSearch(""), { active: search.length > 0 })}
                className="w-full pl-8"
              />
            </div>
            <Button
              size="md"
              variant="secondary"
              aria-expanded={filtersOpen}
              onClick={() => setFiltersOpen((open) => !open)}
              {...middleClickClearProps(clearSecondaryFilters, { active: secondaryFilterCount > 0 })}
              className={filtersOpen || secondaryFilterCount > 0 ? "border-accent/50" : undefined}
            >
              <SlidersHorizontal
                size={14}
                className={secondaryFilterCount > 0 ? "text-accent" : "text-fg-secondary"}
              />
              <span>{text.filtersButton}</span>
              {secondaryFilterCount > 0 && (
                <span className="rounded-full bg-accent-fill px-1.5 py-0.5 text-[11px] leading-none font-medium text-on-accent tabular-nums">
                  {secondaryFilterCount}
                </span>
              )}
            </Button>
            <ArrangeControls
              arrangement={arrangement}
              groups={HISTORY_GROUPS}
              sorts={HISTORY_SORTS}
              disabled={!ready}
              onChange={(changes) => void changeArrangement(changes)}
            />
          </div>

          {filtersOpen && (
            <div className="flex flex-wrap items-center gap-2.5 rounded-lg border border-line bg-card p-3">
              <SelectInput
                aria-label={text.allSites}
                value={site ?? ""}
                onChange={(event) => setSite(event.target.value || null)}
                {...middleClickClearProps(() => setSite(null), { active: site !== null })}
              >
                <option value="">{text.allSites}</option>
                {filters?.sites.map((option) => (
                  <option key={option.site} value={option.site}>
                    {option.siteName}
                  </option>
                ))}
              </SelectInput>
              <SelectInput
                aria-label={text.allPresets}
                value={preset ?? ""}
                onChange={(event) => setPreset(event.target.value || null)}
                {...middleClickClearProps(() => setPreset(null), { active: preset !== null })}
              >
                <option value="">{text.allPresets}</option>
                {filters?.presets.map((name) => (
                  <option key={name} value={name}>
                    {name}
                  </option>
                ))}
              </SelectInput>
              <SelectInput
                aria-label={text.allKinds}
                value={kind ?? ""}
                onChange={(event) => setKind((event.target.value || null) as DownloadKind | null)}
                {...middleClickClearProps(() => setKind(null), { active: kind !== null })}
              >
                <option value="">{text.allKinds}</option>
                {DOWNLOAD_KINDS.map((option) => (
                  <option key={option} value={option}>
                    {text.kinds[option]}
                  </option>
                ))}
              </SelectInput>
              {(watchedSources.length > 0 || watchedSource !== null) && (
                <SelectInput
                  aria-label={text.allSources}
                  className="max-w-56"
                  value={watchedSource ?? ""}
                  onChange={(event) => setWatchedSource(event.target.value ? Number(event.target.value) : null)}
                  {...middleClickClearProps(() => setWatchedSource(null), { active: watchedSource !== null })}
                >
                  <option value="">{text.allSources}</option>
                  {watchedSources.map((source) => (
                    <option key={source.id} value={source.id}>
                      {watchedLabels.get(source.id)}
                    </option>
                  ))}
                </SelectInput>
              )}
              <button
                ref={dateButtonRef}
                type="button"
                aria-expanded={datePopoverOpen}
                aria-label={text.datePicker.label}
                data-tooltip={text.datePicker.label}
                onClick={() => setDatePopoverOpen((open) => !open)}
                {...middleClickClearProps(
                  () => {
                    changeDates("any", "", "")
                    setDatePopoverOpen(false)
                  },
                  { active: dates.range !== "any" },
                )}
                className={classes(
                  "inline-flex h-8 items-center gap-1.5 rounded-md border bg-input px-2.5 text-sm font-medium text-fg transition-colors hover:bg-input-hover focus-visible:outline-2 focus-visible:outline-accent",
                  dates.range !== "any" || datePopoverOpen ? "border-accent/50" : "border-line",
                )}
              >
                <Calendar size={14} className={dates.range !== "any" ? "text-accent" : "text-fg-secondary"} />
                <span className="whitespace-nowrap">{dateButtonSummary}</span>
                <ChevronDown size={14} className="text-fg-muted" />
              </button>
              {datePopoverOpen && (
                <HistoryDatePopover
                  anchorRef={dateButtonRef}
                  range={dates.range}
                  from={dates.from}
                  to={dates.to}
                  onSelectRange={(nextRange, nextFrom = "", nextTo = "") =>
                    changeDates(nextRange, nextFrom, nextTo)
                  }
                  onClose={() => setDatePopoverOpen(false)}
                />
              )}
              <SegmentedControl<FileStateChoice>
                label={text.fileStates.label}
                value={files ?? "all"}
                onChange={(next) => setFiles(next === "all" ? null : next)}
                middleClickClear={{ active: files !== null, onClear: () => setFiles(null) }}
                options={[
                  { value: "all", label: text.fileStates.any },
                  { value: "present", label: text.fileStates.present },
                  { value: "missing", label: text.fileStates.missing },
                ]}
              />
            </div>
          )}

          {(activeChips.length > 0 || hasActiveFilters) && (
            <div className="flex flex-wrap items-center gap-2">
              {activeChips.map((chip) => (
                <span
                  key={chip.id}
                  {...middleClickClearProps(() => removeChip(chip.id))}
                  className="inline-flex h-7 max-w-72 items-center gap-1.5 rounded-md border border-accent/40 bg-input px-2.5 text-xs font-medium text-fg"
                >
                  {chip.id === "folder" && <FolderOpen size={13} className="shrink-0 text-accent" />}
                  <span className="text-fg-muted">{chip.label}:</span>
                  <span className="truncate" data-tooltip={chip.value}>
                    {chip.value}
                  </span>
                  <button
                    type="button"
                    onClick={() => removeChip(chip.id)}
                    aria-label={text.removeFilter(chip.label)}
                    data-tooltip={text.removeFilter(chip.label)}
                    className="ml-0.5 rounded p-0.5 text-fg-muted transition-colors hover:bg-input-hover hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
                  >
                    <X size={12} />
                  </button>
                </span>
              ))}
              {hasActiveFilters && (
                <Button size="sm" variant="ghost" onClick={clearFilters}>
                  {text.clearFilters}
                </Button>
              )}
            </div>
          )}

          {total !== undefined && total > 0 && (
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 text-xs text-fg-muted">
              <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                <label className="flex w-fit items-center gap-2">
                  <input
                    type="checkbox"
                    className="size-4 accent-accent"
                    aria-label={text.selectAll}
                    data-tooltip={text.selectAll}
                    checked={allSelected}
                    disabled={busy}
                    onChange={(event) => void tickAll(event.target.checked)}
                  />
                  <span>{text.itemCount(total)}</span>
                </label>
                {size && (
                  <>
                    <span aria-hidden="true">{strings.separator}</span>
                    <button
                      type="button"
                      onClick={() => setInsightsOpen(true)}
                      aria-label={text.openStorageInsights}
                      data-tooltip={text.sizeOnDiskHint({
                        files: size.files,
                        missing: size.missing,
                        onDisk: formatBytes(size.bytes),
                        missingSize: formatBytes(Math.max(0, size.totalBytes - size.bytes)),
                        total: formatBytes(size.totalBytes),
                      })}
                      className={classes(
                        "cursor-pointer transition-colors hover:text-fg focus-visible:outline-2 focus-visible:outline-accent",
                        sizeIsOld && "opacity-50",
                      )}
                    >
                      {formatHistorySizeSummary(size)}
                    </button>
                    <button
                      type="button"
                      onClick={() => setInsightsOpen(true)}
                      className="inline-flex cursor-pointer items-center gap-1 rounded border border-line bg-input px-1.5 py-0.5 text-[11px] font-medium text-fg-secondary transition-colors hover:border-line-strong hover:bg-input-hover hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
                    >
                      <BarChart3 size={12} />
                      {text.insights}
                    </button>
                  </>
                )}
                {selected.size > 0 && (
                  <span>
                    {strings.separator}
                    {text.selectedCount(selected.size)}
                  </span>
                )}
              </div>
              {ownData && (
                <span
                  data-tooltip={text.ownDataHint({
                    database: formatBytes(ownData.database),
                    thumbnails: formatBytes(ownData.thumbnails),
                    thumbnailCount: ownData.thumbnailCount,
                    logs: formatBytes(ownData.logs),
                    logCount: ownData.logCount,
                    archive: formatBytes(ownData.archive),
                  })}
                >
                  {text.ownData(
                    formatBytes(ownData.database + ownData.thumbnails + ownData.logs + ownData.archive),
                  )}
                </span>
              )}
            </div>
          )}
          {arrangeError && <StatusMessage tone="danger" {...arrangeError} />}
          {error && <StatusMessage tone="danger" {...error} />}
          {moveNotice && <StatusMessage {...moveNotice} />}
          {total === 0 &&
            (isFiltered ? (
              <EmptyState icon={Search} title={text.noMatchesTitle} body={text.noMatchesBody}>
                <Button size="sm" variant="secondary" onClick={clearFilters}>
                  {text.clearFilters}
                </Button>
              </EmptyState>
            ) : (
              <EmptyState icon={History} title={text.emptyTitle} body={text.emptyBody} />
            ))}
        </div>

        <div ref={setListRef}>
          {pinnedHeading && (
            <StickyGroupBreadcrumb
              top={{
                group: pinnedHeading.heading.group,
                path: pinnedHeading.heading.chapter,
                count: pinnedHeading.heading.group.count,
              }}
              pushY={pinnedHeading.pushY}
              onFold={() => folds.toggle(pinnedHeading.heading.chapter)}
            />
          )}
          {rows.before > 0 && <div style={{ height: rows.before }} />}
          {entries.slice(rows.first, rows.last + 1).map((entry, index) => (
            <div
              key={entry.key}
              data-row-key={entry.key}
              data-chapter={entry.kind === "heading" ? entry.chapter : undefined}
              ref={rows.measure}
              className={entrySpacing(entry, rows.first + index)}
            >
              {drawEntry(entry)}
            </div>
          ))}
          {rows.after > 0 && <div style={{ height: rows.after }} />}
        </div>
        <MarqueeOverlay boxRef={bindOverlay} />
      </div>
      <DetailsDock>
        {shownVideo && tileRows.shown && (
          <div key={tileRows.shown.opened}>{historyRow(shownVideo, tileRows.hide)}</div>
        )}
      </DetailsDock>
      {renaming && (
        <RenameDialog
          key={renaming.id}
          target={historyRenameTarget(renaming)!}
          errorMode="history"
          onRename={async (newName) => {
            await renameHistoryItem(renaming.id, newName)
            await Promise.all([
              queryClient.invalidateQueries({ queryKey: queryKeys.history }),
              queryClient.invalidateQueries({ queryKey: queryKeys.videoDownloads }),
              queryClient.invalidateQueries({ queryKey: queryKeys.downloadFiles }),
              queryClient.invalidateQueries({ queryKey: queryKeys.queue }),
            ])
          }}
          onClose={() => setRenaming(null)}
        />
      )}
      <StorageInsightsDialog
        open={insightsOpen}
        isFiltered={isFiltered}
        isLoading={insightsLoading}
        size={size}
        insights={insights}
        onSelectSite={(siteKey) => {
          setSite(siteKey)
          setInsightsOpen(false)
        }}
        onSelectFolder={(folderKey, folderLabel) => {
          setFolder({ key: folderKey, label: folderLabel })
          setInsightsOpen(false)
        }}
        onClose={() => setInsightsOpen(false)}
      />
    </Page>
  )
}

/** The room under an entry (inside it, so it's measured with it): rows and headings have 12 px, a heading after a
 * group's videos more above it, as between a grouped list's sections; blocks of pictures none, since the room around
 * their pictures already makes the gap between two blocks the same as between two lines. */
function entrySpacing(entry: HistoryEntry, index: number): string | undefined {
  if (entry.kind === "tiles") return undefined
  return entry.kind === "heading" && index > 0 ? "pt-2 pb-3" : "pb-3"
}

/** Forgets a video: the history and yt-dlp's archive lose it, its files stay. */
async function forgetOne(queryClient: QueryClient, video: HistoryVideo): Promise<void> {
  await forgetVideo(video.id)
  await queryClient.invalidateQueries({ queryKey: queryKeys.history })
  await queryClient.invalidateQueries({ queryKey: queryKeys.historyFilters })
}

interface HistoryTileProps {
  video: HistoryVideo
  place: TilePlace
  selected: boolean
  /** Whether anything is ticked, which shows every picture's tick box. */
  anySelected: boolean
  batchMenu: { label: string; items: () => MenuItem[] } | null
  onSelect: (videoId: number, selected: boolean) => void
  onShow: () => void
  onHide: () => void
  onMoveFiles: (videoIds: number[]) => Promise<void>
  onLocateFiles: (videoId: number) => Promise<void>
  onRename: (video: HistoryVideo) => void
  onError: (error: ErrorDescription | null) => void
}

/** A video in the history as its picture: File Missing in its corner, its row's actions in its right-click menu, and a
 * double-click opening its file while it's there. */
function HistoryTile({
  video,
  place,
  selected,
  anySelected,
  batchMenu,
  onSelect,
  onShow,
  onHide,
  onMoveFiles,
  onLocateFiles,
  onRename,
  onError,
}: HistoryTileProps) {
  const { showLink, previewFile, previewImages, explainRule } = useAppActions()
  const copyLink = useCopyLink()
  const queryClient = useQueryClient()
  const doubleClick = useDoubleClickAction()
  const doubleClickKey = `history-tile:${video.id}`
  const launchWarning = doubleClick.armedWarning(doubleClickKey)
  const { lastDownload } = video
  const kept = video.thumbnailFile && keptThumbnailUrl(video.thumbnailFile)
  // Without a picture of its own, its creator's (a Patreon or Fanbox post's), round.
  const creator = historyCreatorPicture(video)
  const exists = lastDownload.fileExists
  const isPost = video.post !== null
  const run = (action: () => Promise<void>) => {
    onError(null)
    action().catch((caught: unknown) => onError(describeHistoryError(caught)))
  }
  const details = joinDetails([
    video.uploader,
    video.siteName,
    video.durationSeconds !== null && formatDuration(video.durationSeconds),
    formatContents(video),
  ])
  const downloaded = joinDetails([
    lastDownload.preset,
    formatDay(lastDownload.downloadedAt),
    lastDownload.fileSize !== null && formatBytes(lastDownload.fileSize),
  ])
  const hint = [
    video.title,
    details,
    downloaded,
    !exists && text.fileMissing,
    exists && strings.tiles.openHint,
    strings.tiles.hint,
  ]
    .filter(Boolean)
    .join("\n")
  const tileRename = historyRenameTarget(video)
  const openBuiltInPreview = () => previewFile({ kind: "download", downloadId: lastDownload.id, position: null })
  const gallery = historyGalleryInfo(video)
  const openGallery = gallery
    ? () =>
        previewImages({
          title: video.title,
          subtitle: details || undefined,
          url: video.url,
          downloadId: lastDownload.id,
          fileExists: exists,
          images: gallery.fallbackImages,
          cacheOnDisk: false,
        })
    : undefined
  const menuItems = (): ContextMenuItem[] => {
    const mirrorOptions = historyDownloadMirrors(video)
    return [
      ...(openGallery ? [{ label: strings.imageGallery.previewImages, icon: Images, onSelect: openGallery }] : []),
      ...(exists
        ? [
            { label: strings.filePreview.preview, icon: Eye, onSelect: openBuiltInPreview },
            { label: text.openFile, icon: Play, onSelect: () => run(() => openDownload(lastDownload.id)) },
            { label: text.showInFolder, icon: FolderOpen, onSelect: () => run(() => showDownloadInFolder(lastDownload.id)) },
          ]
        : []),
      { label: strings.openLink, icon: ExternalLink, onSelect: () => run(() => openWebPage(video.url)) },
      { label: strings.copyLink.label, icon: Link, onSelect: () => copyLink(video.url) },
      place.shown
        ? { label: strings.tiles.hideDetails, icon: PanelBottomClose, onSelect: onHide }
        : { label: strings.tiles.showDetails, icon: PanelBottomOpen, onSelect: onShow },
      ...(tileRename
        ? [
            {
              label: tileRename.kind === "file" ? strings.rename.renameFile : strings.rename.renameFolder,
              icon: Pencil,
              onSelect: () => onRename(video),
            },
          ]
        : []),
      { label: text.downloadAgain, icon: RotateCcw, onSelect: () => showLink(video.url) },
      ...(mirrorOptions.length > 1
        ? [
            {
              label: strings.mirrors.downloadAgainFrom,
              icon: RotateCcw,
              items: mirrorOptions.map((option) => ({
                label: option.isOriginal
                  ? `${option.hostName} (${strings.mirrors.original})`
                  : option.kind !== "mirror"
                    ? `${option.hostName} (${strings.mirrors.kind[option.kind]})`
                    : option.hostName,
                onSelect: () => showLink(option.url),
              })),
            },
          ]
        : []),
      ...(exists ? [] : [{ label: text.locateFiles, icon: FolderSearch, onSelect: () => void onLocateFiles(video.id) }]),
      { label: text.moveFiles, icon: FolderInput, onSelect: () => void onMoveFiles([video.id]) },
      moreExplainSubmenu(explainRule, { kind: "history", videoId: video.id }),
      {
        label: text.forget,
        icon: Trash2,
        danger: true,
        confirmLabel: text.confirmForgetOne,
        confirmTarget: `forget:${video.id}`,
        onSelect: () => run(() => forgetOne(queryClient, video)),
      },
    ]
  }
  return (
    <ItemTile
      id={video.id}
      place={place}
      title={video.title}
      thumbnailUrl={kept || video.thumbnailUrl}
      picture={creator && <ListingPicture listing={{ kind: "channel", thumbnailUrl: creator }} size="small" />}
      fallbackIcon={isPost ? Images : Film}
      siteIcon={<SiteIcon page={video.url} site={video.siteName} />}
      shape={isPost ? 4 / 5 : 16 / 9}
      hint={hint}
      ariaLabel={joinDetails([video.title, details])}
      warning={launchWarning}
      corner={
        !exists && (
          <TileLabel>
            <span className="flex items-center gap-1 text-warning">
              <TriangleAlert size={12} />
              {place.labels === "full" && text.fileMissing}
            </span>
          </TileLabel>
        )
      }
      bottomRight={
        gallery && openGallery ? <ImagesBadge variant="tile" count={gallery.count} onClick={openGallery} /> : undefined
      }
      selection={{
        selected,
        showing: anySelected,
        label: text.select,
        onSelect: (on) => onSelect(video.id, on),
      }}
      menuLabel={batchMenu ? batchMenu.label : strings.tiles.menu(video.title)}
      menuItems={() => (batchMenu ? withThisItem(batchMenu.items(), menuItems()) : menuItems())}
      onToggle={place.shown ? onHide : onShow}
      onOpen={
        exists
          ? () =>
              doubleClick.trigger({
                targetKey: doubleClickKey,
                classification: classifyHistoryVideo(video),
                onInApp: openBuiltInPreview,
                onSystem: () => run(() => openDownload(lastDownload.id)),
                onFolder: () => run(() => showDownloadInFolder(lastDownload.id)),
              })
          : undefined
      }
      onPreview={openGallery ?? (exists ? openBuiltInPreview : undefined)}
    />
  )
}

/** What's ticked under a query other than the one that ticked it. */
const NOTHING_TICKED: ReadonlySet<number> = new Set()

/** The videos of every page read, each once: a video can move from one page to the next while they're read again. */
function uniqueVideos(videos: readonly HistoryVideo[]): HistoryVideo[] {
  const seen = new Set<number>()
  return videos.filter((video) => {
    if (seen.has(video.id)) return false
    seen.add(video.id)
    return true
  })
}

/** Files in an expanded history download above this count switch to a scrollable virtualized list. */
const FILE_LIST_VIRTUALIZE_ABOVE = 50
const FILE_LIST_ROW_ESTIMATE = 36

interface HistoryRowProps {
  video: HistoryVideo
  /** Whether its tick box is ticked, for acting on several videos at once. */
  selected: boolean
  batchMenu: { label: string; items: () => MenuItem[] } | null
  onSelect: (videoId: number, selected: boolean) => void
  /** Whether the list of a post's files is open. */
  filesOpen: boolean
  onToggleFiles: (videoId: number) => void
  /** Whether the list of the video's downloads is open. */
  downloadsOpen: boolean
  onToggleDownloads: (videoId: number) => void
  /** Whether the list of saved mirror aliases is open. */
  mirrorsOpen: boolean
  onToggleMirrors: (videoId: number) => void
  /** Move Files…, for this video alone. */
  onMoveFiles: (videoIds: number[]) => Promise<void>
  /** Locate Files…, for this video, offered while its files are missing. */
  onLocateFiles: (videoId: number) => Promise<void>
  onRename: (video: HistoryVideo) => void
  /** Shown for a picture: hides the row again, with a button of its own. */
  onHide?: () => void
}

/** A video in the history. Drawn again only when its own props change, not each time the list scrolls. */
interface MoveNotice {
  tone: StatusTone
  message: string
  detail?: string
}

/** What Move Files… did, as a status message: how many moved, then the first failure's file and reason. */
function movedFilesNotice({ moved, missing, failed }: MovedFiles): MoveNotice {
  const summary = text.movedFiles(moved, missing)
  if (failed.length === 0) return { tone: moved > 0 ? "success" : "neutral", message: summary }
  return {
    tone: "danger",
    message: `${text.moveFailed(failed.length)} ${summary}`,
    detail: text.moveFailure(failed[0].path, failed[0].reason),
  }
}

const HistoryRow = memo(function HistoryRow({
  video,
  selected,
  batchMenu,
  onSelect,
  filesOpen,
  onToggleFiles,
  downloadsOpen,
  onToggleDownloads,
  mirrorsOpen,
  onToggleMirrors,
  onMoveFiles,
  onLocateFiles,
  onRename,
  onHide,
}: HistoryRowProps) {
  const { showLink, previewFile, previewImages, explainRule } = useAppActions()
  const copyLink = useCopyLink()
  const queryClient = useQueryClient()
  const [error, setError] = useState<ErrorDescription | null>(null)
  const menu = useContextMenu()
  const rowRef = useRef<HTMLDivElement>(null)
  const doubleClick = useDoubleClickAction(rowRef)
  const doubleClickKey = `history:${video.id}`
  const launchWarning = doubleClick.armedWarning(doubleClickKey)
  const { lastDownload } = video
  const exists = lastDownload.fileExists
  // The thumbnail kept in the data folder, else the site's picture, which may have stopped loading, else its creator's.
  const kept = video.thumbnailFile && keptThumbnailUrl(video.thumbnailFile)
  const creator = historyCreatorPicture(video)

  const run = (action: () => Promise<void>) => {
    setError(null)
    action().catch((caught: unknown) => setError(describeHistoryError(caught)))
  }
  const forget = () => run(() => forgetOne(queryClient, video))
  const renameTarget = historyRenameTarget(video)
  const renameLabel = renameTarget?.kind === "file" ? strings.rename.renameFile : strings.rename.renameFolder
  const openBuiltInPreview = () => previewFile({ kind: "download", downloadId: lastDownload.id, position: null })
  const gallery = historyGalleryInfo(video)
  const openGallery = gallery
    ? () =>
        previewImages({
          title: video.title,
          subtitle: joinDetails([video.uploader, video.siteName]),
          url: video.url,
          downloadId: lastDownload.id,
          fileExists: exists,
          images: gallery.fallbackImages,
          cacheOnDisk: false,
        })
    : undefined
  const rowMenuItems = (): ContextMenuItem[] => {
    const mirrorOptions = historyDownloadMirrors(video)
    return [
      ...(openGallery ? [{ label: strings.imageGallery.previewImages, icon: Images, onSelect: openGallery }] : []),
      ...(exists
        ? [
            { label: strings.filePreview.preview, icon: Eye, onSelect: openBuiltInPreview },
            { label: text.openFile, icon: Play, onSelect: () => run(() => openDownload(lastDownload.id)) },
            { label: text.showInFolder, icon: FolderOpen, onSelect: () => run(() => showDownloadInFolder(lastDownload.id)) },
          ]
        : []),
      { label: strings.openLink, icon: ExternalLink, onSelect: () => run(() => openWebPage(video.url)) },
      { label: strings.copyLink.label, icon: Link, onSelect: () => copyLink(video.url) },
      ...(renameTarget ? [{ label: renameLabel, icon: Pencil, onSelect: () => onRename(video) }] : []),
      { label: text.downloadAgain, icon: RotateCcw, onSelect: () => showLink(video.url) },
      ...(mirrorOptions.length > 1
        ? [
            {
              label: strings.mirrors.downloadAgainFrom,
              icon: RotateCcw,
              items: mirrorOptions.map((option) => ({
                label: option.isOriginal
                  ? `${option.hostName} (${strings.mirrors.original})`
                  : option.kind !== "mirror"
                    ? `${option.hostName} (${strings.mirrors.kind[option.kind]})`
                    : option.hostName,
                onSelect: () => showLink(option.url),
              })),
            },
          ]
        : []),
      ...(exists ? [] : [{ label: text.locateFiles, icon: FolderSearch, onSelect: () => void onLocateFiles(video.id) }]),
      { label: text.moveFiles, icon: FolderInput, onSelect: () => void onMoveFiles([video.id]) },
      moreExplainSubmenu(explainRule, { kind: "history", videoId: video.id }),
      {
        label: text.forget,
        icon: Trash2,
        danger: true,
        confirmLabel: text.confirmForgetOne,
        confirmTarget: `forget:${video.id}`,
        onSelect: forget,
      },
    ]
  }

  const canSpacePreview = exists || Boolean(openGallery)

  return (
    <Card
      ref={rowRef}
      data-select-key={onHide ? undefined : String(video.id)}
      // A click focuses it, for F2, though Tab goes past it.
      tabIndex={canSpacePreview ? 0 : -1}
      className={classes(
        "flex flex-col gap-2 p-3",
        canSpacePreview ? "focus-visible:outline-2 focus-visible:outline-accent" : "outline-none",
      )}
      onContextMenu={menu.onContextMenu}
      onBlur={doubleClick.onBlurDisarm(doubleClickKey)}
      onKeyDown={(event) => {
        if (canSpacePreview && event.key === " " && !event.altKey && !event.ctrlKey && !event.metaKey && !onAControl(event.target)) {
          event.preventDefault()
          if (openGallery) openGallery()
          else openBuiltInPreview()
          return
        }
        menu.openFromKey(event)
      }}
      onMouseDown={(event) => {
        if (exists && (event.detail > 1 || event.button === 1) && !onAControl(event.target)) event.preventDefault()
      }}
      onAuxClick={(event) => {
        if (exists && event.button === 1 && !onAControl(event.target)) {
          event.preventDefault()
          openBuiltInPreview()
        }
      }}
      onDoubleClick={(event) => {
        if (!exists || onAControl(event.target)) return
        doubleClick.trigger({
          targetKey: doubleClickKey,
          classification: classifyHistoryVideo(video),
          onInApp: openBuiltInPreview,
          onSystem: () => run(() => openDownload(lastDownload.id)),
          onFolder: () => run(() => showDownloadInFolder(lastDownload.id)),
        })
      }}
    >
      <div className="flex items-start gap-3">
        <input
          type="checkbox"
          className="mt-1 size-4 shrink-0 accent-accent"
          aria-label={text.select}
          data-tooltip={text.select}
          checked={selected}
          onChange={(event) => onSelect(video.id, event.target.checked)}
        />
        {creator ? (
          <CreatorThumbnail url={creator} className="w-28" />
        ) : !kept && !video.thumbnailUrl ? (
          <SiteThumbnail page={video.url} site={video.siteName} className="w-28" />
        ) : (
          <Thumbnail
            key={`${video.thumbnailFile}|${video.thumbnailUrl}`}
            url={kept ?? video.thumbnailUrl}
            fallbackUrl={kept && video.thumbnailUrl}
            className="w-28"
          />
        )}
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <p className="truncate font-medium select-text" data-tooltip={video.title}>
            {video.title}
          </p>
          <p className="truncate text-xs text-fg-secondary">
            {joinDetails([
              video.uploader,
              video.siteName,
              video.durationSeconds !== null && formatDuration(video.durationSeconds),
              formatContents(video),
            ])}
          </p>
          <p className="flex flex-wrap items-center gap-x-2 text-xs text-fg-secondary tabular-nums">
            <span>
              {joinDetails([
                lastDownload.preset,
                formatDay(lastDownload.downloadedAt),
                lastDownload.fileSize !== null && formatBytes(lastDownload.fileSize),
              ])}
            </span>
            {!lastDownload.fileExists && (
              <span className="rounded-full border border-warning/50 px-1.5 text-warning">{text.fileMissing}</span>
            )}
          </p>
          <div className="flex flex-wrap gap-x-4">
            {lastDownload.fileCount > 1 && (
              <ExpandToggle
                expanded={filesOpen}
                onToggle={() => onToggleFiles(video.id)}
                label={text.fileCount(lastDownload.fileCount)}
              />
            )}
            {video.downloadCount > 1 && (
              <ExpandToggle
                expanded={downloadsOpen}
                onToggle={() => onToggleDownloads(video.id)}
                label={text.downloadCount(video.downloadCount)}
              />
            )}
            {video.aliases.length > 0 && (
              <ExpandToggle
                expanded={mirrorsOpen}
                onToggle={() => onToggleMirrors(video.id)}
                label={strings.mirrors.knownMirrors(video.aliases.length)}
              />
            )}
          </div>
        </div>
        <div className="flex shrink-0 items-center">
          {gallery && openGallery && (
            <ImagesBadge variant="row" count={gallery.count} onClick={openGallery} className="mr-1" />
          )}
          <FileButtons download={lastDownload} onError={setError} />
          <IconButton
            label={strings.openLink}
            icon={ExternalLink}
            onClick={() => run(() => openWebPage(video.url))}
          />
          <IconButton label={strings.copyLink.label} icon={Link} onClick={() => copyLink(video.url)} />
        </div>
        <Menu
          label={text.moreActions}
          items={[
            ...(renameTarget ? [{ label: renameLabel, onSelect: () => onRename(video) }] : []),
            { label: text.downloadAgain, onSelect: () => showLink(video.url) },
            ...(exists ? [] : [{ label: text.locateFiles, onSelect: () => void onLocateFiles(video.id) }]),
            { label: text.moveFiles, onSelect: () => void onMoveFiles([video.id]) },
            explainRuleMenuItem(explainRule, { kind: "history", videoId: video.id }),
            {
              label: text.forget,
              onSelect: forget,
              danger: true,
              confirmLabel: text.confirmForgetOne,
              confirmTarget: `forget:${video.id}`,
            },
          ]}
        />
        {onHide && <IconButton label={strings.tiles.hideDetails} icon={PanelBottomClose} onClick={onHide} />}
      </div>
      {filesOpen && <FileList downloadId={lastDownload.id} onError={setError} />}
      {downloadsOpen && <DownloadList videoId={video.id} onError={setError} />}
      {mirrorsOpen && video.aliases.length > 0 && (
        <KnownMirrorsList aliases={video.aliases} onDownloadAgain={showLink} onError={setError} />
      )}
      {launchWarning && <StatusMessage tone="warning" message={launchWarning} />}
      {error && <StatusMessage tone="danger" {...error} />}
      {menu.at && (
        <ContextMenu
          label={batchMenu ? batchMenu.label : strings.tiles.menu(video.title)}
          items={batchMenu ? withThisItem(batchMenu.items(), rowMenuItems()) : rowMenuItems()}
          at={menu.at}
          onClose={menu.close}
        />
      )}
    </Card>
  )
})

/** Every file of a post's download, each with Open File and Show in Folder while it's still there. Virtualizes
 * when a post has more than `FILE_LIST_VIRTUALIZE_ABOVE` files. */
function FileList({ downloadId, onError }: { downloadId: number; onError: (error: ErrorDescription) => void }) {
  const { data: files } = useDownloadFiles(downloadId, true)
  const { previewFile } = useAppActions()
  const doubleClick = useDoubleClickAction()
  const [scrollerEl, setScrollerEl] = useState<HTMLDivElement | null>(null)
  const virtualized = (files?.length ?? 0) > FILE_LIST_VIRTUALIZE_ABOVE
  const rowKeys = useMemo(() => (files ?? []).map((file) => file.position), [files])
  const rows = useVirtualRows({
    keys: rowKeys,
    scrollElement: scrollerEl,
    offset: 0,
    estimate: FILE_LIST_ROW_ESTIMATE,
    overscan: 300,
    enabled: virtualized,
  })
  const run = (action: (downloadId: number, position: number) => Promise<void>, position: number) =>
    action(downloadId, position).catch((error: unknown) => onError(describeHistoryError(error)))

  const renderFileRow = (file: HistoryFile, index: number, lastIndex: number) => {
    const previewThisFile = () => previewFile({ kind: "download", downloadId, position: file.position })
    const fileKey = `history-file:${downloadId}:${file.position}`
    const fileWarning = doubleClick.armedWarning(fileKey)
    return (
      <div
        key={file.position}
        data-row-key={virtualized ? file.position : undefined}
        ref={virtualized ? rows.measure : undefined}
        tabIndex={file.exists ? 0 : undefined}
        className={classes(
          "flex flex-col gap-1 py-1.5 focus-visible:outline-2 focus-visible:outline-accent",
          index < lastIndex && "border-b border-line",
        )}
        onBlur={doubleClick.onBlurDisarm(fileKey)}
        onKeyDown={(event) => {
          if (file.exists && event.key === " " && !event.altKey && !event.ctrlKey && !event.metaKey && !onAControl(event.target)) {
            event.preventDefault()
            previewThisFile()
          }
        }}
        onMouseDown={(event) => {
          if (file.exists && (event.detail > 1 || event.button === 1) && !onAControl(event.target)) event.preventDefault()
        }}
        onAuxClick={(event) => {
          if (file.exists && event.button === 1 && !onAControl(event.target)) {
            event.preventDefault()
            previewThisFile()
          }
        }}
        onDoubleClick={(event) => {
          if (!file.exists || onAControl(event.target)) return
          doubleClick.trigger({
            targetKey: fileKey,
            classification: classifyFileName(file.path),
            onInApp: previewThisFile,
            onSystem: () => void run(openDownloadFile, file.position),
            onFolder: () => void run(showDownloadFileInFolder, file.position),
          })
        }}
      >
        <div className="flex items-center gap-3">
          <div className="min-w-0 flex-1">
            <p className="truncate text-xs text-fg-secondary select-text" data-tooltip={file.path}>
              {fileName(file.path)}
              {file.size !== null && <span className="ml-2 text-fg-muted tabular-nums">{formatBytes(file.size)}</span>}
              {!file.exists && <span className="ml-2 text-warning">{text.fileMissing}</span>}
            </p>
          </div>
          <div className="flex shrink-0">
            <IconButton
              label={strings.filePreview.preview}
              icon={Eye}
              disabled={!file.exists}
              onClick={previewThisFile}
            />
            <IconButton
              label={text.openFile}
              icon={Play}
              disabled={!file.exists}
              onClick={() => void run(openDownloadFile, file.position)}
            />
            <IconButton
              label={text.showInFolder}
              icon={FolderOpen}
              disabled={!file.exists}
              onClick={() => void run(showDownloadFileInFolder, file.position)}
            />
          </div>
        </div>
        {fileWarning && <StatusMessage tone="warning" message={fileWarning} />}
      </div>
    )
  }

  const allFiles = files ?? []
  const lastIndex = allFiles.length - 1
  if (virtualized) {
    return (
      <div ref={setScrollerEl} className="ml-38 max-h-96 overflow-y-auto border-t border-line pr-2">
        {rows.before > 0 && <div style={{ height: rows.before }} />}
        {allFiles
          .slice(rows.first, rows.last + 1)
          .map((file, offset) => renderFileRow(file, rows.first + offset, lastIndex))}
        {rows.after > 0 && <div style={{ height: rows.after }} />}
      </div>
    )
  }

  return (
    <div className="ml-38 flex flex-col border-t border-line">
      {allFiles.map((file, index) => renderFileRow(file, index, lastIndex))}
    </div>
  )
}

/** The last part of a Windows or other path. */
function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path
}

/** Every saved mirror or alias recorded for a History entry, with sanitized URLs and redownload/open/copy actions. */
function KnownMirrorsList({
  aliases,
  onDownloadAgain,
  onError,
}: {
  aliases: readonly HistoryAlias[]
  onDownloadAgain: (url: string) => void
  onError: (error: ErrorDescription) => void
}) {
  const copyLink = useCopyLink()
  const run = (action: () => Promise<void>) =>
    action().catch((caught: unknown) => onError(describeHistoryError(caught)))
  return (
    <div className="ml-38 flex flex-col divide-y divide-line border-t border-line">
      {aliases.map((alias) => {
        const displayUrl = sanitizeMirrorUrlForDisplay(alias.url)
        return (
          <div key={alias.url} className="flex items-center gap-3 py-1.5">
            <SiteIcon
              page={alias.url}
              site={alias.hostName}
              fallback={<Globe size={14} className="shrink-0 text-fg-muted" />}
            />
            <div className="min-w-0 flex-1">
              <p className="flex items-center gap-1.5 text-xs font-medium text-fg">
                <span className="truncate">{alias.hostName}</span>
                {alias.kind !== "mirror" && (
                  <span className="shrink-0 text-[11px] font-normal text-fg-muted">
                    {strings.mirrors.kind[alias.kind]}
                  </span>
                )}
              </p>
              <p className="truncate text-xs text-fg-muted select-text" data-tooltip={displayUrl}>
                {displayUrl}
              </p>
            </div>
            <div className="flex shrink-0">
              <IconButton
                label={text.downloadAgain}
                icon={RotateCcw}
                onClick={() => onDownloadAgain(alias.url)}
              />
              <IconButton
                label={strings.openLink}
                icon={ExternalLink}
                onClick={() => void run(() => openWebPage(alias.url))}
              />
              <IconButton label={strings.copyLink.label} icon={Link} onClick={() => copyLink(alias.url)} />
            </div>
          </div>
        )
      })}
    </div>
  )
}

/** Every download of a video, for a row that's expanded. */
function DownloadList({ videoId, onError }: { videoId: number; onError: (error: ErrorDescription) => void }) {
  const { data: downloads } = useVideoDownloads(videoId, true)
  return (
    <div className="ml-38 flex flex-col divide-y divide-line border-t border-line">
      {downloads?.map((download) => (
        <div key={download.id} className="flex items-center gap-3 py-1.5">
          <div className="min-w-0 flex-1">
            <p className="text-xs text-fg-secondary tabular-nums">
              {joinDetails([
                download.preset,
                formatDay(download.downloadedAt),
                download.format,
                download.fileCount > 1 && text.fileCount(download.fileCount),
                download.fileSize !== null && formatBytes(download.fileSize),
              ])}
              {!download.fileExists && <span className="ml-2 text-warning">{text.fileMissing}</span>}
            </p>
            <p className="truncate text-xs text-fg-muted select-text" data-tooltip={download.filePath}>
              {download.filePath}
            </p>
          </div>
          <FileButtons download={download} onError={onError} />
        </div>
      ))}
    </div>
  )
}

/** Preview, Open File and Show in Folder, as icon buttons, for a download whose file is still there. */
function FileButtons({ download, onError }: { download: PastDownload; onError: (error: ErrorDescription) => void }) {
  const { previewFile } = useAppActions()
  const run = (action: (downloadId: number) => Promise<void>) =>
    action(download.id).catch((error: unknown) => onError(describeHistoryError(error)))
  return (
    <div className="flex shrink-0">
      <IconButton
        label={strings.filePreview.preview}
        icon={Eye}
        disabled={!download.fileExists}
        onClick={() => previewFile({ kind: "download", downloadId: download.id, position: null })}
      />
      <IconButton
        label={text.openFile}
        icon={Play}
        disabled={!download.fileExists}
        onClick={() => void run(openDownload)}
      />
      <IconButton
        label={text.showInFolder}
        icon={FolderOpen}
        disabled={!download.fileExists}
        onClick={() => void run(showDownloadInFolder)}
      />
    </div>
  )
}
