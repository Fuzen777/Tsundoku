import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type Ref, type RefObject } from "react"
import { createPortal } from "react-dom"
import {
  Check,
  ChevronDown,
  ChevronUp,
  Clock,
  ExternalLink,
  Film,
  Images,
  Link,
  Loader2,
  Maximize2,
  Minimize2,
  Package as PackageIcon,
  Play,
  RefreshCw,
  SlidersHorizontal,
  Undo2,
  X,
} from "lucide-react"
import {
  addManyToQueue,
  cancelLoadingMore,
  cancelPendingLoadMore,
  confirmWithUser,
  countListing,
  loadMoreOfListing,
  loadMorePendingListing,
  openPendingListing,
  openWebPage,
  pendingLoadMoreStatus,
  refreshPendingListing,
  savePendingListingTicks,
  setPendingCookieSource,
  skipListingItems,
  type ListingPause,
} from "../api"
import type { CookieSource } from "../bindings/CookieSource"
import type { ItemKey } from "../bindings/ItemKey"
import type { ListedItem } from "../bindings/ListedItem"
import type { Listing } from "../bindings/Listing"
import type { ListingMore } from "../bindings/ListingMore"
import type { ListingPace } from "../bindings/ListingPace"
import type { ListingProgress } from "../bindings/ListingProgress"
import type { MoreRead } from "../bindings/MoreRead"
import type { PickerLayout } from "../bindings/PickerLayout"
import type { Preset } from "../bindings/Preset"
import type { QualitySelection } from "../bindings/QualitySelection"
import type { QueuePick } from "../bindings/QueuePick"
import type { SavedTicks } from "../bindings/SavedTicks"
import type { WatchedSource } from "../bindings/WatchedSource"
import { describeDownloadError, describePreviewError, isCancelled, type ErrorDescription } from "../errors"
import {
  formatClockTime,
  formatDay,
  formatDuration,
  joinDetails,
} from "../format"
import { useTimeLeft } from "../holds"
import { useListingProgressDisplay } from "../listingProgress"
import { videoGalleryInfo, type MultiImageRequest } from "../multiImagePreview"
import { useAppActions } from "../navigation"
import {
  firstNewSince,
  discardedKeys,
  fromSavedTicks,
  isKnown,
  isLocked,
  isQueued,
  isSelectable,
  itemKey,
  keptTicks,
  keyOf,
  listedDetails,
  LOAD_NEW_COUNT,
  mediaCount,
  nounOf,
  openListingLink,
  pickerItems,
  picksFor,
  resolvePickerPreset,
  restEstimate,
  selectedItems,
  selectEvery,
  shownItems,
  showsUploaders,
  sourceOf,
  splitByTicks,
  takesPreset,
  toSavedTicks,
  undone,
  withItem,
  withKeptTicks,
  withMoreItems,
  withQueued,
  withSkipped,
  withTicks,
  type MediaCount,
  type PickedPreset,
} from "../listingPicker"
import { tabSelectAllState } from "../pickerTabs"
import { useCopyLink } from "../copyLink"
import { sameCookieSource } from "../cookieSources"
import { packageChoiceItems, packageMap } from "../packages"
import {
  usePackages,
  useDownloadOptions,
  usePickerLayout,
  usePresets,
  useRulePresets,
  useBrowserCookieSources,
  useWatchedSources,
} from "../queries"
import { matchedPixivBannedTags } from "../pixivBannedTags"
import { subscribePendingLoadMore } from "../pendingLoadMore"
import { scrollWithin } from "../scrollWithin"
import { strings } from "../strings"
import { useOfferToast } from "../undo"
import { findWatchedSource } from "../watchedSources"
import { useContextMenu } from "../useContextMenu"
import { useTypeFilter } from "../useTypeFilter"
import { cannotTick } from "../listingPicker"
import { useMarqueeSelection } from "../marqueeSelection"
import { isAskPreset, isVideoEligibleForQuality } from "../qualityPicker"
import { MarqueeOverlay } from "./MarqueeOverlay"
import { Button } from "./Button"
import { CookieSourceSwitcher } from "./CookieSourceSelect"
import { ContextMenu } from "./ContextMenu"
import { SelectInput } from "./Field"
import { IconButton } from "./IconButton"
import { ImagesBadge } from "./ImagesBadge"
import { MediaTiles, TileLabel, type MediaTile } from "./MediaTiles"
import { QualityPickerModal } from "./QualityPickerModal"
import type { MenuItem } from "./Menu"
import { MenuButton } from "./MenuButton"
import { PackageDialog } from "./PackageDialog"
import { PickerToolbar } from "./PickerToolbar"
import { ProgressBar } from "./ProgressBar"
import { SegmentedControl } from "./SegmentedControl"
import { SiteIcon } from "./SiteIcon"
import { StatusMessage } from "./StatusMessage"
import { classes } from "./styles"
import { Thumbnail } from "./Thumbnail"
import { WatchForm, type WatchedResult } from "./WatchForm"
import { keepListing, keepPicker, keptPicker } from "../keptPickers"
import { sitePictureUrl } from "../api"
import { previewImageSource, useImageSource } from "../previewThumbnails"
import { assignRef, useVirtualRows } from "../virtualRows"
import { DEFAULT_OVERSCAN } from "../virtualGroups"

const EMPTY_WATCHED: readonly WatchedSource[] = []
const EMPTY_STRINGS: readonly string[] = []

interface ListingPickerProps {
  listing: Listing
  /** The items skipped the last time the listing was downloaded from, or by the source watching it: they start
   * unticked, under Discarded, marked Skipped. */
  skipped: readonly ItemKey[]
  /** Manual ticks persisted on disk when reopened from Pending across restarts. */
  savedTicks?: SavedTicks | null
  /** The pending link it was opened from (Pick What to Download): its items and ticks are persisted in SQLite while
   * it waits in Pending, and the picker opens with them again. */
  pendingId: number | null
  /** Original link address in Pending, for Refresh. */
  pendingLink?: string
  cookieSource?: CookieSource | null
  /** Opens in full page (Settings → Adding Links' Pick in Full Page). */
  startFullPage: boolean
  /** Pending isn't the open view: the picker stays as it is, out of sight, even in full page. */
  hidden: boolean
  onClose: () => void
  /** The picked items joined the queue. */
  onAdded: () => void
  /** Every listed item was skipped from the picker, removing the link from Pending. */
  onSkipped: () => void
  /** It's watched now: the card closes, and the app chooses the next tab. */
  onWatched: () => void
  onChangeCookieSource?: (next: CookieSource | null) => void
  /** Tells App when this picker covers the whole window so toasts stay visible above the portal. */
  onFullPageChange?: (open: boolean) => void
}

/** The picker's two tabs: what will download, and what won't. */
type PickerTab = "selected" | "discarded"

/** What the picker is loading: the next items (Load More), on until enough new ones (Load New) or all the rest (Load
 * All). */
type Loading = MoreRead["kind"]

/** Where Load All's count is, when the first read didn't say: another read counting it (a YouTube channel's videos), or
 * that read failed. */
type Counted = "counting" | "failed" | null

/**
 * The preview card for a channel, playlist or account: what it is, its items with a box each (the new ones ticked), a
 * type filter when they're of several types (only the images of an account, say), Load More, Load New and Load All
 * when only the newest were listed, and Download, which queues each ticked item shown as its own download, with
 * Download and Load More beside it to go on page by page. Two tabs beside Hide Downloaded split the items: Selected,
 * what will download, and Discarded, what won't (unticked, skipped before, downloaded before or in the queue, greyed or
 * hidden with Hide Downloaded); an item moves from one to the other the moment its box changes, and Download records
 * the discarded new ones as skipped for the listing. Undo, after the count, puts back the ticks' changes one at a
 * time. View in Full Page lays it over the whole window, as it opens with Pick in Full Page;
 * otherwise its card takes at most 60% of the window's height, its items scrolling inside, and Collapse folds it to one
 * line (`FoldedPicker`), leaving full page first. A video starts with the preset a rule picks for it, else the one picked here. What it loads is
 * kept by the app, so the listing opens with it the next time; while a site makes a load wait (X), the items listed stay
 * to pick from.
 */
