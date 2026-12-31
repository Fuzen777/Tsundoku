import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react"
import { useQueryClient } from "@tanstack/react-query"
import { PanelLeftClose, PanelLeftOpen } from "lucide-react"
import { NotificationBell, NotificationHistoryDrawer, TitleBarUpdateButton, useToast } from "@fuzen/ui/react"
import { ThemeButton, TitleBar, useFuzenUpdater, watchMissedNotifications, watchOpenedNotifications } from "@fuzen/ui/tauri/react"
import {
  addLinkToPick,
  addPendingLinks,
  addPendingLinksFromFiles,
  addTorrentLinks,
  addTorrentWebLinks,
  attachPendingListing,
  checkWatchedSources,
  clipboardText,
  confirmWithUser,
  linksInCopy,
  linksInText,
  listingKind,
  onMirrorFolded,
  onNavigateView,
  onShowLinkFromBrowser,
  onTorrentsOpened,
  pendingLinkPicked,
  queryKeys,
  saveUpdateMode,
  saveVisitedView,
  showMainWindow,
  takeOpenedTorrents,
} from "./api"
import type { AddedTorrents } from "./bindings/AddedTorrents"
import type { CookieSource } from "./bindings/CookieSource"
import type { ExplainTarget } from "./bindings/ExplainTarget"
import type { FoldedMirror } from "./bindings/FoldedMirror"
import type { FolderRule } from "./bindings/FolderRule"
import type { FoundLinks } from "./bindings/FoundLinks"
import type { ListingKind } from "./bindings/ListingKind"
import type { PendingLink } from "./bindings/PendingLink"
import type { PreviewSource } from "./bindings/PreviewSource"
import type { QueueItem } from "./bindings/QueueItem"
import type { Torrent } from "./bindings/Torrent"
import type { WatchedSource } from "./bindings/WatchedSource"
import { ChaptersContext, type ChapterTarget, type ShownChapters } from "./chapters"
import { AddBar, type AddBarHandle } from "./components/AddBar"
import { BatchPatternDialog } from "./components/BatchPatternDialog"
import { ExplainRuleModal } from "./components/ExplainRuleModal"
import { AppTitle } from "./components/AppTitle"
import { BandwidthMeter } from "./components/BandwidthMeter"
import { Button } from "./components/Button"
import { Card } from "./components/Card"
import { IconButton } from "./components/IconButton"
import { PreviewCard } from "./components/PreviewCard"
import { FilePreviewLightbox } from "./components/preview/FilePreviewLightbox"
import { MultiImageGallery } from "./components/preview/MultiImageGallery"
import { Sidebar } from "./components/Sidebar"
import { StatusMessage } from "./components/StatusMessage"
import { classes } from "./components/styles"
import { PauseButton } from "./components/PauseButton"
import { PixivWarningNotice } from "./components/PixivWarningNotice"
import { ExtensionUpdateBanner } from "./components/ExtensionUpdateBanner"
import { ExactBandwidthBanner } from "./components/ExactBandwidth"
import { LongPathsBanner } from "./components/LongPathsControl"
import { ViewTabs } from "./components/ViewTabs"
import { WhatsNewDialog } from "./components/WhatsNewDialog"
import { UpdaterContext } from "./useAppUpdateOffer"
import { describeDownloadError, describeWatchedError, type ErrorDescription } from "./errors"
import { ASK_BEFORE_ADDING_OVER, checkingTime, type LinkFilesRead, readLinkFiles } from "./linkFiles"
import {
  AppActionsContext,
  mainNavItems,
  settingsNavItem,
  type HistoryTarget,
  type PresetsTarget,
  type RulesTarget,
  type SettingsPlace,
  type SettingsTarget,
  type ViewId,
} from "./navigation"
import { pendingBadgeCount } from "./pendingLinks"
import { allNewClearedTarget, asStartView, followSmartTarget, recordVisitedView } from "./startPage"
import { useArrivalSwitch } from "./arrivalSwitch"
import {
  changeListArrangements,
  useAddingOptions,
  useAppearanceOptions,
  useAppInfo,
  useBrowserStatus,
  usePendingLinks,
  useQueue,
  useTorrents,
  useSaveAppearanceOptions,
  useToolsNeedSetup,
  useWatchedArrangement,
  useWatchedOptions,
  useWatchedSources,
} from "./queries"
import { useAppShortcuts, useWindowPaste } from "./shortcuts"
import { useSidebarFold } from "./sidebarFold"
import { outdatedBrowser } from "./browserRows"
import { strings } from "./strings"
import { keptPicker } from "./keptPickers"
import { useLibtorrentAnnouncement } from "./libtorrentRelease"
import type { MultiImageRequest } from "./multiImagePreview"
import { addedMessage, addedTogether, NOTHING_ADDED, torrentRuns, unfinishedTorrentCount } from "./torrents"
import { checkAllIdle, checkAllSources, newCount } from "./watchedSources"
import { useWindowBackdrop } from "./theme"
import { useCheckFinished, useWatchedCheckWave } from "./watchedCheckWave"
import { prefersReducedMotion } from "./motion"
import { DetailsDockContext } from "./tileRows"
import { useOfferToast } from "./undo"
import { type Drop, useLinkDrop, usePreview } from "./usePreview"
import { HistoryView } from "./views/HistoryView"
import { PendingView } from "./views/PendingView"
import { PresetsView } from "./views/PresetsView"
import { QueueView } from "./views/QueueView"
import { RulesView } from "./views/RulesView"
import { SettingsView } from "./views/SettingsView"
import { SetupView } from "./views/SetupView"
import { TorrentsView } from "./views/TorrentsView"
import { WatchedView } from "./views/WatchedView"
import type { RuleFilter } from "./views/rules/ruleFilters"

