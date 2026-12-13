import { useEffect, useRef, useState, type MouseEvent } from "react"
import {
  CircleStop,
  ClipboardCopy,
  Download,
  Files,
  FolderSearch,
  FolderTree,
  ListChecks,
  Loader2,
  Magnet,
  PanelBottomClose,
  PanelBottomOpen,
  Pause,
  Play,
  RefreshCw,
  RotateCcw,
  Trash2,
  type LucideIcon,
} from "lucide-react"
import {
  confirmWithUser,
  locateTorrentFiles,
  pickFolder,
  removeTorrents,
  restoreRemovedTorrents,
  resumeSeeding,
  resumeTorrent,
  restartTorrent,
  setTorrentFolder,
  setTorrentRule,
  startTorrent,
  stopSeeding,
  stopTorrent,
  tryTorrentAgain,
} from "../api"
import type { Torrent } from "../bindings/Torrent"
import type { TorrentLayout } from "../bindings/TorrentLayout"
import type { ButtonVariant } from "../components/Button"
import { Card } from "../components/Card"
import { ContextMenu } from "../components/ContextMenu"
import { Button } from "../components/Button"
import { chaptersOf, groupSortedNested, sortedBy } from "../arrange"
import { useFilterChapters } from "../chapters"
import { ArrangeControls, GroupedList } from "../components/ArrangedList"
import { DetailsDock } from "../components/DetailsDock"
import { DestinationLine, PickedRuleWarning } from "../components/DestinationLine"
import { EmptyState } from "../components/EmptyState"
import { IconButton } from "../components/IconButton"
import { Menu, type MenuItem } from "../components/Menu"
import { MenuButton } from "../components/MenuButton"
import { Page } from "../components/Page"
import { StatusMessage } from "../components/StatusMessage"
import { TorrentDetailsPanel } from "../components/TorrentDetailsPanel"
import { TorrentFilesPicker } from "../components/TorrentFilesPicker"
import {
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
import { formatDay, joinDetails } from "../format"
import { useNowEverySecond } from "../holds"
import { useAppActions } from "../navigation"
import { useAddingOptions, useRuleGroupOf, useTorrentArrangement, useTorrents } from "../queries"
import { useTorrentProgress, useTorrentsComputed } from "../queueEvents"
import { onAControl } from "../queueItems"
import { strings } from "../strings"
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
  isTorrentFilter,
  picksFiles,
  readingStatus,
  showsFiles,
  torrentContents,
  torrentFolder,
  torrentHold,
  torrentTitle,
  type TorrentFilter,
} from "../torrents"
import { useTorrentCopies } from "../torrentCopies"
import { useTorrentMoves } from "../torrentMoves"
import { TORRENT_GROUPS, TORRENT_SORTS, torrentGroup, torrentSortKey, torrentStatusGroup } from "../torrentList"
import { useOfferUndo } from "../undo"
import { useContextMenu } from "../useContextMenu"

/** The ways to add a torrent the empty view offers: a magnet link pasted, or copied while the watcher is on. */
const TORRENT_WAYS: readonly WayToAdd[] = ["paste", "watch"]