export function ListingPicker({
  listing,
  skipped: skippedBefore,
  savedTicks = null,
  pendingId,
  pendingLink = "",
  cookieSource = null,
  startFullPage,
  hidden: outOfSight,
  onClose,
  onAdded,
  onSkipped,
  onWatched,
  onChangeCookieSource,
  onFullPageChange,
}: ListingPickerProps) {
  const { navigate } = useAppActions()
  const offerToast = useOfferToast()
  const { data: cookieSources = [] } = useBrowserCookieSources()
  const { data: watchedSourcesData } = useWatchedSources()
  const watchedSources = watchedSourcesData ?? EMPTY_WATCHED
  const { data: downloadOptions } = useDownloadOptions()
  const bannedPatterns = downloadOptions?.pixivBannedTags ?? EMPTY_STRINGS
  const bannedSignature = bannedPatterns.join("\0")
  const [shownListing, setShownListing] = useState(listing)
  const activeCookieSource = cookieSource ?? shownListing.more?.cookieSource ?? null
  // What's skipped, as the core keeps it, and by the picker's keys (also for loads, which a ref reads as it is then).
  const [skipped, setSkipped] = useState<readonly ItemKey[]>(skippedBefore)
  const skippedKeys = useMemo(() => new Set(skipped.map(keyOf)), [skipped])
  const skippedNow = useRef<ReadonlySet<string>>(skippedKeys)
  const bannedPatternsRef = useRef<readonly string[]>(bannedPatterns)
  const [picker, setPicker] = useState(() => {
    const sessionKept = pendingId === null ? null : (keptPicker(pendingId)?.ticks ?? null)
    const initialKept = savedTicks ? fromSavedTicks(savedTicks, sessionKept?.undo ?? []) : sessionKept
    const initialBanned = new Set(
      listing.items
        .filter((item) => matchedPixivBannedTags(item.video, bannedPatterns).length > 0)
        .map(itemKey),
    )
    const fresh = pickerItems(listing.items, new Set(skippedBefore.map(keyOf)), initialBanned)
    return initialKept ? withKeptTicks(fresh, initialKept) : fresh
  })
  const { items, selection, undo } = picker
  const [seenBannedSignature, setSeenBannedSignature] = useState(bannedSignature)
  const bannedMatches = useMemo(() => {
    const matches = new Map<string, readonly string[]>()
    if (bannedPatterns.length === 0) return matches
    for (const item of items) {
      const matched = matchedPixivBannedTags(item.video, bannedPatterns)
      if (matched.length > 0) matches.set(itemKey(item), matched)
    }
    return matches
  }, [items, bannedPatterns])
  const bannedKeys = useMemo(() => new Set(bannedMatches.keys()), [bannedMatches])
  if (bannedSignature !== seenBannedSignature) {
    setSeenBannedSignature(bannedSignature)
    if (bannedKeys.size > 0) {
      const nextSelection = new Set(selection)
      let changed = false
      for (const key of bannedKeys) {
        if (nextSelection.delete(key)) changed = true
      }
      if (changed) setPicker((current) => ({ ...current, selection: nextSelection }))
    }
  }
  const [more, setMore] = useState<ListingMore | null>(listing.more)
  const [total, setTotal] = useState(listing.total)
  const [counted, setCounted] = useState<Counted>(() =>
    listing.total === null && listing.more?.channelId ? "counting" : null,
  )
  const [loading, setLoading] = useState<Loading | null>(null)
  const [loadQueued, setLoadQueued] = useState(false)
  const [loadProgress, setLoadProgress] = useState<ListingProgress | null>(null)
  const [refreshing, setRefreshing] = useState(false)
  const [refreshProgress, setRefreshProgress] = useState<ListingProgress | null>(null)
  const [pause, setPause] = useState<ListingPause | null>(null)
  const [stopping, setStopping] = useState(false)
  const [loadError, setLoadError] = useState<ErrorDescription | null>(null)
  const { data: presets } = usePresets()
  const { data: packages } = usePackages()
  const rulePresets = useRulePresets(items.map((item) => item.video))
  const [chosenId, setChosenId] = useState<string | null>(null)
  const [chosenPackageId, setChosenPackageId] = useState<number | null>(null)
  const [creatingPackage, setCreatingPackage] = useState(false)
  const selectedPackage = chosenPackageId !== null ? (packageMap(packages).get(chosenPackageId) ?? null) : null
  // What Download is queueing: all that's ticked (card then closes), a page (Download and Load More), or Skip All.
  const [adding, setAdding] = useState<"all" | "page" | "skip" | null>(null)
  const [qualityFlow, setQualityFlow] = useState<{
    items: ListedItem[]
    presets: (Preset | null)[]
    index: number
    qualities: Map<string, QualitySelection>
    thenLoadMore: boolean
    singleItem?: boolean
  } | null>(null)
  const isAdding = adding !== null
  const [error, setError] = useState<ErrorDescription | null>(null)
  const [watching, setWatching] = useState(false)
  const [optimisticWatched, setOptimisticWatched] = useState<{
    result: WatchedResult
    whileSources: readonly WatchedSource[]
  } | null>(null)
  const [tab, setTab] = useState<PickerTab>("selected")
  const [fullPage, setFullPage] = useState(startFullPage)
  const [folded, setFolded] = useState(false)
  const { layout, change: changeLayout } = usePickerLayout("items")
  const syncedWatched = findWatchedSource(watchedSources, shownListing.url, activeCookieSource)
  const pendingOptimistic =
    optimisticWatched && optimisticWatched.whileSources === watchedSources ? optimisticWatched.result : null
  const matchedWatched =
    syncedWatched ??
    (pendingOptimistic &&
    pendingOptimistic.url === shownListing.url &&
    sameCookieSource(pendingOptimistic.cookieSource, activeCookieSource)
      ? pendingOptimistic
      : null)
  const watchedPresetId =
    matchedWatched?.presetId && presets?.presets.some((preset) => preset.id === matchedWatched.presetId)
      ? matchedWatched.presetId
      : null
  const presetId = chosenId ?? watchedPresetId ?? presets?.defaultId ?? null
  // Batches that arrive after the card closed are dropped; closing a non-Pending preview stops its load, while a
  // Pending listing's background Load More keeps running until finished or explicitly stopped.
  const open = useRef(true)
  const pendingIdRef = useRef(pendingId)
  const itemsCountRef = useRef(items.length)
  const sawLoadEventRef = useRef(false)
  // Once Load New ends, the items listed before it, so the list can scroll to the first new one after them.
  const listedBeforeNew = useRef<ReadonlySet<string> | null>(null)
  const list = useRef<HTMLDivElement>(null)
  const scrollToItemRef = useRef<((key: string) => boolean) | null>(null)
  const savingTicks = useRef(false)
  const queuedTicks = useRef<SavedTicks | null>(null)
  useEffect(() => {
    pendingIdRef.current = pendingId
  }, [pendingId])
  useEffect(() => {
    itemsCountRef.current = items.length
  }, [items.length])
  useEffect(() => {
    open.current = true
    return () => {
      open.current = false
      if (pendingIdRef.current === null) void cancelLoadingMore()
    }
  }, [])

  // Subscribe to background Load More events and re-attach to any job still queued or running for this Pending link.
  useEffect(() => {
    if (pendingId === null) return
    let active = true
    let sawEvent = false
    let sawFinished = false
    const applySaved = (saved: Awaited<ReturnType<typeof openPendingListing>>) => {
      if (!active || !open.current || !saved) return
      setShownListing(saved.listing)
      setMore(saved.listing.more)
      setTotal(saved.listing.total)
      setSkipped(saved.skipped)
      const refreshedSkipped = new Set(saved.skipped.map(keyOf))
      const refreshedBanned = new Set(
        saved.listing.items
          .filter((item) => matchedPixivBannedTags(item.video, bannedPatternsRef.current).length > 0)
          .map(itemKey),
      )
      setPicker((current) =>
        withKeptTicks(pickerItems(saved.listing.items, refreshedSkipped, refreshedBanned), keptTicks(current)),
      )
    }
    const unsubscribe = subscribePendingLoadMore(pendingId, (event) => {
      if (!active || !open.current) return
      sawEvent = true
      sawLoadEventRef.current = true
      if (event.kind === "items") {
        setLoadQueued(false)
        const batchBanned = new Set(
          event.batch.items
            .filter((item) => matchedPixivBannedTags(item.video, bannedPatternsRef.current).length > 0)
            .map(itemKey),
        )
        setPicker((current) =>
          withMoreItems(current, event.batch.items, shownListing.kind, skippedNow.current, batchBanned),
        )
        setMore(event.batch.more)
        if (event.batch.total !== null) setTotal(event.batch.total)
      } else if (event.kind === "progress") {
        setLoadQueued(false)
        setLoadProgress(event.progress)
      } else if (event.kind === "paused") {
        setLoadQueued(false)
        setPause({ site: event.site, until: event.until })
      } else if (event.kind === "resumed") {
        setPause(null)
      } else if (event.kind === "finished") {
        sawFinished = true
        setLoading(null)
        setLoadQueued(false)
        setLoadProgress(null)
        setPause(null)
        setStopping(false)
        if (event.error) {
          setLoadError(describePreviewError(event.error))
        }
        if (event.itemCount > itemsCountRef.current) {
          void openPendingListing(pendingId).then(applySaved).catch(() => {})
        }
      }
    })
    void pendingLoadMoreStatus(pendingId).then((status) => {
      if (!active || !open.current || !status || sawFinished) return
      setLoading((current) => current ?? status.read.kind)
      if (!sawEvent) {
        setLoadQueued(status.state === "queued")
        setLoadProgress(status.progress)
        setPause(
          status.pauseSite && status.pauseUntil !== null
            ? { site: status.pauseSite, until: status.pauseUntil }
            : null,
        )
      }
      if (status.itemCount > itemsCountRef.current) {
        void openPendingListing(pendingId).then(applySaved).catch(() => {})
      }
    })
    return () => {
      active = false
      unsubscribe()
    }
  }, [pendingId, shownListing.kind])

  // While the link waits in Pending, what's ticked is kept for it in memory (for session Undo) and in SQLite across
  // restarts, along with the listing as loaded so far.
  useEffect(() => {
    if (pendingId === null) return
    keepPicker(pendingId, keptTicks(picker))
    flushSavedTicks(pendingId, toSavedTicks(picker), savingTicks, queuedTicks)
  }, [pendingId, picker])
  useEffect(() => {
    if (pendingId !== null) keepListing(pendingId, { ...shownListing, items: [...items], more, total }, skipped)
  }, [pendingId, shownListing, items, more, total, skipped])
  useEffect(() => {
    skippedNow.current = skippedKeys
  }, [skippedKeys])
  useEffect(() => {
    bannedPatternsRef.current = bannedPatterns
  }, [bannedPatterns])

  // Escape leaves the full page.
  useEffect(() => {
    if (!fullPage || outOfSight) return
    const leave = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented) setFullPage(false)
    }
    window.addEventListener("keydown", leave)
    return () => window.removeEventListener("keydown", leave)
  }, [fullPage, outOfSight])

  useEffect(() => {
    onFullPageChange?.(fullPage && !outOfSight)
    return () => onFullPageChange?.(false)
  }, [fullPage, outOfSight, onFullPageChange])

  // A YouTube channel's Videos tab doesn't say how many videos it holds: another read counts them, for Load All to say.
  // Closing the card stops it.
  useEffect(() => {
    const from = listing.more
    if (listing.total !== null || !from?.channelId) return
    let current = true
    countListing(from, pendingId).then(
      (count) => {
        if (!current) return
        // Unless Load All reached the end meanwhile, which says.
        if (count !== null) setTotal((total) => total ?? count)
        setCounted(null)
      },
      (caught: unknown) => {
        if (current && !isCancelled(caught)) setCounted("failed")
      },
    )
    return () => {
      current = false
    }
  }, [listing, pendingId])

  /** Changes the ticks by hand, the change kept for Undo. */
  const setSelection = (update: (selection: ReadonlySet<string>) => ReadonlySet<string>) =>
    setPicker((current) => withTicks(current, update(current.selection)))
  const types = useTypeFilter(shownItems(items, layout.hideDownloaded))
  const shown = types.shown
  const hidden = items.length - shown.length
  const picked = selectedItems(shown, selection)
  const hasVideos = shown.some(takesPreset)
  const placeOf = new Map(items.map((item, index) => [itemKey(item), index]))
  const presetFor = (item: ListedItem): PickedPreset | null => {
    if (!presets) return null
    const byRule = rulePresets[placeOf.get(itemKey(item)) ?? -1]
    return resolvePickerPreset(presets.presets, presets.defaultId, chosenId, watchedPresetId, byRule)
  }
  const picks = presets ? picksFor(shown, selection, presetFor) : null
  const nothingPicked = !picks || picks.length === 0
  const allPicked = selectedItems(items, selection)
  const allDiscarded = discardedKeys(items, bannedKeys)
  const { ticked: toDownload, leftOut } = splitByTicks(shown, selection)
  const tabItems = tab === "selected" ? toDownload : leftOut
  const selectAll = tabSelectAllState(tabItems, (item) => selection.has(itemKey(item)), false, bannedKeys)
  const titleOf = new Map(items.map((item) => [itemKey(item), item.video.title]))

  /** Ticks or unticks an item: it moves to Selected, or to Discarded, at once. */
  function select(item: ListedItem, ticked: boolean) {
    setSelection((current) => withItem(current, item, ticked))
  }

  /** Ticks or unticks a marquee/Shift-click batch as one atomic Undo entry. */
  function selectMany(batch: readonly ListedItem[], ticked: boolean) {
    setSelection((current) => {
      const next = new Set(current)
      for (const item of batch) {
        if (cannotTick(item)) continue
        if (ticked) next.add(itemKey(item))
        else next.delete(itemKey(item))
      }
      return next
    })
  }

  // After Load New, the list scrolls to the first new item it listed, past the known ones before it. Its last batch may
  // come just after it ends, so until one is found it keeps looking.
  useEffect(() => {
    const before = listedBeforeNew.current
    if (loading !== null || !before) return
    const first = firstNewSince(shown, before)
    if (!first) return
    if (scrollToItemRef.current?.(itemKey(first))) {
      listedBeforeNew.current = null
      return
    }
    const tile = list.current?.querySelector<HTMLElement>(`[data-item="${CSS.escape(itemKey(first))}"]`)
    if (!tile) return
    listedBeforeNew.current = null
    scrollWithin(tile, "start", "smooth")
  }, [loading, shown])

  /** Lists the next items, on until enough new ones, or all the rest, adding each batch as it comes, the new ones
   * ticked. */
  async function load(read: MoreRead) {
    if (!more || loading || refreshing) return
    setLoading(read.kind)
    setLoadQueued(false)
    setLoadProgress(null)
    setLoadError(null)
    setStopping(false)
    listedBeforeNew.current = read.kind === "new" ? new Set(items.map(itemKey)) : null
    if (pendingId !== null) {
      sawLoadEventRef.current = false
      try {
        const state = await loadMorePendingListing(pendingId, more, read)
        if (open.current && !sawLoadEventRef.current && state === "queued") {
          setLoadQueued(true)
        }
      } catch (caught) {
        if (open.current) {
          if (!isCancelled(caught)) setLoadError(describePreviewError(caught))
          setLoading(null)
          setLoadQueued(false)
          setLoadProgress(null)
          setPause(null)
          setStopping(false)
        }
      }
      return
    }
    try {
      await loadMoreOfListing(
        more,
        read,
        (batch) => {
          if (!open.current) return
          const batchBanned = new Set(
            batch.items
              .filter((item) => matchedPixivBannedTags(item.video, bannedPatternsRef.current).length > 0)
              .map(itemKey),
          )
          setPicker((current) => withMoreItems(current, batch.items, shownListing.kind, skippedNow.current, batchBanned))
          setMore(batch.more)
          if (batch.total !== null) setTotal(batch.total)
        },
        (waits) => {
          if (open.current) setPause(waits)
        },
        null,
        (progress) => {
          if (open.current) setLoadProgress(progress)
        },
      )
    } catch (caught) {
      if (open.current && !isCancelled(caught)) setLoadError(describePreviewError(caught))
    } finally {
      if (open.current) {
        setLoading(null)
        setLoadQueued(false)
        setLoadProgress(null)
        setPause(null)
        setStopping(false)
      }
    }
  }

  async function changeCookieSource(next: CookieSource | null) {
    if (sameCookieSource(next, activeCookieSource)) return
    if (pendingId !== null) {
      try {
        await setPendingCookieSource(pendingId, next)
      } catch (caught) {
        setError(describeDownloadError(caught))
        return
      }
    }
    onChangeCookieSource?.(next)
  }

  /** Fetches the newest page from the site and merges it on top without dropping older saved items or manual ticks. */
  async function refresh() {
    if (pendingId === null || refreshing || loading !== null || isAdding) return
    setRefreshing(true)
    setRefreshProgress(null)
    setLoadError(null)
    try {
      const refreshed = await refreshPendingListing(
        pendingId,
        pendingLink || shownListing.url,
        (progress) => {
          if (open.current) setRefreshProgress(progress)
        },
        activeCookieSource,
      )
      if (!open.current) return
      setShownListing(refreshed.listing)
      setMore(refreshed.listing.more)
      setTotal(refreshed.listing.total)
      setSkipped(refreshed.skipped)
      const refreshedSkipped = new Set(refreshed.skipped.map(keyOf))
      const refreshedBanned = new Set(
        refreshed.listing.items
          .filter((item) => matchedPixivBannedTags(item.video, bannedPatternsRef.current).length > 0)
          .map(itemKey),
      )
      setPicker((current) =>
        withKeptTicks(pickerItems(refreshed.listing.items, refreshedSkipped, refreshedBanned), keptTicks(current)),
      )
    } catch (caught) {
      if (open.current && !isCancelled(caught)) setLoadError(describePreviewError(caught))
    } finally {
      if (open.current) {
        setRefreshing(false)
        setRefreshProgress(null)
      }
    }
  }

  function stop() {
    setStopping(true)
    if (pendingId !== null) void cancelPendingLoadMore([pendingId])
    else void cancelLoadingMore()
  }

  function handleWatchedKeepPicking(result: WatchedResult) {
    setWatching(false)
    if (!watchedSources.some((source) => source.id === result.id)) {
      setOptimisticWatched({ result, whileSources: watchedSources })
    }
    if (result.presetId) {
      setChosenId(null)
    }
    if (result.queued.length > 0) {
      setPicker((current) => withQueued(current, new Set(result.queued.map(keyOf))))
    }
    offerToast({
      message: strings.watched.added,
      action: { label: strings.watched.open, run: () => navigate("watched") },
    })
  }

  async function submitBatch(
    batchPicks: QueuePick[],
    pickedList: readonly ListedItem[],
    leftOutList: readonly ListedItem[],
    thenLoadMore: boolean,
    singleItem = false,
  ) {
    const replacing = batchPicks.filter((pick) => pick.overwrite).length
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
    setAdding(thenLoadMore ? "page" : "all")
    setError(null)
    try {
      await addManyToQueue(batchPicks, sourceOf(shownListing, activeCookieSource), chosenPackageId)
    } catch (caught) {
      setError(describeDownloadError(caught))
      setAdding(null)
      return
    }
    if (singleItem) {
      const queued = new Set(pickedList.map(itemKey))
      setPicker((current) => withQueued(current, queued))
      setAdding(null)
      return
    }
    const discarded = discardedKeys(leftOutList, bannedKeys)
    const taken = batchPicks.map(({ video }) => ({ site: video.site, videoId: video.videoId }))
    // Not kept if it fails: the downloads are queued, and the next time those items start ticked, as before.
    skipListingItems(shownListing.url, discarded, taken, activeCookieSource).catch(() => {})
    setSkipped((current) => withSkipped(current, discarded, taken))
    if (!thenLoadMore) {
      onAdded()
      return
    }
    const queued = new Set(pickedList.map(itemKey))
    setPicker((current) => withQueued(current, queued))
    setAdding(null)
    void load({ kind: "next" })
  }

  /** Queues the ticked items shown, then closes the card, or with `thenLoadMore` marks them In Downloads (under
   * Discarded) and lists the next ones, ticked, to go on picking, keeping the link in Pending until finished. The new
   * items discarded are kept as skipped for the listing, and in the source watching it, so they start unticked the next
   * time. */
  async function download(thenLoadMore = false) {
    if (!picks || picks.length === 0) return
    const resolvePreset = (item: ListedItem): Preset | null => {
      const pickedId = presetFor(item)?.id ?? null
      return pickedId ? (presets?.presets.find((preset) => preset.id === pickedId) ?? null) : null
    }
    const askItems: ListedItem[] = []
    const askPresets: (Preset | null)[] = []
    for (const item of picked) {
      const pickedPreset = resolvePreset(item)
      if (isVideoEligibleForQuality(item.video) && isAskPreset(pickedPreset)) {
        askItems.push(item)
        askPresets.push(pickedPreset)
      }
    }
    if (askItems.length > 0) {
      setQualityFlow({
        items: askItems,
        presets: askPresets,
        index: 0,
        qualities: new Map(),
        thenLoadMore,
      })
      return
    }
    await submitBatch(picks, picked, leftOut, thenLoadMore)
  }

  async function finishQualityFlow(
    collected: Map<string, QualitySelection>,
    skippedKeysSet: ReadonlySet<string>,
    flow: NonNullable<typeof qualityFlow>,
  ) {
    if (flow.singleItem) {
      const item = flow.items[0]
      const quality = collected.get(itemKey(item))
      if (!quality) return
      const pickedId = presetFor(item)?.id ?? null
      const onePick: QueuePick = {
        video: item.video,
        presetId: pickedId ?? presets?.defaultId ?? "best-video",
        overwrite: item.lastDownload !== null && item.lastDownload.preset === quality.summary,
        folder: null,
        quality,
        clipRange: quality.clipRange,
        exactCut: quality.exactCut,
      }
      await submitBatch([onePick], [item], [], false, true)
      return
    }
    const finalPicked = picked.filter((item) => !skippedKeysSet.has(itemKey(item)))
    const rawPicks = picksFor(finalPicked, selection, presetFor) ?? []
    const finalPicks = rawPicks.map((pick) => {
      const key = `${pick.video.site}\0${pick.video.videoId}`
      const matched = finalPicked.find((item) => `${item.video.site}\0${item.video.videoId}` === key)
      const quality = matched ? collected.get(itemKey(matched)) : undefined
      if (!quality) return pick
      return {
        ...pick,
        overwrite: Boolean(matched?.lastDownload && matched.lastDownload.preset === quality.summary),
        quality,
        clipRange: quality.clipRange,
        exactCut: quality.exactCut,
      }
    })
    if (finalPicks.length === 0) return
    await submitBatch(finalPicks, finalPicked, leftOut, flow.thenLoadMore)
  }

  /** Marks all unticked new items across the listing as skipped and removes the Pending link. */
  async function skipAll() {
    if (isAdding || loading !== null || refreshing) return
    setAdding("skip")
    setError(null)
    try {
      await skipListingItems(shownListing.url, allDiscarded, [], activeCookieSource)
      onSkipped()
    } catch (caught) {
      setError(describeDownloadError(caught))
      setAdding(null)
    }
  }

  const noun = strings.picker.nouns[nounOf(shownListing)]
  const media = mediaCount(shownListing, items, total)
  const loadRow = (more !== null || loading !== null || loadError !== null) && (
    <LoadRow
      loading={loading}
      queued={loadQueued}
      loadProgress={loadProgress}
      kind={shownListing.kind}
      pause={loading === null ? null : pause}
      stopping={stopping}
      canLoad={more !== null}
      count={items.length}
      fresh={items.filter((item) => !isKnown(item)).length}
      total={total}
      media={media}
      pace={more === null ? null : shownListing.pace}
      restMinutes={more === null ? null : restEstimate(shownListing.pace, media)}
      counted={total === null ? counted : null}
      noun={noun}
      slowly={shownListing.kind === "account" && shownListing.siteName === "instagram.com"}
      error={loadError}
      disabled={isAdding || refreshing}
      onLoad={(read) => void load(read)}
      onStop={stop}
    />
  )
  const lastChange = undo.at(-1)
  const listed = joinDetails([
    strings.picker.kinds[shownListing.kind],
    strings.picker.listed(items.length, noun, shownListing.newestOnly && more !== null, total),
  ])
  if (folded && !fullPage) {
    return (
      <FoldedPicker
        listing={shownListing}
        details={joinDetails([listed, shownListing.uploader, shownListing.siteName])}
        picked={picked.length}
        cacheOnDisk={pendingId !== null}
        onExpand={() => setFolded(false)}
        onClose={onClose}
      />
    )
  }
  const content = (
    <>
      <div className="flex gap-4">
        <ListingPicture listing={shownListing} cacheOnDisk={pendingId !== null} />
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <p className="line-clamp-2 font-semibold select-text" data-tooltip={shownListing.title}>
            {shownListing.title}
          </p>
          <p className="flex min-w-0 items-center gap-1.5 text-fg-secondary">
            <SiteIcon page={shownListing.url} site={shownListing.siteName} />
            <span className="truncate">{joinDetails([shownListing.uploader, shownListing.siteName])}</span>
          </p>
          <p className="text-xs text-fg-secondary tabular-nums">{listed}</p>
        </div>
        {(cookieSources.length > 0 || activeCookieSource !== null || Boolean(shownListing.resolvedCookies)) && (
          <CookieSourceSwitcher
            value={activeCookieSource}
            resolvedCookies={shownListing.resolvedCookies ?? null}
            cookieSources={cookieSources}
            disabled={refreshing || loading !== null || isAdding}
            onChange={(next) => void changeCookieSource(next)}
          />
        )}
        <IconButton
          label={strings.openLink}
          icon={ExternalLink}
          onClick={() => void openListingLink(shownListing.url, openWebPage)}
        />
        {pendingId !== null && (
          <IconButton
            label={refreshing ? strings.picker.refreshing : strings.picker.refresh}
            icon={RefreshCw}
            iconClassName={refreshing ? "animate-spin" : undefined}
            disabled={refreshing || loading !== null || isAdding}
            onClick={() => void refresh()}
          />
        )}
        {/* In full page, it leaves it too, folding the card above Pending. */}
        <IconButton
          label={strings.picker.collapse}
          icon={ChevronUp}
          onClick={() => {
            setFullPage(false)
            setFolded(true)
          }}
        />
        <IconButton label={strings.preview.close} icon={X} onClick={onClose} />
      </div>
      {refreshing && <RefreshProgressBanner progress={refreshProgress} kind={shownListing.kind} />}
      {creatingPackage && (
        <PackageDialog
          mode="create"
          initialBaseFolder={presets?.defaultFolder ?? ""}
          onCreated={(created) => setChosenPackageId(created.id)}
          onClose={() => setCreatingPackage(false)}
        />
      )}
      {items.length === 0 ? (
        <p className="text-fg-secondary">{strings.picker.empty}</p>
      ) : (
        <>
          <PickerToolbar
            selectAll={{
              label: strings.picker.selectAllTab[tab],
              checked: selectAll.allSelected,
              indeterminate: selectAll.indeterminate,
              disabled: isAdding || selectAll.selectable.length === 0,
              onChange: (ticked) => setSelection((current) => selectEvery(current, tabItems, ticked, bannedKeys)),
            }}
            count={joinDetails([
              strings.picker.shownCount(shown.length, noun),
              hidden > 0 && strings.picker.hidden(hidden),
            ])}
            undo={{
              change: lastChange,
              titleOf,
              disabled: isAdding,
              onUndo: () => setPicker(undone),
            }}
            typeFilter={{
              counts: types.counts,
              value: types.type,
              onChange: types.choose,
              disabled: isAdding,
            }}
            tabs={
              <SegmentedControl<PickerTab>
                label={strings.picker.tab}
                options={[
                  {
                    value: "selected",
                    label: strings.picker.typeCount(strings.picker.tabs.selected, toDownload.length),
                    hint: strings.picker.tabHints.selected,
                  },
                  {
                    value: "discarded",
                    label: strings.picker.typeCount(strings.picker.tabs.discarded, leftOut.length),
                    hint: strings.picker.tabHints.discarded,
                  },
                ]}
                value={tab}
                onChange={setTab}
              />
            }
            hideDownloaded={{
              pressed: layout.hideDownloaded,
              onChange: (hideDownloaded) => changeLayout((latest) => ({ ...latest, hideDownloaded })),
            }}
            layout={layout}
            onLayoutChange={changeLayout}
            trailing={
              <IconButton
                label={fullPage ? strings.picker.exitFullPage : strings.picker.fullPage}
                icon={fullPage ? Minimize2 : Maximize2}
                onClick={() => setFullPage((wasFull) => !wasFull)}
              />
            }
          />
          {/* The items scroll here, taking what the rest leaves them: of the whole window in full page, else of the
              card's 60%. */}
          <div
            ref={list}
            className={classes("-mx-2 flex min-h-0 flex-col gap-3 overflow-hidden px-2", fullPage && "flex-1")}
          >
            {shown.length === 0 ? (
              <p className="text-fg-secondary">{strings.picker.allHidden}</p>
            ) : tabItems.length === 0 ? (
              <p className="text-fg-secondary">{strings.picker.emptyTabs[tab]}</p>
            ) : (
              <ListedItems
                // Each tab's list of its own, so its scroll starts at the top.
                key={tab}
                items={tabItems}
                layout={layout}
                showUploader={showsUploaders(shownListing)}
                cacheThumbnails={pendingId !== null}
                isSelected={(item) => tab === "selected" && selection.has(itemKey(item))}
                isSkipped={(item) => skippedKeys.has(itemKey(item))}
                bannedTags={(item) => bannedMatches.get(itemKey(item)) ?? EMPTY_STRINGS}
                disabled={isAdding}
                extraMenuItems={(item) =>
                  !isKnown(item) && !isLocked(item) && isVideoEligibleForQuality(item.video)
                    ? [
                        {
                          label: strings.qualityPicker.chooseQuality,
                          icon: SlidersHorizontal,
                          onSelect: () => {
                            const pickedId = presetFor(item)?.id ?? null
                            const pickedPreset = pickedId
                              ? (presets?.presets.find((preset) => preset.id === pickedId) ?? null)
                              : null
                            setQualityFlow({
                              items: [item],
                              presets: [pickedPreset],
                              index: 0,
                              qualities: new Map(),
                              thenLoadMore: false,
                              singleItem: true,
                            })
                          },
                        },
                      ]
                    : []
                }
                onSelect={select}
                onSelectMany={selectMany}
                scrollToItemRef={scrollToItemRef}
                fill
              />
            )}
          </div>
          {loadRow}
          {watching ? (
            <WatchForm
              listing={{ ...shownListing, items: [...items] }}
              selected={picked}
              cookieSource={activeCookieSource}
              resolvedCookies={shownListing.resolvedCookies ?? null}
              onCancel={() => setWatching(false)}
              onWatched={onWatched}
              onWatchedKeepPicking={handleWatchedKeepPicking}
            />
          ) : (
            <div className="flex flex-col items-end gap-2">
              {error && <StatusMessage tone="danger" {...error} />}
              <div className="flex w-full flex-wrap items-center justify-end gap-2">
                {matchedWatched ? (
                  <Button
                    className="mr-auto"
                    variant="secondary"
                    disabled={isAdding || refreshing}
                    data-tooltip={strings.watched.watchedHint}
                    onClick={() => navigate("watched")}
                  >
                    <Check size={14} className="text-success" aria-hidden />
                    {strings.watched.watched}
                  </Button>
                ) : (
                  <Button
                    className="mr-auto"
                    disabled={isAdding || refreshing}
                    data-tooltip={strings.watched.watchHint}
                    onClick={() => setWatching(true)}
                  >
                    {strings.watched.watch}
                  </Button>
                )}
                <div className="flex items-center gap-0.5">
                  <MenuButton
                    label={selectedPackage ? strings.packages.selectedPackage(selectedPackage.name) : strings.packages.noneSelected}
                    icon={PackageIcon}
                    variant="secondary"
                    showLabel
                    disabled={isAdding || refreshing}
                    items={packageChoiceItems({
                      packages,
                      currentPackageId: chosenPackageId,
                      onSelectPackage: (id) => setChosenPackageId(id),
                      onNewPackage: () => setCreatingPackage(true),
                    })}
                  />
                  {selectedPackage && (
                    <IconButton
                      label={strings.packages.clearSelection}
                      icon={Undo2}
                      disabled={isAdding || refreshing}
                      onClick={() => setChosenPackageId(null)}
                    />
                  )}
                </div>
                {hasVideos && (
                  <label
                    className="flex items-center gap-2 text-fg-secondary"
                    data-tooltip={watchedPresetId ? strings.picker.videosStartAsWatchedHint : strings.picker.videosStartAsHint}
                  >
                    {strings.picker.videosStartAs}
                    <SelectInput
                      value={presetId ?? ""}
                      disabled={!presets || isAdding}
                      onChange={(event) => setChosenId(event.target.value)}
                    >
                      {presets?.presets.map((preset) => (
                        <option key={preset.id} value={preset.id}>
                          {preset.name}
                        </option>
                      ))}
                    </SelectInput>
                  </label>
                )}
                {allPicked.length === 0 && (
                  <Button
                    variant="secondary"
                    loading={adding === "skip"}
                    disabled={isAdding || loading !== null || refreshing}
                    data-tooltip={strings.picker.skipAllHint(allDiscarded.length, noun)}
                    onClick={() => void skipAll()}
                  >
                    {strings.picker.skipAll}
                  </Button>
                )}
                {more !== null && (
                  <Button
                    data-tooltip={strings.picker.downloadAndLoadMoreHint(noun)}
                    loading={adding === "page"}
                    disabled={nothingPicked || adding === "all" || adding === "skip" || loading !== null || refreshing}
                    onClick={() => void download(true)}
                  >
                    {strings.picker.downloadAndLoadMore(picked.length)}
                  </Button>
                )}
                <Button
                  variant="primary"
                  loading={adding === "all"}
                  disabled={nothingPicked || adding === "page" || adding === "skip" || refreshing}
                  onClick={() => void download()}
                >
                  {strings.picker.download(picked.length)}
                </Button>
              </div>
            </div>
          )}
        </>
      )}
      {qualityFlow && qualityFlow.items[qualityFlow.index] && (
        <QualityPickerModal
          video={qualityFlow.items[qualityFlow.index].video}
          basePreset={qualityFlow.presets[qualityFlow.index]}
          cookieSource={activeCookieSource}
          isOverwrite={qualityFlow.items[qualityFlow.index].lastDownload !== null}
          batchProgress={
            qualityFlow.items.length > 1
              ? { current: qualityFlow.index + 1, total: qualityFlow.items.length }
              : null
          }
          onSkip={
            qualityFlow.items.length > 1
              ? () => {
                  const skippedKey = itemKey(qualityFlow.items[qualityFlow.index])
                  const nextIdx = qualityFlow.index + 1
                  if (nextIdx < qualityFlow.items.length) {
                    setQualityFlow({ ...qualityFlow, index: nextIdx })
                  } else {
                    const nextQualities = new Map(qualityFlow.qualities)
                    setQualityFlow(null)
                    void finishQualityFlow(nextQualities, new Set([skippedKey]), qualityFlow)
                  }
                }
              : undefined
          }
          onConfirm={async (selection) => {
            const currentItem = qualityFlow.items[qualityFlow.index]
            const nextQualities = new Map(qualityFlow.qualities)
            nextQualities.set(itemKey(currentItem), selection)
            const nextIdx = qualityFlow.index + 1
            if (nextIdx < qualityFlow.items.length) {
              setQualityFlow({ ...qualityFlow, index: nextIdx, qualities: nextQualities })
            } else {
              const flowSnapshot = qualityFlow
              setQualityFlow(null)
              const omitted = new Set(
                flowSnapshot.items
                  .map(itemKey)
                  .filter((key) => !nextQualities.has(key)),
              )
              await finishQualityFlow(nextQualities, omitted, flowSnapshot)
            }
          }}
          onClose={() => setQualityFlow(null)}
        />
      )}
    </>
  )
  if (!fullPage) return content
  // Over the whole window but its title bar (the tabs' row, 56 px), the list taking what the rest leaves it; the card it
  // came from stays where it was. The title bar stays in sight and in reach: Windows' Snap Layouts window sits over its
  // Maximize (Fuzen-Kit's plugin), so a button of the picker's there would open Snap Layouts. Kept mounted while out of sight so
  // switching to Watched and returning to Pending preserves scroll position and state.
  return createPortal(
    <div
      role="dialog"
      aria-label={shownListing.title}
      hidden={outOfSight}
      className={classes(
        "fixed inset-x-0 top-14 bottom-0 z-40 flex flex-col gap-4 overflow-y-auto bg-bg p-6",
        outOfSight && "hidden",
      )}
    >
      {content}
    </div>,
    document.body,
  )
}