/** How long Paste Link's note stays beside it. */
const PASTE_NOTE_MS = 6000

/** The window's views under the title bar's tabs, opening on `initialView` (Start Page, read before the first render). */
export function App({ initialView = "queue" }: { initialView?: ViewId }) {
  const [view, setShownView] = useState<ViewId>(initialView)
  // What the history shows when a watched source's Show Downloads in History opens it, until another view is opened.
  const [historyTarget, setHistoryTarget] = useState<HistoryTarget | null>(null)
  // What Rules filters to or opens as a draft when another view opens it, until another view is opened.
  const [rulesTarget, setRulesTarget] = useState<RulesTarget | null>(null)
  // What Presets selects when another view opens it, until another view is opened.
  const [presetsTarget, setPresetsTarget] = useState<PresetsTarget | null>(null)
  // The open view's chapters, which the sidebar lists under it (`useChapters`), and the one asked for last there.
  const [chapters, setChapters] = useState<ShownChapters | null>(null)
  const [chapterTarget, setChapterTarget] = useState<ChapterTarget | null>(null)
  const withdrawChapters = useCallback(
    (closed: ViewId) => setChapters((shown) => (shown?.view === closed ? null : shown)),
    [],
  )
  const chaptersLink = useMemo(
    () => ({ publish: setChapters, withdraw: withdrawChapters, target: chapterTarget }),
    [withdrawChapters, chapterTarget],
  )
  // Last Visited reopens the working view seen last; the core leaves out Presets, Rules and Settings.
  useEffect(() => {
    const visited = asStartView(view)
    if (visited) saveVisitedView(visited).catch(() => {})
  }, [view])
  // In-session visit history, most-recent-first, so draining Feeds → All New Items returns to the most recent
  // actionable tab.
  const recentViewsRef = useRef<ViewId[]>([initialView])
  useLayoutEffect(() => {
    recentViewsRef.current = recordVisitedView(recentViewsRef.current, view)
  }, [view])
  const queryClient = useQueryClient()
  const setView = useCallback((to: ViewId) => {
    setHistoryTarget(null)
    setRulesTarget(null)
    setPresetsTarget(null)
    setChapterTarget(null)
    setShownView(to)
  }, [])
  useArrivalSwitch(setView)
  // The text of the add bar's field, shown once Type a Link opens it: the link shown last, or what was typed.
  const [link, setLink] = useState("")
  const [batchPatternOpen, setBatchPatternOpen] = useState(false)
  const [explainTarget, setExplainTarget] = useState<ExplainTarget | null>(null)
  const [addError, setAddError] = useState<ErrorDescription | null>(null)
  // Why Paste Link added nothing, beside it for a few seconds: a new object each time, so saying it again starts the
  // wait again.
  const [pasteNote, setPasteNote] = useState<{ text: string } | null>(null)
  useEffect(() => {
    if (!pasteNote) return
    const timer = setTimeout(() => setPasteNote(null), PASTE_NOTE_MS)
    return () => clearTimeout(timer)
  }, [pasteNote])
  /** Why dropped files gave no links: a type Tsundoku doesn't read, or none in it. */
  const [fileProblems, setFileProblems] = useState<ErrorDescription[]>([])
  const { data: needsSetup } = useToolsNeedSetup()
  // The toast at the bottom of the view (Undo, Open in Pending), kept in `@fuzen/ui`'s single stack.
  const toast = useToast()
  const offerToast = useOfferToast()
  const [notifDrawerOpen, setNotifDrawerOpen] = useState(false)
  useLibtorrentAnnouncement(offerToast)
  // The pending link whose items the preview card shows, opened from its row in Pending's Needs Attention: it leaves
  // Pending once items picked from it join the queue or it's watched. Any other link shown forgets it.
  const pickingFor = useRef<number | null>(null)
  // The same, for the picker, which keeps its ticks for the link while it waits in Pending.
  const [pickingId, setPickingId] = useState<number | null>(null)
  const onFoldedMirror = useCallback(
    (folded: FoldedMirror) => {
      pickingFor.current = null
      setPickingId(null)
      setLink("")
      offerToast({ message: strings.mirrors.addedAsMirror(folded.title) })
    },
    [offerToast],
  )
  const preview = usePreview(onFoldedMirror)
  const { show: showPreview, openPending, showListing, close: closePreview } = preview
  const { data: queue = [] } = useQueue()
  const { data: pending = [] } = usePendingLinks()
  const { data: torrents = [] } = useTorrents()
  const leaveAllNew = useCallback(() => {
    void changeListArrangements(queryClient, (current) => ({
      ...current,
      watched: { ...current.watched, show: "sources" },
    })).catch(() => {})
    const latestPending = queryClient.getQueryData<PendingLink[]>(queryKeys.pending) ?? pending
    const latestQueue = queryClient.getQueryData<QueueItem[]>(queryKeys.queue) ?? queue
    const latestTorrents = queryClient.getQueryData<Torrent[]>(queryKeys.torrents) ?? torrents
    setView(
      allNewClearedTarget(recentViewsRef.current, {
        pending: latestPending,
        queue: latestQueue,
        torrents: latestTorrents,
      }),
    )
  }, [queryClient, pending, queue, torrents, setView])
  const { data: watched = [] } = useWatchedSources()
  const { data: watchedOptions } = useWatchedOptions()
  const newlyWatched = newCount(watched, watchedOptions?.disabledSites ?? [])
  const feedsCheckWave = useWatchedCheckWave(watched)
  const feedsCheckFinished =
    useCheckFinished(feedsCheckWave !== null, view === "watched") && (watchedOptions?.showNewOnceChecked ?? true)
  const { arrangement: watchedArrangement } = useWatchedArrangement()
  // Right-clicking the Feeds tab: Check All, as the Feeds view's button does, without leaving the view open.
  const checkAllFeeds = () => {
    const toCheck = checkAllSources(watched, watchedArrangement, watchedOptions?.disabledSites ?? [])
    if (checkAllIdle(toCheck)) return
    setAddError(null)
    checkWatchedSources(toCheck.map((source) => source.id)).catch((caught: unknown) =>
      setAddError(describeWatchedError(caught)),
    )
  }
  const unfinished = queue.filter((item) => item.state !== "done").length

  const { data: appInfo } = useAppInfo()
  const { data: browserStatus } = useBrowserStatus()
  const startedInTray = appInfo?.startedInTray ?? false
  // Folded to a narrow strip, the sidebar keeps the add bar's buttons as icons and hides the chapters. Kept in
  // settings.json, which main.tsx reads before the first render, so it never shows open first; folded at once, and
  // still folded if saving fails (it's then only forgotten at the next start). Its width eases from one to the other.
  const { data: appearance } = useAppearanceOptions()
  useWindowBackdrop(appearance?.backdrops)
  const { save: saveAppearance } = useSaveAppearanceOptions()
  const sidebar = useSidebarFold(appearance?.sidebarCollapsed ?? false)
  const toggleSidebar = () => {
    sidebar.toggle()
    void saveAppearance({ sidebarCollapsed: !sidebar.collapsed })
  }
  const folded = sidebar.stripLayout
  // Where a picture's row shows in the Downloads, Pending and History views: under the view, across the content layer.
  const [detailsDock, setDetailsDock] = useState<HTMLDivElement | null>(null)

  useEffect(() => {
    // Started by Windows with the tray on, the window waits there until it's opened.
    if (startedInTray) return
    // After the first frame is painted, so the hidden window never shows blank.
    const frame = requestAnimationFrame(() => void showMainWindow())
    return () => cancelAnimationFrame(frame)
  }, [startedInTray])

  const { data: addingOptions } = useAddingOptions()
  // The open view, for what a link turns out to be once the core answers, after the view may have changed.
  const viewNow = useRef(view)
  useEffect(() => {
    viewNow.current = view
  }, [view])

  // Counts the links shown, so one found to be a channel after a newer link was shown doesn't replace that one.
  const shownCount = useRef(0)
  // One picker shows at a time: opening another sends this one back to Needs Attention, its listing kept as loaded,
  // with its ticks (`keptPickers` in memory and `pending_listings` in SQLite), so opening it again shows it at once,
  // without reading it again.
  const pickFromPending = useCallback(
    (id: number, shown: string, cookieSource: CookieSource | null = null) => {
      shownCount.current += 1
      pickingFor.current = id
      setPickingId(id)
      setLink(shown)
      void openPending(id, cookieSource).then((opened) => {
        if (opened || pickingFor.current !== id) return
        const kept = keptPicker(id)
        if (kept?.listing) showListing(kept.listing, [...kept.skipped], cookieSource)
        else void showPreview(shown, null, id, cookieSource)
      })
    },
    [openPending, showPreview, showListing],
  )
  // Closing the card leaves its link waiting in Needs Attention, with what was kept for it.
  const closeCard = useCallback(() => {
    pickingFor.current = null
    setPickingId(null)
    closePreview()
  }, [closePreview])
  /**
   * A channel, playlist or account added (its address says so, or the preview card read it as one): its picker lives
   * in Pending only, so it waits in Needs Attention. With Pending open, its picker opens at once, or, when the card
   * shows it already (`shown`), the card picks for it; on another view, a toast offers to open it in Pending, and the
   * view stays as it was. So does a link shown before a newer one (`current` false).
   */
  const addToPick = useCallback(
    async (
      added: string,
      kind: ListingKind | null,
      shown: boolean,
      current = true,
      cookieSource: CookieSource | null = null,
    ) => {
      try {
        const id = await addLinkToPick(added, cookieSource)
        if (current && viewNow.current === "pending") {
          if (!shown) {
            pickFromPending(id, added, cookieSource)
            return
          }
          pickingFor.current = id
          await attachPendingListing(id)
          if (pickingFor.current === id) setPickingId(id)
          return
        }
        if (current) {
          setLink("")
          closePreview()
        }
        offerToast({
          message: strings.addBar.toPick[kind ?? "other"],
          action: {
            label: strings.addBar.openInPending,
            run: () => {
              setView("pending")
              pickFromPending(id, added, cookieSource)
            },
          },
        })
      } catch (error) {
        setAddError(describeDownloadError(error))
      }
    },
    [pickFromPending, closePreview, offerToast, setView],
  )
  // A copied or dropped link, or Download Again in the history, is fetched right away, and kept as the add bar's
  // field's text, to edit there; one whose address says it's a channel, playlist or account goes to Pending instead.
  const showLink = useCallback(
    (shown: string) => {
      shownCount.current += 1
      const request = shownCount.current
      pickingFor.current = null
      setPickingId(null)
      setLink(shown)
      void listingKind(shown)
        .catch(() => null)
        .then((kind) => {
          const current = request === shownCount.current
          if (kind) void addToPick(shown, kind, false, current)
          else if (current) void showPreview(shown)
        })
    },
    [showPreview, addToPick],
  )
  // A link shown that reading found to list several items (another site's playlist) goes to Pending as well.
  const shownState = preview.state
  useEffect(() => {
    if (shownState.stage !== "ready" || shownState.preview.kind !== "listing" || pickingFor.current !== null) return
    const { listing } = shownState.preview
    void addToPick(listing.url, listing.kind, true, true, shownState.cookieSource)
  }, [shownState, addToPick])
  // A picker shows above Pending only; elsewhere it stays as it is, out of sight.
  const picking = pickingId !== null || (shownState.stage === "ready" && shownState.preview.kind === "listing")
  const previewHidden = picking && view !== "pending"
  const donePicking = useCallback(() => {
    const id = pickingFor.current
    pickingFor.current = null
    setPickingId(null)
    if (id !== null) pendingLinkPicked(id).catch((error: unknown) => setAddError(describeDownloadError(error)))
  }, [])
  // Several links wait in Pending, where they're read one at a time.
  const addToPending = useCallback(
    async (links: string[]) => {
      try {
        await addPendingLinks(links)
        setLink("")
        closePreview()
        setShownView("pending")
      } catch (error) {
        setAddError(describeDownloadError(error))
      }
    },
    [closePreview],
  )
  // Torrents added (magnet links, .torrent files) show in Torrents: from another view, a toast says so and opens it.
  const announceTorrents = useCallback(
    (added: AddedTorrents) => {
      const message = addedMessage(added)
      if (!message || viewNow.current === "torrents") return
      offerToast({ message, action: { label: strings.addBar.openTorrents, run: () => setView("torrents") } })
    },
    [offerToast, setView],
  )
  // A magnet link clicked or a .torrent file opened, which Windows opened with Tsundoku as it started or while it runs:
  // Torrents shows, and a toast says what came of it.
  const showOpened = useCallback(
    (added: AddedTorrents) => {
      setView("torrents")
      const message = addedMessage(added)
      if (message) offerToast({ message })
    },
    [offerToast, setView],
  )
  useEffect(() => {
    void takeOpenedTorrents().then((added) => added && showOpened(added))
    const listening = onTorrentsOpened(showOpened)
    const navigating = onNavigateView((target) => setView(target))
    const foldedListening = onMirrorFolded((folded) => {
      offerToast({ message: strings.mirrors.addedAsMirror(folded.title) })
    })
    return () => {
      void listening.then((unlisten) => unlisten())
      void navigating.then((unlisten) => unlisten())
      void foldedListening.then((unlisten) => unlisten())
    }
  }, [showOpened, setView, offerToast])
  // The menu of a badge on a web page: its link again, as Download Again in the history does, or where it is.
  useEffect(() => {
    const listening = onShowLinkFromBrowser(({ link, view: where, search }) => {
      if (link) return showLink(link)
      setView(where)
      if (where === "history" && search) setHistoryTarget({ search: { text: search, askedAt: Date.now() } })
    })
    return () => void listening.then((unlisten) => unlisten())
  }, [showLink, setView])
  // Magnet links go to the torrents, which read their file lists at once, and web links to .torrent files are fetched
  // first: those that are torrents join them, and the others go on as the web links they are. One toast says what
  // was added, with what `before` added (a drop's .torrent files). Answers the web links left, in order.
  const takeTorrents = useCallback(
    async ({ links, magnets, torrentFiles }: FoundLinks, before: AddedTorrents = NOTHING_ADDED) => {
      let added = before
      let left = links
      if (magnets.length > 0) {
        try {
          added = addedTogether(added, await addTorrentLinks(magnets))
        } catch (error) {
          setAddError(describeDownloadError(error))
        }
      }
      if (torrentFiles.length > 0) {
        setPasteNote({ text: strings.addBar.fetchingTorrentFiles(torrentFiles.length) })
        try {
          const fetched = await addTorrentWebLinks(torrentFiles)
          added = addedTogether(added, fetched.torrents)
          left = [...links, ...fetched.links]
        } catch (error) {
          setAddError(describeDownloadError(error))
        } finally {
          setPasteNote(null)
        }
      }
      announceTorrents(added)
      return left
    },
    [announceTorrents],
  )
  // Text typed in the add bar's field, or dropped, with one link in it is previewed, and so is text with none, for
  // the card to say why. Several links go to Pending, and torrents to the torrents.
  const addText = useCallback(
    async (text: string) => {
      setAddError(null)
      setPasteNote(null)
      const found = await linksInText(text)
      const links = await takeTorrents(found)
      if (links.length === 0 && (found.magnets.length > 0 || found.torrentFiles.length > 0)) setLink("")
      else if (links.length < 2) showLink(links[0] ?? text.trim())
      else await addToPending(links)
    },
    [showLink, addToPending, takeTorrents],
  )
  // What was copied, added without being seen first (Paste Link, Ctrl+V outside a text field): one link is
  // previewed and several go to Pending, as above, but only links written out count among several words, and a copy
  // without any is said beside Paste Link rather than previewed.
  const addCopied = useCallback(
    async (text: string | null) => {
      setAddError(null)
      const found = text ? await linksInCopy(text) : null
      if (!found || (found.links.length === 0 && found.magnets.length === 0 && found.torrentFiles.length === 0)) {
        setPasteNote({ text: strings.addBar.noLinkCopied })
        return
      }
      setPasteNote(null)
      const links = await takeTorrents(found)
      if (links.length === 1) showLink(links[0])
      else if (links.length > 1) await addToPending(links)
    },
    [showLink, addToPending, takeTorrents],
  )
  const takeCopied = useCallback((text: string) => void addCopied(text), [addCopied])
  const pasteFromClipboard = useCallback(async () => addCopied(await clipboardText()), [addCopied])

  // A dropped file of links (a text file, a bookmarks export, an Internet shortcut) sends its links to Pending, where
  // they're checked as copied links are: those with nothing to download leave once read. Over 300 links, it asks
  // first. When a drop holds text too and none of its files is one Tsundoku reads, such as a linked image dragged
  // from a browser, the text goes in instead.
  const addFileLinks = useCallback(
    async (read: LinkFilesRead) => {
      setAddError(null)
      setFileProblems(read.problems)
      // .torrent files were added as they were read; magnet links and links to .torrent files in files of links join
      // them.
      const links = await takeTorrents(read, read.torrents)
      if (links.length === 0) return
      if (
        links.length > ASK_BEFORE_ADDING_OVER &&
        !(await confirmWithUser({
          title: strings.addBar.files.manyTitle(links.length),
          message: strings.addBar.files.manyMessage(read.sources, links.length, checkingTime(links.length)),
          confirmLabel: strings.addBar.files.addThem,
          cancelLabel: strings.dialogs.cancel,
        }))
      ) {
        return
      }
      try {
        await addPendingLinksFromFiles(links)
        setLink("")
        closePreview()
        setShownView("pending")
      } catch (error) {
        setAddError(describeDownloadError(error))
      }
    },
    [closePreview, takeTorrents],
  )
  const addDrop = useCallback(
    async ({ text, files }: Drop) => {
      if (files.length > 0) {
        const read = await readLinkFiles(files)
        if (read.readable > 0 || !text) {
          await addFileLinks(read)
          return
        }
      }
      if (text) await addText(text)
    },
    [addText, addFileLinks],
  )
  const takeDrop = useCallback((drop: Drop) => void addDrop(drop), [addDrop])
  useLinkDrop(takeDrop)

  // Ctrl+V outside a text field adds what was copied, as Paste Link does; Ctrl+L opens the add bar's field to type a
  // link, and Ctrl+1 to Ctrl+8 the views in the tabs' order. Not during the first-run setup.
  const addBar = useRef<AddBarHandle>(null)
  const shortcutsOn = needsSetup === false
  useWindowPaste(takeCopied, shortcutsOn)
  const typeLink = useCallback(() => addBar.current?.typeLink(), [])
  useAppShortcuts({ typeLink, navigate: setView }, shortcutsOn)

  // Where Settings opens, when another view sends the user to a place in it. A new object each time, so going to the
  // same place again scrolls there again.
  const [settingsPlace, setSettingsPlace] = useState<SettingsTarget | null>(null)
  const navigate = useCallback(
    (to: ViewId, place?: SettingsPlace) => {
      setView(to)
      setSettingsPlace(place ? { place } : null)
    },
    [setView],
  )
  const showWatchedDownloads = useCallback((sourceId: number) => {
    setRulesTarget(null)
    setChapterTarget(null)
    setShownView("history")
    setHistoryTarget({ watchedSource: sourceId })
  }, [])
  const showRules = useCallback((filter: RuleFilter) => {
    setHistoryTarget(null)
    setPresetsTarget(null)
    setChapterTarget(null)
    setRulesTarget({ filter })
    setShownView("rules")
  }, [])
  const createRule = useCallback((draftRule: FolderRule) => {
    setHistoryTarget(null)
    setPresetsTarget(null)
    setChapterTarget(null)
    setRulesTarget({ filter: "all", draftRule })
    setShownView("rules")
  }, [])
  const explainRule = useCallback((target: ExplainTarget) => setExplainTarget(target), [])
  const editRuleNumber = useCallback((ruleNumber: number) => {
    setHistoryTarget(null)
    setPresetsTarget(null)
    setChapterTarget(null)
    setRulesTarget({ filter: "all", editRuleNumber: ruleNumber })
    setShownView("rules")
  }, [])
  const editSkipRule = useCallback((which: "skipClipboard" | "leaveBrowser") => {
    setHistoryTarget(null)
    setPresetsTarget(null)
    setChapterTarget(null)
    setRulesTarget({ filter: "all", editSkipRule: which })
    setShownView("rules")
  }, [])
  const testLinkInRules = useCallback((testLink: string) => {
    setHistoryTarget(null)
    setPresetsTarget(null)
    setChapterTarget(null)
    setRulesTarget({ filter: "all", testLink })
    setShownView("rules")
  }, [])
  const showPreset = useCallback((presetId: string) => {
    setHistoryTarget(null)
    setRulesTarget(null)
    setChapterTarget(null)
    setPresetsTarget({ presetId })
    setShownView("presets")
  }, [])
  // The What's New dialog opened by hand (Settings → Info → About), to browse every version's changes.
  const [browsingWhatsNew, setBrowsingWhatsNew] = useState(false)
  const [, setFullPagePicker] = useState(false)
  const showWhatsNew = useCallback(() => setBrowsingWhatsNew(true), [])

  const confirmRunningBeforeRestart = useCallback(async () => {
    const items = queryClient.getQueryData<QueueItem[]>(queryKeys.queue) ?? []
    const activeTorrents = queryClient.getQueryData<Torrent[]>(queryKeys.torrents) ?? []
    const running =
      items.filter((item) => item.state === "running").length +
      activeTorrents.filter((torrent) => torrentRuns(torrent)).length
    if (running === 0) return true
    return confirmWithUser({
      title: strings.appUpdate.restartWhileRunningTitle,
      message: strings.appUpdate.restartWhileRunningMessage(running),
      confirmLabel: strings.appUpdate.install,
      cancelLabel: strings.dialogs.cancel,
    })
  }, [queryClient])

  const updaterRef = useRef<ReturnType<typeof useFuzenUpdater> | null>(null)
  const safeApplyUpdateRef = useRef<() => Promise<void>>(async () => {})

  const updater = useFuzenUpdater({
    onPersistMode: (mode) => saveUpdateMode(mode),
    onReadyToast: (readyToast) => {
      const patched = readyToast.action
        ? {
            ...readyToast,
            action: {
              ...readyToast.action,
              onClick: () => void safeApplyUpdateRef.current(),
            },
          }
        : readyToast
      toast.show(patched)
    },
    onResultToast: (resultToast, result) => {
      const whatsNewData = queryClient.getQueryData<{ autoOpen?: boolean }>(queryKeys.whatsNew)
      if (result.outcome === "updated" && (whatsNewData?.autoOpen ?? true)) {
        return
      }
      toast.show(resultToast)
    },
    onOpenWhatsNew: showWhatsNew,
  })
  useLayoutEffect(() => {
    updaterRef.current = updater
  }, [updater])

  const safeApplyUpdate = useCallback(async () => {
    const current = updaterRef.current
    if (!current) return
    if (current.snapshot?.phase === "available") {
      await current.download()
    }
    const confirmed = await confirmRunningBeforeRestart()
    if (!confirmed) return
    await current.apply()
  }, [confirmRunningBeforeRestart])
  useLayoutEffect(() => {
    safeApplyUpdateRef.current = safeApplyUpdate
  }, [safeApplyUpdate])

  const safeRepairInstall = useCallback(async () => {
    const current = updaterRef.current
    if (!current) return
    const confirmed = await confirmRunningBeforeRestart()
    if (!confirmed) return
    await current.repairInstallation()
  }, [confirmRunningBeforeRestart])

  const safeSwitchToPortable = useCallback(async () => {
    const current = updaterRef.current
    if (!current) return
    await current.switchToPortable()
    await queryClient.invalidateQueries({ queryKey: queryKeys.appInfo })
  }, [queryClient])

  const showUpdateOffer = updater.openOffer
  const updaterContextValue = useMemo(
    () => ({
      controller: updater,
      openOffer: updater.openOffer,
      safeApplyUpdate,
      safeRepairInstall,
      safeSwitchToPortable,
      confirmRunningBeforeRestart,
    }),
    [updater, safeApplyUpdate, safeRepairInstall, safeSwitchToPortable, confirmRunningBeforeRestart],
  )

  const handleTitleBarUpdateClick = useCallback(() => {
    if (updater.snapshot?.phase === "ready") {
      void safeApplyUpdate()
      return
    }
    updater.openOffer()
  }, [updater, safeApplyUpdate])
  const [previewSource, setPreviewSource] = useState<PreviewSource | null>(null)
  const [galleryRequest, setGalleryRequest] = useState<MultiImageRequest | null>(null)
  const previewFile = useCallback((source: PreviewSource) => {
    setGalleryRequest(null)
    setPreviewSource(source)
  }, [])
  const previewImages = useCallback((request: MultiImageRequest) => {
    setPreviewSource(null)
    setGalleryRequest(request)
  }, [])
  // The pending link whose picker shows above Pending, which Needs Attention leaves out meanwhile.
  const openPickerId = preview.state.stage === "idle" ? null : pickingId
  const actions = useMemo(
    () => ({
      navigate,
      showLink,
      pickFromPending,
      openPickerId,
      pasteFromClipboard,
      addFileLinks: (read: LinkFilesRead) => void addFileLinks(read),
      showWatchedDownloads,
      showRules,
      createRule,
      showPreset,
      showWhatsNew,
      showUpdateOffer,
      previewFile,
      previewImages,
      explainRule,
      editRuleNumber,
      editSkipRule,
      testLinkInRules,
    }),
    [
      navigate,
      showLink,
      pickFromPending,
      openPickerId,
      pasteFromClipboard,
      addFileLinks,
      showWatchedDownloads,
      showRules,
      createRule,
      showPreset,
      showWhatsNew,
      showUpdateOffer,
      previewFile,
      previewImages,
      explainRule,
      editRuleNumber,
      editSkipRule,
      testLinkInRules,
    ],
  )

  useEffect(() => {
    const recordMissed = toast.recordMissed
    const routeTarget = (targetId: string | undefined) => {
      if (targetId === "pending" || targetId === "queue" || targetId === "torrents" || targetId === "watched") {
        setView(targetId)
      }
    }
    const stopOpened = watchOpenedNotifications((target) => routeTarget(target?.id))
    const stopMissed = watchMissedNotifications((notification) => {
      recordMissed({
        tone: notification.tone ?? "info",
        title: notification.title,
        message: notification.message,
        detail: notification.detail,
        app: notification.app,
        target: notification.target,
      })
    })
    return () => {
      stopOpened()
      stopMissed()
    }
  }, [setView, toast.recordMissed])

  if (needsSetup) return <SetupView />

  const keepHistory = addingOptions?.notificationKeepHistory ?? true

  return (
    <UpdaterContext value={updaterContextValue}>
    <AppActionsContext value={actions}>
        <div className="grid h-full grid-cols-[auto_minmax(0,1fr)]">
          {/* The app's name with Collapse Sidebar, Paste Link and Type a Link, then the open view's chapters; collapsed,
              Expand Sidebar and the two buttons as icons. The view's column takes the whole height. Its width eases
              over 200 ms (sidebarFold.ts), the content inside keeping the width of the layout drawn. The top row is
              the title bar's left end: its empty space moves the window, as the tabs' row does. */}
          <div
            className={classes(
              "min-h-0 transition-[width] duration-200 ease-decelerate motion-reduce:transition-none",
              sidebar.collapsed ? "w-14" : "w-56",
              sidebar.moving && "overflow-x-clip",
            )}
            onTransitionEnd={sidebar.onTransitionEnd}
          >
            <div className={classes("flex h-full min-h-0 flex-col", folded ? "w-14" : "w-56")}>
              <TitleBar
                windowControls={false}
                left={
                  <div className={classes("flex min-w-0 flex-1 items-center", folded ? "justify-center" : "pr-2")}>
                    {!folded && (
                      <div className="min-w-0 flex-1">
                        <AppTitle />
                      </div>
                    )}
                    <IconButton
                      label={sidebar.collapsed ? strings.nav.expandSidebar : strings.nav.collapseSidebar}
                      icon={sidebar.collapsed ? PanelLeftOpen : PanelLeftClose}
                      aria-expanded={!sidebar.collapsed}
                      onClick={toggleSidebar}
                    />
                  </div>
                }
              />
              <div className="relative z-10 px-2 pb-3">
                <AddBar
                  ref={addBar}
                  collapsed={folded}
                  onPaste={() => void pasteFromClipboard()}
                  note={pasteNote?.text ?? null}
                  onTypeLink={() => setPasteNote(null)}
                  link={link}
                  onLinkChange={setLink}
                  onBatchPattern={() => {
                    setPasteNote(null)
                    setBatchPatternOpen(true)
                  }}
                  onSubmit={() => void addText(link)}
                />
              </div>
              {!folded && (
                <Sidebar
                  className="flex-1"
                  chapters={chapters?.view === view ? chapters : null}
                  viewLabel={[...mainNavItems, settingsNavItem].find((item) => item.id === view)?.label ?? ""}
                  onSelectChapter={(id) => setChapterTarget({ view, id })}
                />
              )}
            </div>
          </div>
          <div className="flex min-h-0 flex-col">
            {/* The rest of the title bar: the window has no frame of its own, so its empty space moves the
                window and a double-click on it maximizes, while the tabs and buttons stay buttons. */}
            <TitleBar
              className="gap-2"
              left={
                <ViewTabs
                  current={view}
                  counts={{
                    queue: unfinished,
                    pending: pendingBadgeCount(pending),
                    torrents: unfinishedTorrentCount(torrents),
                    watched: newlyWatched,
                  }}
                  attention={
                    outdatedBrowser(browserStatus) ? { settings: strings.extensionUpdate.tabTooltip } : undefined
                  }
                  busy={feedsCheckWave ? { watched: true } : undefined}
                  finished={feedsCheckFinished ? { watched: true } : undefined}
                  tooltips={{
                    watched:
                      feedsCheckWave?.tabTooltip ??
                      (feedsCheckFinished
                        ? strings.watched.checkFinishedTooltip(strings.nav.watched)
                        : strings.nav.watchedTooltip),
                  }}
                  contextActions={{ watched: checkAllFeeds }}
                  // The open view clicked again goes back to its top.
                  onSelect={(to) => (to === view ? setChapterTarget({ view, id: null }) : setView(to))}
                  beforeSettings={
                    <>
                      <BandwidthMeter />
                      <PauseButton onError={setAddError} />
                    </>
                  }
                />
              }
              right={
                <>
                  {folded && appInfo?.isDev && <span className="fui-dev-pill mr-1">Dev</span>}
                  <TitleBarUpdateButton snapshot={updater.snapshot} onClick={handleTitleBarUpdateClick} />
                  {keepHistory && (
                    <NotificationBell
                      unreadCount={toast.unreadCount}
                      open={notifDrawerOpen}
                      onClick={() => setNotifDrawerOpen((open) => !open)}
                      label={strings.notifications.region}
                    />
                  )}
                  <ThemeButton theme={appearance?.theme ?? "auto"} onChange={(theme) => void saveAppearance({ theme })} />
                </>
              }
            />
            {/* Hidden while it has nothing to show, so it takes no room. */}
            <div className="flex flex-col gap-3 pr-4 pb-3 empty:hidden">
              <PixivWarningNotice />
              <ExtensionUpdateBanner />
              <LongPathsBanner />
              <ExactBandwidthBanner />
              {addError && (
                <Card className="flex items-start gap-3 p-4">
                  <div className="min-w-0 flex-1">
                    <StatusMessage tone="danger" {...addError} />
                  </div>
                  <Button size="sm" variant="ghost" onClick={() => setAddError(null)}>
                    {strings.addBar.errors.dismiss}
                  </Button>
                </Card>
              )}
              {fileProblems.length > 0 && (
                <Card className="flex items-start gap-3 p-4">
                  <div className="flex min-w-0 flex-1 flex-col gap-2">
                    {fileProblems.map((problem) => (
                      <StatusMessage key={problem.message} tone="warning" {...problem} />
                    ))}
                  </div>
                  <Button size="sm" variant="ghost" onClick={() => setFileProblems([])}>
                    {strings.addBar.errors.dismiss}
                  </Button>
                </Card>
              )}
            </div>
            {/* A picker stays as it is while out of sight, so going back to Pending finds it as it was. It gives up
                room before the view does, when notices above it take some. */}
            {preview.state.stage !== "idle" && (
              <div hidden={previewHidden} className="flex min-h-0 flex-col pr-4 pb-3">
                <PreviewCard
                  state={preview.state}
                  pendingId={pickingId}
                  pendingLink={link}
                  startFullPage={addingOptions?.pickInFullPage ?? true}
                  hidden={previewHidden}
                  onClose={closeCard}
                  onRetry={(retryLink, password, cookieSource) =>
                    void preview.show(retryLink, password, pickingFor.current, cookieSource)
                  }
                  onUnlock={(password) => void preview.unlock(password)}
                  onUpdateVideo={preview.updateVideo}
                  onAdded={() => {
                    donePicking()
                    preview.close()
                    setLink("")
                  }}
                  onSkipped={() => {
                    donePicking()
                    preview.close()
                    setLink("")
                  }}
                  onWatched={() => {
                    const followedId = pickingFor.current
                    donePicking()
                    preview.close()
                    setLink("")
                    const latestPending = queryClient.getQueryData<PendingLink[]>(queryKeys.pending) ?? pending
                    const latestQueue = queryClient.getQueryData<QueueItem[]>(queryKeys.queue) ?? queue
                    const latestTorrents = queryClient.getQueryData<Torrent[]>(queryKeys.torrents) ?? torrents
                    const latestWatched = queryClient.getQueryData<WatchedSource[]>(queryKeys.watched) ?? watched
                    const target = followSmartTarget(
                      {
                        pending: latestPending,
                        queue: latestQueue,
                        torrents: latestTorrents,
                        watched: latestWatched,
                        disabledSites: watchedOptions?.disabledSites ?? [],
                      },
                      followedId,
                    )
                    if (target !== viewNow.current) {
                      setView(target)
                    }
                    if (target !== "watched") {
                      offerToast({
                        message: strings.watched.added,
                        action: { label: strings.watched.open, run: () => setView("watched") },
                      })
                    }
                  }}
                  onFullPageChange={setFullPagePicker}
                />
              </div>
            )}
            <main
              className={classes(
                "flex flex-1 flex-col rounded-tl-lg border-t border-l border-line bg-surface",
                // Under a picker, the view keeps room of its own; otherwise notices may take it all.
                picking && !previewHidden ? "min-h-40" : "min-h-0",
              )}
            >
              <div className="relative min-h-0 flex-1">
                <ChaptersContext value={chaptersLink}>
                  <DetailsDockContext value={detailsDock}>
                    {/* Fading in as it opens, a new element for each view. */}
                    <div key={view} className="h-full motion-safe:animate-view-in">
                      <CurrentView
                        view={view}
                        settingsPlace={settingsPlace}
                        historyTarget={historyTarget}
                        presetsTarget={presetsTarget}
                        rulesTarget={rulesTarget}
                        onLeaveAllNew={leaveAllNew}
                      />
                    </div>
                  </DetailsDockContext>
                </ChaptersContext>
              </div>
              <div ref={setDetailsDock} className="shrink-0" />
            </main>
          </div>
        </div>
        {keepHistory && (
          <NotificationHistoryDrawer
            open={notifDrawerOpen}
            entries={toast.history}
            titleBarHeight="56px"
            reducedMotion={prefersReducedMotion()}
            title={strings.notifications.region}
            onClose={() => setNotifDrawerOpen(false)}
            onSelect={(entry) => {
              toast.markRead(entry.id)
              const id = entry.target?.id
              if (id === "pending" || id === "queue" || id === "torrents" || id === "watched") {
                setView(id)
              }
              setNotifDrawerOpen(false)
            }}
            onRemove={toast.removeHistory}
            onMarkAllRead={toast.markAllRead}
            onClearAll={toast.clearHistory}
          />
        )}
        <WhatsNewDialog
          browsingHistory={browsingWhatsNew}
          onCloseHistory={() => setBrowsingWhatsNew(false)}
          onOpenHistory={showWhatsNew}
        />
      {previewSource && (
        <FilePreviewLightbox
          source={previewSource}
          onChangeSource={setPreviewSource}
          onClose={() => setPreviewSource(null)}
        />
      )}
      {galleryRequest && <MultiImageGallery request={galleryRequest} onClose={() => setGalleryRequest(null)} />}
      {batchPatternOpen && (
        <BatchPatternDialog
          onClose={() => setBatchPatternOpen(false)}
          onAdded={() => {
            setBatchPatternOpen(false)
            closePreview()
            setShownView("pending")
          }}
        />
      )}
      {explainTarget && (
        <ExplainRuleModal
          target={explainTarget}
          onClose={() => setExplainTarget(null)}
          onEditRule={editRuleNumber}
          onEditSkipRule={editSkipRule}
          onOpenInTester={testLinkInRules}
        />
      )}
    </AppActionsContext>
    </UpdaterContext>
  )
}

interface CurrentViewProps {
  view: ViewId
  settingsPlace: SettingsTarget | null
  historyTarget: HistoryTarget | null
  presetsTarget: PresetsTarget | null
  rulesTarget: RulesTarget | null
  onLeaveAllNew: () => void
}

function CurrentView({ view, settingsPlace, historyTarget, presetsTarget, rulesTarget, onLeaveAllNew }: CurrentViewProps) {
  switch (view) {
    case "queue":
      return <QueueView />
    case "pending":
      return <PendingView />
    case "torrents":
      return <TorrentsView />
    case "watched":
      return <WatchedView onLeaveAllNew={onLeaveAllNew} />
    case "history":
      return <HistoryView key={historyTarget?.search?.askedAt} target={historyTarget} />
    case "presets":
      return <PresetsView target={presetsTarget} />
    case "rules":
      return <RulesView target={rulesTarget} />
    case "settings":
      return <SettingsView place={settingsPlace} />
  }
}