/** The switch at the view's top right, in its order. */
const LAYOUTS: readonly { value: TorrentLayout; label: string; hint: string }[] = [
  { value: "slots", label: strings.torrents.layouts.slots, hint: strings.torrents.layouts.slotsHint },
  { value: "rings", label: strings.torrents.layouts.rings, hint: strings.torrents.layouts.ringsHint },
  { value: "compact", label: strings.torrents.layouts.compact, hint: strings.torrents.layouts.compactHint },
]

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
  const { showRules } = useAppActions()
  const { data: torrents = [] } = useTorrents()
  const [filter, setFilter] = useState<TorrentFilter>(keptFilter)
  useEffect(() => {
    keptFilter = filter
  }, [filter])
  const [detailsId, setDetailsId] = useState<number | null>(null)
  // The torrent whose files the picker shows.
  const [filesOf, setFilesOf] = useState<number | null>(null)
  const { data: addingOptions } = useAddingOptions()
  const { arrangement, ready, change: changeArrangement, error: arrangeError } = useTorrentArrangement()
  const { group, byStatus, sort, descending, layout } = arrangement
  const ruleGroupOf = useRuleGroupOf(group === "rule")
  const scrollRef = useRef<HTMLDivElement>(null)
  const counted = useTorrentsComputed((progressOf) => JSON.stringify(filterCounts(torrents, progressOf)))
  const counts = JSON.parse(counted) as Record<TorrentFilter, number>
  // The torrents the filter shows, in the sort's order, worked out again as their progress comes: the view draws again
  // only when that order changes.
  const ordered = useTorrentsComputed((progressOf) =>
    sortedBy(
      torrents.filter((torrent) => fitsFilter(torrent, progressOf(torrent), filter)),
      descending,
      (torrent) => torrentSortKey(torrent, progressOf(torrent), sort),
    )
      .map((torrent) => torrent.id)
      .join(","),
  )
  const byId = new Map(torrents.map((torrent) => [torrent.id, torrent]))
  const shown = ordered
    .split(",")
    .filter(Boolean)
    .flatMap((id) => byId.get(Number(id)) ?? [])
  const grouped = group !== "none" || byStatus
  const groups = groupSortedNested(
    shown,
    byStatus ? torrentStatusGroup : null,
    group === "none" ? null : (torrent) => torrentGroup(torrent, group, ruleGroupOf, byStatus),
  )
  const { markShown } = useFilterChapters({
    view: "torrents",
    filters: TORRENT_FILTERS.map((id) => ({ id, title: strings.torrents.filters[id], count: counts[id] })),
    picked: filter,
    onPick: (id) => {
      if (isTorrentFilter(id)) setFilter(id)
    },
    scrollRef,
    // The top-level groups: the sidebar holds two levels, the filters and these.
    groups: grouped ? chaptersOf(groups).map((chapter) => ({ ...chapter, subchapters: undefined })) : undefined,
  })
  // Gone from the list, its details close, and so does its files picker.
  const detailed = torrents.find((torrent) => torrent.id === detailsId) ?? null
  const filesShown = torrents.find((torrent) => torrent.id === filesOf) ?? null
  const toggleDetails = (id: number) => setDetailsId((current) => (current === id ? null : id))
  return (
    <Page
      title={strings.nav.torrents}
      scrollRef={scrollRef}
      onScroll={markShown}
      actions={
        <Button size="sm" variant="ghost" onClick={() => showRules("torrents")}>
          <FolderTree size={14} aria-hidden />
          {strings.torrents.torrentRules}
        </Button>
      }
      top={
        filesShown && (
          <TorrentFilesPicker
            // A picker of its own for each torrent, starting as Settings says.
            key={filesShown.id}
            torrent={filesShown}
            startFullPage={addingOptions?.pickInFullPage ?? true}
            onClose={() => setFilesOf(null)}
          />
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
    >
      {torrents.length === 0 ? (
        <EmptyState icon={Magnet} title={strings.torrents.emptyTitle} body={strings.torrents.emptyBody}>
          <WaysToAdd ways={TORRENT_WAYS} />
        </EmptyState>
      ) : (
        <div className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
            <p className="text-fg-secondary">{strings.torrents.count(shown.length)}</p>
            <ArrangeControls
              arrangement={arrangement}
              groups={TORRENT_GROUPS}
              sorts={TORRENT_SORTS}
              disabled={!ready}
              onChange={(changes) => void changeArrangement(changes)}
            />
          </div>
          {arrangeError && <StatusMessage tone="danger" {...arrangeError} />}
          {shown.length === 0 ? (
            <p className="text-sm text-fg-muted">{strings.torrents.noneInFilter}</p>
          ) : (
            // Padded so the ring of the row whose details show isn't cut off at the top. Compact's columns leave some out
            // where the list is narrow (a container query on it), and its header names them.
            <div className="flex flex-col gap-1.5 pt-0.5 @container">
              {layout === "compact" && <TorrentColumnsHeader />}
              <GroupedList
                view="torrents"
                groups={groups}
                grouped={grouped}
                keyOf={(torrent) => torrent.id}
                renderItem={(torrent) => (
                  <TorrentRow
                    torrent={torrent}
                    layout={layout}
                    detailsShown={torrent.id === detailsId}
                    onToggleDetails={() => toggleDetails(torrent.id)}
                    onShowFiles={() => setFilesOf(torrent.id)}
                  />
                )}
              />
            </div>
          )}
        </div>
      )}
      <DetailsDock>
        {detailed && (
          <TorrentDetailsPanel
            torrent={detailed}
            onShowFiles={() => setFilesOf(detailed.id)}
            onHide={() => setDetailsId(null)}
          />
        )}
      </DetailsDock>
    </Page>
  )
}

interface TorrentRowProps {
  torrent: Torrent
  /** How it shows: Slots, Rings or Compact. */
  layout: TorrentLayout
  /** Whether the details panel shows it: its row is ringed. */
  detailsShown: boolean
  /** Shows its details in the panel, or hides them. */
  onToggleDetails: () => void
  /** Pick Files, or Show Files once it started: opens the files picker on it. */
  onShowFiles: () => void
}

/** One of a torrent's actions: in its right-click menu, and on its row as an icon button, in More Actions, or in the
 * right-click menu only (`menu`). */
interface RowAction extends MenuItem {
  icon: LucideIcon
  on: "button" | "more" | "menu"
  variant?: ButtonVariant
  /** For a button that shows or hides something: whether it's shown. */
  expanded?: boolean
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
function TorrentRow({ torrent, layout, detailsShown, onToggleDetails, onShowFiles }: TorrentRowProps) {
  const [actionError, setActionError] = useState<ErrorDescription | null>(null)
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
  const destination = torrent.destination ?? undefined
  const hold = torrentHold(torrent)
  const filesChanged = filesChangedNotice(torrent)

  const act = (action: () => Promise<unknown>) => {
    setActionError(null)
    action().catch((error: unknown) => setActionError(describeDownloadError(error)))
  }
  const removeWithFiles = async () => {
    const confirmed = await confirmWithUser({
      title: strings.torrents.removeWithFilesTitle,
      message: strings.torrents.removeWithFilesMessage(title, torrent.downloadFolder ?? ""),
      confirmLabel: strings.torrents.deleteFiles,
      cancelLabel: strings.dialogs.cancel,
    })
    if (confirmed) await removeTorrents([torrent.id], true)
  }
  const restart = async () => {
    const confirmed = await confirmWithUser({
      title: strings.torrents.restartTitle,
      message: strings.torrents.restartMessage(title, torrent.downloadFolder ?? ""),
      confirmLabel: strings.torrents.restartConfirm,
      cancelLabel: strings.dialogs.cancel,
    })
    if (confirmed) await restartTorrent(torrent.id)
  }
  const locateFiles = async () => {
    const folder = await pickFolder(strings.torrents.locateFilesTitle, torrentFolder(torrent) ?? undefined)
    if (folder) await locateTorrentFiles(torrent.id, folder)
  }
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
    {
      label: detailsShown ? strings.tiles.hideDetails : strings.torrents.showDetails,
      icon: detailsShown ? PanelBottomClose : PanelBottomOpen,
      on: "button",
      expanded: detailsShown,
      onSelect: onToggleDetails,
    },
  ]
  const removals: RowAction[] = [
    ...(canRestart(torrent)
      ? [{ label: strings.torrents.restart, icon: RotateCcw, on: "more" as const, onSelect: () => act(restart) }]
      : []),
    {
      label: started ? strings.torrents.removeKeepingFiles : strings.torrents.remove,
      icon: Trash2,
      on: "button",
      danger: true,
      onSelect: () => act(() => remove([torrent.id])),
    },
    ...(started
      ? [
          {
            label: strings.torrents.removeWithFiles,
            icon: Trash2,
            on: "more" as const,
            danger: true,
            onSelect: () => act(removeWithFiles),
          },
        ]
      : []),
  ]

  const lead = reading ? (
    <p className="flex min-w-0 items-center gap-1.5 text-xs text-fg-secondary tabular-nums">
      {torrent.readingSince !== null && <Loader2 size={12} className="shrink-0 animate-spin" />}
      <span className="truncate">
        {joinDetails([
          readingStatus(torrent.readingSince, now),
          torrent.startWhenRead && strings.torrents.startsWhenRead,
        ])}
      </span>
    </p>
  ) : (
    !started && contents && <p className="truncate text-xs text-fg-secondary tabular-nums">{contents}</p>
  )
  const warnsDownloaded = Boolean(torrent.lastDownload) && !started
  const placing = Boolean(video) && torrent.state === "ready"
  const problem = torrent.state === "needsAttention" ? torrent.problem : null
  // Files Missing doesn't need attention: mostly moved or deleted by hand.
  const missing = torrent.state === "filesMissing" ? torrent.problem : null
  const hasMessages = Boolean(
    warnsDownloaded || placing || hold || filesChanged || problem || missing || torrent.unpackProblem || actionError,
  )
  const messages = (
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
      {placing && (
        <>
          <DestinationLine
            destination={destination}
            chosenFolder={torrent.folder}
            onChoose={(folder) => act(() => setTorrentFolder(torrent.id, folder))}
            chosenRuleId={torrent.ruleId}
            onChooseRule={(ruleId) => act(() => setTorrentRule(torrent.id, ruleId))}
          />
          <PickedRuleWarning destination={destination} />
        </>
      )}
      {hold && <StatusMessage tone="neutral" message={hold} />}
      {filesChanged && <StatusMessage tone="warning" message={strings.torrents.filesChanged} detail={filesChanged} />}
      {problem && <StatusMessage tone="danger" {...describeTorrentError(problem)} />}
      {missing && <StatusMessage tone="warning" {...describeTorrentError(missing)} />}
      {torrent.unpackProblem && <StatusMessage tone="danger" {...describeDownloadError(torrent.unpackProblem)} />}
      {actionError && <StatusMessage tone="danger" {...actionError} />}
    </>
  )
  const moreActions = removals.filter((action) => action.on === "more")
  const buttons = (
    <div className="flex shrink-0 flex-wrap items-center justify-end gap-1">
      <RowButtons actions={actions} />
      {copies.length > 0 && <MenuButton label={strings.torrents.copy.label} icon={ClipboardCopy} items={copies} />}
      <RowButtons actions={removals} />
      {moreActions.length > 0 && <Menu label={strings.torrents.moreActions} items={moreActions} />}
    </div>
  )
  const contextMenu = menu.at && (
    <ContextMenu
      label={strings.tiles.menu(title)}
      items={[
        ...actions,
        ...moves.menuItems,
        ...(copies.length > 0 ? [{ label: strings.torrents.copy.label, icon: ClipboardCopy, items: copies }] : []),
        ...removals,
      ]}
      at={menu.at}
      onClose={menu.close}
    />
  )
  const cardEvents = {
    onClick: (event: MouseEvent<HTMLDivElement>) => {
      if (!onAControl(event.target)) onToggleDetails()
    },
    onContextMenu: menu.onContextMenu,
    onKeyDown: menu.openFromKey,
  }
  const ringed = detailsShown && "ring-2 ring-accent"

  if (layout === "compact") {
    return (
      <Card className={classes(TORRENT_COLUMNS, "relative py-1 pr-3 pl-4", ringed)} {...cardEvents}>
        <TorrentHealthDot torrent={torrent} progress={progress} />
        <TorrentKindIcon torrent={torrent} />
        {started ? <TorrentProgressPill torrent={torrent} progress={progress} /> : <span />}
        <TorrentCompactName torrent={torrent} title={title} />
        {started ? (
          <TorrentColumnCells torrent={torrent} progress={progress} />
        ) : (
          <div className="col-[5/-2] min-w-0">{lead}</div>
        )}
        {buttons}
        {hasMessages && <div className="col-[4/-1] flex flex-col gap-1.5 pb-2">{messages}</div>}
        <TorrentEdgeBar torrent={torrent} progress={progress} />
        {contextMenu}
      </Card>
    )
  }
  return (
    <Card className={classes("relative flex items-start gap-3 p-3", ringed)} {...cardEvents}>
      {layout === "rings" ? (
        <TorrentRing torrent={torrent} progress={progress} />
      ) : (
        <TorrentTile torrent={torrent} progress={progress} />
      )}
      <div className="flex min-w-0 flex-1 flex-col gap-1.5">
        <TorrentNameLine torrent={torrent} title={title} details={layout === "rings" ? "all" : "tracker"} />
        {started ? (
          layout === "rings" ? (
            <TorrentChips torrent={torrent} progress={progress} />
          ) : (
            <TorrentStatSlots torrent={torrent} progress={progress} />
          )
        ) : (
          lead
        )}
        {messages}
      </div>
      {buttons}
      <TorrentEdgeBar torrent={torrent} progress={progress} piecesOnly={layout === "rings"} />
      {contextMenu}
    </Card>
  )
}

/** A row's actions shown as icon buttons. */
function RowButtons({ actions }: { actions: readonly RowAction[] }) {
  return actions
    .filter((action) => action.on === "button")
    .map((action) => (
      <IconButton
        key={action.label}
        label={action.label}
        icon={action.icon}
        variant={action.variant}
        aria-expanded={action.expanded}
        onClick={action.onSelect}
      />
    ))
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