function flushSavedTicks(
  id: number,
  ticks: SavedTicks,
  savingRef: { current: boolean },
  queuedRef: { current: SavedTicks | null },
): void {
  if (savingRef.current) {
    queuedRef.current = ticks
    return
  }
  savingRef.current = true
  void savePendingListingTicks(id, ticks)
    .catch(() => {
      // Best effort: ticks stay in memory for this session.
    })
    .finally(() => {
      savingRef.current = false
      const next = queuedRef.current
      queuedRef.current = null
      if (next) flushSavedTicks(id, next, savingRef, queuedRef)
    })
}

interface FoldedPickerProps {
  listing: Listing
  /** What it is, how many it lists, its uploader and site, for the hover text. */
  details: string
  /** How many items are ticked. */
  picked: number
  cacheOnDisk?: boolean
  onExpand: () => void
  onClose: () => void
}

/** The picker folded to one line: the channel's or account's picture, the site's icon (else its name), the listing's
 * name and how many items are ticked, which opens it again; its page and details in the hover text. What's ticked and
 * what's loaded stay, and loading goes on. */
function FoldedPicker({ listing, details, picked, cacheOnDisk = false, onExpand, onClose }: FoldedPickerProps) {
  return (
    <div className="flex items-center gap-2">
      <button
        type="button"
        aria-expanded={false}
        data-tooltip={strings.picker.foldedHint(listing.url, details)}
        onClick={onExpand}
        className="flex min-w-0 flex-1 items-center gap-2 rounded-md text-left focus-visible:outline-2 focus-visible:outline-accent"
      >
        <ListingPicture listing={listing} size="tiny" cacheOnDisk={cacheOnDisk} />
        <SiteIcon
          page={listing.url}
          site={listing.siteName}
          fallback={
            <span className="shrink-0 text-fg-secondary">{`${listing.siteName}${strings.separator.trimEnd()}`}</span>
          }
        />
        <span className="truncate font-medium">{listing.title}</span>
        <span className="shrink-0 text-fg-secondary tabular-nums">
          {`${strings.separator.trimStart()}${strings.picker.picked(picked)}`}
        </span>
      </button>
      <IconButton label={strings.picker.expand} icon={ChevronDown} aria-expanded={false} onClick={onExpand} />
      <IconButton label={strings.preview.close} icon={X} onClick={onClose} />
    </div>
  )
}

function RefreshProgressBanner({ progress, kind }: { progress: ListingProgress | null; kind: Listing["kind"] }) {
  const display = useListingProgressDisplay(progress, kind, strings.picker.refreshing)
  return (
    <div className="relative overflow-hidden rounded-md border border-line bg-input/60 px-3 pt-1.5 pb-[calc(0.375rem+var(--progress-bar-height,4px))]">
      <p className="text-xs text-fg-secondary tabular-nums">{display.text}</p>
      <ProgressBar value={display.fraction} label={display.text} rounded="none" />
    </div>
  )
}

interface LoadRowProps {
  loading: Loading | null
  queued: boolean
  loadProgress: ListingProgress | null
  kind: Listing["kind"]
  /** The site makes the load wait (X's limit on how far an account is listed at a time): it goes on by itself. */
  pause: ListingPause | null
  stopping: boolean
  /** There's more to list. */
  canLoad: boolean
  /** How many are listed so far, how many of them the history and the queue don't have, and how many there are in all
   * when the site says. */
  count: number
  fresh: number
  total: number | null
  /** Without a total, on an account whose site counts its photos and videos instead (X): that count, and how many of
   * them the posts listed so far hold. */
  media: MediaCount | null
  /** On a site that lists only so far at a time (X): how far, and how many minutes listing the rest takes when it
   * takes a wait or more. */
  pace: ListingPace | null
  restMinutes: number | null
  /** Without a total, whether another read is counting it, or couldn't. */
  counted: Counted
  noun: readonly [string, string]
  /** Instagram: Load All goes a page at a time, slowly, which a line under it says. */
  slowly: boolean
  error: ErrorDescription | null
  disabled: boolean
  onLoad: (read: MoreRead) => void
  onStop: () => void
}

/**
 * Under the items: Load More, Load New and Load All (with how many there are, when the site says or another read
 * counted them, or on X how many photos and videos the site counts), or while Load New or Load All lists them, how many
 * are listed so far and how many are new, and Stop. While the site makes a load wait (X), "Paused by X, resuming at…"
 * with the time left takes the count's place, Load More's too. On an X account too big to list in one go, a line under
 * them says how X paces it and how long the rest takes. What went wrong shows over them, and they stay to try again.
 */
function LoadRow({
  loading,
  queued,
  loadProgress,
  kind,
  pause,
  stopping,
  canLoad,
  count,
  fresh,
  total,
  media,
  pace,
  restMinutes,
  counted,
  noun,
  slowly,
  error,
  disabled,
  onLoad,
  onStop,
}: LoadRowProps) {
  const text = strings.picker
  const rest = restMinutes === null ? null : text.roughTime(restMinutes)
  const waitMinutes = pace === null ? 0 : Math.round(pace.pauseSeconds / 60)
  const note = pause
    ? text.pausedNote(noun, rest)
    : pace !== null && rest !== null
      ? loading === null
        ? text.paceBefore(pace.items, waitMinutes, noun, rest)
        : loading === "all"
          ? text.paceWhile(pace.items, waitMinutes, noun, rest)
          : null
      : null
  const fallbackStatus = loading === "next" ? text.loadingMore(noun) : text.loadingAll(count, total, noun, fresh, media)
  const display = useListingProgressDisplay(loadProgress, kind, fallbackStatus)
  const overallFraction =
    loading === "all" && total !== null && total > 0
      ? Math.min(count / total, 1)
      : loading === "all" && total === null && media && media.total > 0 && media.listed < media.total
        ? Math.min(media.listed / media.total, 1)
        : undefined
  const barFraction = display.fraction ?? overallFraction
  return (
    <div className="flex flex-col items-center gap-2">
      {error && <StatusMessage tone="danger" {...error} />}
      {loading !== null || pause ? (
        <>
          <div
            className={classes(
              "relative flex flex-col items-center gap-1",
              !pause &&
                !queued &&
                "w-full max-w-lg overflow-hidden rounded-lg border border-line bg-card px-4 pt-2.5 pb-[calc(0.625rem+var(--progress-bar-height,4px))]",
            )}
          >
            <div className="flex items-center gap-3">
              {!pause &&
                (queued ? (
                  <Clock size={14} className="shrink-0 text-fg-secondary" aria-hidden />
                ) : (
                  <Loader2 size={14} className="shrink-0 animate-spin text-accent" aria-hidden />
                ))}
              {pause ? (
                <PausedStatus key={pause.until} pause={pause} />
              ) : queued ? (
                <p className="text-fg-secondary" role="status">
                  {text.queuedToLoadMore}
                </p>
              ) : (
                <p className="text-fg-secondary tabular-nums" role="status">
                  {loading === "next" ? display.text : text.loadingAll(count, total, noun, fresh, media)}
                </p>
              )}
              <Button size="sm" disabled={stopping} onClick={onStop}>
                {text.stopLoading}
              </Button>
            </div>
            {!pause && !queued && loading !== "next" && loadProgress !== null && (
              <p className="text-xs text-fg-muted tabular-nums">{display.text}</p>
            )}
            {!pause && !queued && <ProgressBar value={barFraction} label={display.text} />}
          </div>
          {note ? (
            <p className="max-w-xl text-center text-xs text-fg-secondary">{note}</p>
          ) : (
            slowly && <p className="text-center text-xs text-fg-secondary">{text.loadingSlowly}</p>
          )}
        </>
      ) : (
        canLoad && (
          <>
            <div className="flex items-center gap-2">
              <Button
                size="sm"
                disabled={disabled || loading !== null}
                data-tooltip={text.loadMoreHint(noun)}
                onClick={() => onLoad({ kind: "next" })}
              >
                {text.loadMore}
              </Button>
              <Button
                size="sm"
                disabled={disabled || loading !== null}
                data-tooltip={text.loadNewHint(LOAD_NEW_COUNT, noun)}
                onClick={() => onLoad({ kind: "new", count: LOAD_NEW_COUNT })}
              >
                {text.loadNew(LOAD_NEW_COUNT)}
              </Button>
              <Button
                size="sm"
                disabled={disabled || loading !== null}
                data-tooltip={text.loadAllHint(count, total, noun, counted, media)}
                onClick={() => onLoad({ kind: "all" })}
              >
                {text.loadAll(total, media?.total ?? null)}
              </Button>
            </div>
            {note && <p className="max-w-xl text-center text-xs text-fg-secondary">{note}</p>}
          </>
        )
      )}
    </div>
  )
}

/** "Paused by X, resuming at 1:42 AM (12:31 left)", counting down. Shown only while the site makes a load wait, so
 * its clock starts with the wait. */
function PausedStatus({ pause }: { pause: ListingPause }) {
  const timeLeft = useTimeLeft(pause.until)
  return (
    <p className="text-fg-secondary tabular-nums" role="status">
      {strings.picker.pausedBySite(pause.site, formatClockTime(pause.until), timeLeft)}
    </p>
  )
}

/** How large a listing's picture shows: on the picker, on a watched source's card, on a pending link's row, or on the
 * picker's folded line, where
 * a playlist shows none (its first video's thumbnail isn't its own picture) and a channel or an account none while it
 * has none. */
const PICTURE_SIZES = {
  large: { round: "size-24", thumbnail: "w-44" },
  small: { round: "size-14", thumbnail: "w-24" },
  /** A link's row in Pending, once its picker listed it. */
  row: { round: "size-12", thumbnail: "w-24" },
  /** A compact Feeds source row. */
  compact: { round: "size-7", thumbnail: "h-7 w-12" },
  tiny: { round: "size-6", thumbnail: null },
} as const

/** A channel's or an account's picture, round, or a playlist's first thumbnail. */
export function ListingPicture({
  listing,
  size = "large",
  cacheOnDisk = false,
}: {
  listing: Pick<Listing, "kind" | "thumbnailUrl">
  size?: keyof typeof PICTURE_SIZES
  cacheOnDisk?: boolean
}) {
  const sizes = PICTURE_SIZES[size]
  const { url, fallbackUrl } = previewImageSource(listing.thumbnailUrl, cacheOnDisk)
  const { source, advance } = useImageSource(url, fallbackUrl)
  if (listing.kind === "playlist") {
    if (!sizes.thumbnail) return null
    return <Thumbnail key={listing.thumbnailUrl} url={url} fallbackUrl={fallbackUrl} className={sizes.thumbnail} />
  }
  if (size === "tiny" && !source) return null
  return (
    <div className={classes("shrink-0 overflow-hidden rounded-full bg-input", sizes.round)}>
      {source && (
        <img
          key={source}
          src={sitePictureUrl(source)}
          alt=""
          draggable={false}
          referrerPolicy="no-referrer"
          className="size-full object-cover"
          onError={advance}
        />
      )}
    </div>
  )
}

interface ListedRowProps {
  item: ListedItem
  /** Left unticked the last time its listing was downloaded from: marked Skipped. */
  skipped?: boolean
  /** Matched banned Pixiv tags on this item, if any. */
  banned?: readonly string[]
  /** Lets locked posts be ticked (Watched's Requires Subscription and Skipped Before). */
  allowLocked?: boolean
  /** A playlist's items may come from several uploaders; a channel's or an account's all come from it. */
  showUploader: boolean
  /** The watched source that found it, in All New Items, first in its details. */
  source?: string | null
  cacheThumbnails?: boolean
  selected: boolean
  disabled: boolean
  onSelect: (ticked: boolean) => void
  extraMenuItems?: readonly MenuItem[]
  rowRef?: Ref<HTMLLIElement>
  rowKey?: string
}

const LISTED_ROW_ESTIMATE = 68

/**
 * One item of the picker: its box, thumbnail, title, and "date · length" or what a post holds. Greyed when the history
 * or the queue has it, with Downloaded or In Queue.
 */
export function ListedRow({
  item,
  skipped = false,
  banned = EMPTY_STRINGS,
  allowLocked = false,
  showUploader,
  source = null,
  cacheThumbnails = false,
  selected,
  disabled,
  onSelect,
  extraMenuItems,
  rowRef,
  rowKey,
}: ListedRowProps) {
  const { previewImages } = useAppActions()
  const { video, lastDownload } = item
  const copyLink = useCopyLink()
  const row = useRef<HTMLLIElement>(null)
  const setRowRef = useCallback(
    (node: HTMLLIElement | null) => {
      row.current = node
      return assignRef(rowRef, node)
    },
    [rowRef],
  )
  const menu = useContextMenu(row)
  const locked = isLocked(item)
  const known = isKnown(item) || (locked && !allowLocked)
  const queued = isQueued(item)
  const untickable = !isSelectable(item, allowLocked)
  const thumbnail = previewImageSource(video.thumbnailUrl, cacheThumbnails)
  const gallery = videoGalleryInfo(video)
  const openGallery = gallery
    ? () =>
        previewImages({
          title: video.title,
          subtitle: joinDetails([video.uploader, video.siteName]),
          url: video.url,
          images: gallery.images,
          fanboxUrl: gallery.fanboxOnDemand ? video.url : null,
          cacheOnDisk: cacheThumbnails,
        })
    : undefined
  return (
    <li
      ref={setRowRef}
      data-row-key={rowKey}
      data-item={itemKey(item)}
      data-select-key={itemKey(item)}
      data-select-disabled={disabled || untickable ? "true" : undefined}
      tabIndex={openGallery ? 0 : undefined}
      className="flex items-center gap-1 rounded-md focus-visible:outline-2 focus-visible:outline-accent"
      onContextMenu={menu.onContextMenu}
      onKeyDown={(event) => {
        if (menu.openFromKey(event)) return
        if (openGallery && event.key === " " && event.target === row.current && !event.altKey && !event.ctrlKey && !event.metaKey) {
          event.preventDefault()
          openGallery()
        }
      }}
    >
      <label
        className={classes(
          "flex min-w-0 flex-1 items-center gap-3 rounded-md px-2 py-1.5 transition-colors",
          untickable ? "cursor-default" : "cursor-pointer hover:bg-input",
        )}
      >
        <input
          type="checkbox"
          className="size-4 shrink-0 accent-accent"
          aria-label={strings.picker.select}
          checked={selected && !untickable}
          disabled={disabled || untickable}
          onChange={(event) => onSelect(event.target.checked)}
        />
        <Thumbnail
          key={video.thumbnailUrl}
          url={thumbnail.url}
          fallbackUrl={thumbnail.fallbackUrl}
          className={classes("w-24", known && "opacity-50")}
        />
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <p className={classes("truncate", known && "text-fg-muted")} data-tooltip={video.title}>
            {video.title}
          </p>
          <p className="truncate text-xs text-fg-secondary tabular-nums">{listedDetails(item, showUploader, source)}</p>
        </div>
        {locked ? (
          <span
            className="shrink-0 rounded-full border border-line px-1.5 text-xs text-fg-secondary"
            data-tooltip={strings.picker.lockedHint(video.fanbox?.fee ?? 0)}
          >
            {strings.picker.locked(video.fanbox?.fee ?? 0)}
          </span>
        ) : queued ? (
          <span
            className="shrink-0 rounded-full border border-line px-1.5 text-xs text-fg-secondary"
            data-tooltip={strings.picker.inQueueHint}
          >
            {strings.picker.inQueue}
          </span>
        ) : lastDownload ? (
          <span
            className="shrink-0 rounded-full border border-line px-1.5 text-xs text-fg-secondary"
            data-tooltip={strings.preview.alreadyDownloaded(formatDay(lastDownload.downloadedAt), lastDownload.preset)}
          >
            {strings.picker.downloaded}
          </span>
        ) : banned.length > 0 ? (
          <span
            className="shrink-0 rounded-full border border-warning/40 bg-warning/10 px-1.5 text-xs text-warning"
            data-tooltip={strings.picker.bannedTagHint(banned)}
          >
            {strings.picker.bannedTag}
          </span>
        ) : (
          skipped && (
            <span
              className="shrink-0 rounded-full border border-line px-1.5 text-xs text-fg-secondary"
              data-tooltip={strings.picker.skippedHint}
            >
              {strings.picker.skipped}
            </span>
          )
        )}
      </label>
      <div className="mr-1 flex shrink-0 items-center gap-1">
        {gallery && openGallery && <ImagesBadge variant="row" count={gallery.count} onClick={openGallery} />}
        <IconButton
          label={strings.openLink}
          icon={ExternalLink}
          onClick={() => void openListingLink(video.url, openWebPage)}
        />
      </div>
      {menu.at && (
        <ContextMenu
          label={strings.tiles.menu(video.title)}
          items={[
            ...(openGallery ? [{ label: strings.imageGallery.previewImages, icon: Images, onSelect: openGallery }] : []),
            { label: strings.openLink, icon: ExternalLink, onSelect: () => void openWebPage(video.url).catch(() => {}) },
            { label: strings.copyLink.label, icon: Link, onSelect: () => copyLink(video.url) },
            ...(extraMenuItems ?? []),
          ]}
          at={menu.at}
          onClose={menu.close}
        />
      )}
    </li>
  )
}

interface ListedItemsProps<Item extends ListedItem> {
  items: readonly Item[]
  layout: PickerLayout
  /** Lets locked posts be ticked (Watched's Requires Subscription and Skipped Before). */
  allowLocked?: boolean
  /** A playlist's items may come from several uploaders; a channel's or an account's all come from it. */
  showUploader: boolean
  /** In All New Items, the watched source that found each item: named under its picture and first in its details. */
  sourceOf?: (item: Item) => string
  cacheThumbnails?: boolean
  isSelected: (item: Item) => boolean
  /** Left unticked the last time the listing was downloaded from: marked Skipped. */
  isSkipped?: (item: Item) => boolean
  /** Matched banned Pixiv tags for an item, if any. */
  bannedTags?: (item: Item) => readonly string[]
  disabled: boolean
  onSelect: (item: Item, ticked: boolean) => void
  onSelectMany?: (items: Item[], ticked: boolean) => void
  extraMenuItems?: (item: Item) => readonly MenuItem[]
  /** In All New Items and the listing picker: the items take what the height around them leaves (a column that shrinks
   * to the view, or the picker's card or full page), rather than at most 28 rem or half the window. */
  fill?: boolean
  /** Optional scroll-to-key callback populated once laid out (used by ListingPicker's Load New). */
  scrollToItemRef?: RefObject<((key: string) => boolean) | null>
}

/**
 * A listing's items as the picker's view shows them: a row each (List), or their pictures (Masonry, Gallery), each with
 * its box. Gallery cuts a video's picture to 16:9 and a post's to a square. They scroll on their own and virtualize
 * off-screen rows/blocks.
 */
export function ListedItems<Item extends ListedItem>({
  items,
  layout,
  allowLocked = false,
  showUploader,
  sourceOf,
  cacheThumbnails = false,
  isSelected,
  isSkipped,
  bannedTags,
  disabled,
  onSelect,
  onSelectMany,
  extraMenuItems,
  fill = false,
  scrollToItemRef,
}: ListedItemsProps<Item>) {
  const copyLink = useCopyLink()
  const { previewImages } = useAppActions()
  const height = fill ? "min-h-0" : "max-h-[min(28rem,50vh)]"
  const byKey = new Map(items.map((item) => [itemKey(item), item]))
  const listScrollerRef = useRef<HTMLUListElement | null>(null)
  const [listScrollerEl, setListScrollerEl] = useState<HTMLUListElement | null>(null)
  const orderedKeys = useMemo(() => items.map(itemKey), [items])
  const { bindContainer, bindOverlay, handleToggle } = useMarqueeSelection({
    enabled: !disabled,
    scrollRef: layout.view === "list" ? listScrollerRef : undefined,
    orderedKeys,
    isSelected: (key) => {
      const item = byKey.get(key)
      return item ? isSelected(item) : false
    },
    isDisabled: (key) => {
      const item = byKey.get(key)
      return !item || !isSelectable(item, allowLocked)
    },
    onCommit: (keys, ticked) => {
      const batch = keys.flatMap((key) => {
        const item = byKey.get(key)
        return item && isSelectable(item, allowLocked) ? [item] : []
      })
      if (batch.length === 0) return
      if (onSelectMany) onSelectMany(batch, ticked)
      else for (const item of batch) onSelect(item, ticked)
    },
  })
  const bindListScroller = useCallback(
    (node: HTMLUListElement | null) => {
      listScrollerRef.current = node
      setListScrollerEl((current) => (current === node ? current : node))
      return assignRef(bindContainer, node)
    },
    [bindContainer],
  )
  const listRows = useVirtualRows({
    keys: orderedKeys,
    scrollElement: listScrollerEl,
    offset: 0,
    estimate: LISTED_ROW_ESTIMATE,
    overscan: DEFAULT_OVERSCAN,
    enabled: layout.view === "list",
  })
  useLayoutEffect(() => {
    if (!scrollToItemRef || layout.view !== "list") return
    scrollToItemRef.current = (key: string) => {
      if (!listScrollerEl) return false
      const index = orderedKeys.indexOf(key)
      const top = index === -1 ? undefined : listRows.layout.starts[index]
      if (top === undefined) return false
      listScrollerEl.scrollTo({ top, behavior: "smooth" })
      return true
    }
    return () => {
      scrollToItemRef.current = null
    }
  }, [scrollToItemRef, layout.view, listScrollerEl, orderedKeys, listRows.layout.starts])
  if (layout.view === "list") {
    return (
      <>
        <ul ref={bindListScroller} className={classes("-mx-2 flex flex-col overflow-y-auto", height)}>
          {listRows.before > 0 && <li aria-hidden style={{ height: listRows.before }} />}
          {items.slice(listRows.first, listRows.last + 1).map((item) => {
            const key = itemKey(item)
            return (
              <ListedRow
                key={key}
                item={item}
                skipped={isSkipped?.(item) ?? false}
                banned={bannedTags?.(item) ?? EMPTY_STRINGS}
                allowLocked={allowLocked}
                showUploader={showUploader}
                source={sourceOf?.(item) ?? null}
                cacheThumbnails={cacheThumbnails}
                selected={isSelected(item)}
                disabled={disabled}
                onSelect={(ticked) => handleToggle(key, ticked)}
                extraMenuItems={extraMenuItems?.(item)}
                rowRef={listRows.measure}
                rowKey={key}
              />
            )
          })}
          {listRows.after > 0 && <li aria-hidden style={{ height: listRows.after }} />}
        </ul>
        <MarqueeOverlay boxRef={bindOverlay} />
      </>
    )
  }
  const posts = items.some((item) => item.video.post !== null)
  return (
    <>
      <MediaTiles
        containerRef={bindContainer}
        scrollToKeyRef={scrollToItemRef}
        tiles={items.map((item) =>
          listedTile(
            item,
            allowLocked,
            showUploader,
            sourceOf?.(item) ?? null,
            cacheThumbnails,
            isSelected(item),
            isSkipped?.(item) ?? false,
            bannedTags?.(item) ?? EMPTY_STRINGS,
            (ticked) => handleToggle(itemKey(item), ticked),
            copyLink,
            previewImages,
            extraMenuItems?.(item),
          ),
        )}
        view={layout.view}
        size={layout.size}
        galleryRatio={posts ? 1 : 16 / 9}
        disabled={disabled}
        className={classes("-mx-1", height)}
      />
      <MarqueeOverlay boxRef={bindOverlay} />
    </>
  )
}

/** An item as a picture: its title and details as its hover text, its length or what a post holds in its corner, and
 * Downloaded or In Queue under it, after the source that found it in All New Items. */
function listedTile(
  item: ListedItem,
  allowLocked: boolean,
  showUploader: boolean,
  source: string | null,
  cacheThumbnails: boolean,
  selected: boolean,
  skipped: boolean,
  banned: readonly string[],
  onToggle: (ticked: boolean) => void,
  copyLink: (url: string) => void,
  previewImages: (request: MultiImageRequest) => void,
  extraMenuItems?: readonly MenuItem[],
): MediaTile {
  const { video, lastDownload } = item
  const queued = isQueued(item)
  const locked = isLocked(item)
  const untickable = !isSelectable(item, allowLocked)
  const fee = video.fanbox?.fee ?? 0
  const post = video.post
  const fileCount = post ? post.images + post.videos + post.others : 0
  const onlyVideo = post !== null && fileCount === 1 && post.videos === 1
  const thumbnail = previewImageSource(video.thumbnailUrl, cacheThumbnails)
  const gallery = videoGalleryInfo(video)
  const openGallery = gallery
    ? () =>
        previewImages({
          title: video.title,
          subtitle: listedDetails(item, showUploader, source),
          url: video.url,
          images: gallery.images,
          fanboxUrl: gallery.fanboxOnDemand ? video.url : null,
          cacheOnDisk: cacheThumbnails,
        })
    : undefined
  const known = locked
    ? strings.picker.lockedHint(fee)
    : queued
      ? strings.picker.inQueueHint
      : lastDownload
        ? strings.preview.alreadyDownloaded(formatDay(lastDownload.downloadedAt), lastDownload.preset)
        : banned.length > 0
          ? strings.picker.bannedTagHint(banned)
          : skipped && strings.picker.skippedHint
  return {
    key: itemKey(item),
    thumbnailUrl: thumbnail.url,
    fallbackThumbnailUrl: thumbnail.fallbackUrl,
    fallbackIcon: post && !onlyVideo ? Images : Film,
    label: video.title,
    hint: [video.title, listedDetails(item, showUploader, source), known].filter(Boolean).join("\n"),
    picked: selected,
    locked: untickable,
    ratio: post ? 4 / 5 : 16 / 9,
    corner:
      video.durationSeconds !== null ? (
        <TileLabel>{formatDuration(video.durationSeconds)}</TileLabel>
      ) : gallery && openGallery ? (
        <ImagesBadge variant="tile" count={gallery.count} onClick={openGallery} />
      ) : fileCount > 1 ? (
        <TileLabel>
          <span className="flex items-center gap-1">
            <Images size={12} />
            {fileCount}
          </span>
        </TileLabel>
      ) : onlyVideo ? (
        <span className="block rounded bg-accent-fill p-1 text-on-accent">
          <Play size={10} fill="currentColor" />
        </span>
      ) : null,
    mark: locked
      ? { text: joinDetails([strings.picker.locked(fee), source]), tone: "plain" }
      : queued
        ? { text: joinDetails([strings.picker.inQueue, source]), tone: "plain" }
      : lastDownload
        ? { text: joinDetails([strings.picker.downloaded, source]), tone: "done" }
        : banned.length > 0
          ? { text: joinDetails([strings.picker.bannedTag, source]), tone: "plain" }
          : skipped
            ? { text: joinDetails([strings.picker.skipped, source]), tone: "plain" }
            : source
              ? { text: source, tone: "plain" }
              : null,
    menuLabel: strings.tiles.menu(video.title),
    menuItems: () => [
      ...(openGallery ? [{ label: strings.imageGallery.previewImages, icon: Images, onSelect: openGallery }] : []),
      { label: strings.openLink, icon: ExternalLink, onSelect: () => void openWebPage(video.url).catch(() => {}) },
      { label: strings.copyLink.label, icon: Link, onSelect: () => copyLink(video.url) },
      ...(extraMenuItems ?? []),
    ],
    onToggle,
    onPreview: openGallery,
  }
}
