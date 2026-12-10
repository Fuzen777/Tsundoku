import { useEffect, useRef, useState } from "react"
import {
  CircleStop,
  ClipboardCopy,
  Download,
  ListChecks,
  Loader2,
  Magnet,
  PanelBottomClose,
  PanelBottomOpen,
  Pause,
  Play,
  RefreshCw,
  Trash2,
  X,
  type LucideIcon,
} from "lucide-react"
import {
  confirmWithUser,
  removeTorrents,
  restoreRemovedTorrents,
  resumeSeeding,
  resumeTorrent,
  setTorrentFolder,
  setTorrentRule,
  startTorrent,
  stopSeeding,
  stopTorrent,
  tryTorrentAgain,
} from "../api"
import type { Torrent } from "../bindings/Torrent"
import type { ButtonVariant } from "../components/Button"
import { Card } from "../components/Card"
import { ContextMenu } from "../components/ContextMenu"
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
import { ProgressBar } from "../components/ProgressBar"
import { StatusMessage } from "../components/StatusMessage"
import { TorrentDetailsPanel } from "../components/TorrentDetailsPanel"
import { classes } from "../components/styles"
import { WaysToAdd, type WayToAdd } from "../components/WaysToAdd"
import { describeDownloadError, describeTorrentError, type ErrorDescription } from "../errors"
import { formatDay, joinDetails } from "../format"
import { describeHold, useNowEverySecond } from "../holds"
import { useRuleGroupOf, useTorrentArrangement, useTorrents } from "../queries"
import { useTorrentProgress, useTorrentsComputed } from "../queueEvents"
import { onAControl } from "../queueItems"
import { strings } from "../strings"
import {
  TORRENT_FILTERS,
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
  torrentContents,
  torrentDetails,
  torrentFraction,
  torrentRuns,
  torrentStage,
  torrentTitle,
  type TorrentFilter,
} from "../torrents"
import { useTorrentCopies } from "../torrentCopies"
import { TORRENT_GROUPS, TORRENT_SORTS, torrentGroup, torrentSortKey, torrentStatusGroup } from "../torrentList"
import { useOfferUndo } from "../undo"
import { useContextMenu } from "../useContextMenu"

/** The ways to add a torrent the empty view offers: a magnet link pasted, or copied while the watcher is on. */
const TORRENT_WAYS: readonly WayToAdd[] = ["paste", "watch"]

/** The filter picked last, kept while the app runs, as other views keep their folded groups. */
let keptFilter: TorrentFilter = "all"

/**
 * Magnet links and .torrent files, from the moment they're added until they're removed: a magnet link while its file
 * list is asked of its peers, then each torrent with its files, its size and where the rules send it, Start, and once
 * started how its download comes along; or why it needs attention. The sidebar lists its filters with their counts; the
 * torrents the one picked shows are grouped and sorted as the toolbar says (by their latest progress for a sort that
 * follows it, such as Download Speed), and, grouped, the sidebar lists their groups under the filter. A torrent clicked
 * shows its details in the panel along the bottom.
 */
export function TorrentsView() {
  const { data: torrents = [] } = useTorrents()
  const [filter, setFilter] = useState<TorrentFilter>(keptFilter)
  useEffect(() => {
    keptFilter = filter
  }, [filter])
  const [detailsId, setDetailsId] = useState<number | null>(null)
  // Pick Files' last press: the details panel then shows that torrent's files, which it scrolls to.
  const [filesAsked, setFilesAsked] = useState<FilesAsked | null>(null)
  const { arrangement, ready, change: changeArrangement, error: arrangeError } = useTorrentArrangement()
  const { group, byStatus, sort, descending } = arrangement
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
  // Gone from the list, its details close.
  const detailed = torrents.find((torrent) => torrent.id === detailsId) ?? null
  const toggleDetails = (id: number) => {
    setFilesAsked(null)
    setDetailsId((current) => (current === id ? null : id))
  }
  const pickFiles = (id: number) => {
    setDetailsId(id)
    setFilesAsked((before) => ({ id, press: (before?.press ?? 0) + 1 }))
  }
  return (
    <Page title={strings.nav.torrents} scrollRef={scrollRef} onScroll={markShown}>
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
            // Padded so the ring of the row whose details show isn't cut off at the top.
            <div className="pt-0.5">
              <GroupedList
                view="torrents"
                groups={groups}
                grouped={grouped}
                keyOf={(torrent) => torrent.id}
                renderItem={(torrent) => (
                  <TorrentRow
                    torrent={torrent}
                    detailsShown={torrent.id === detailsId}
                    onToggleDetails={() => toggleDetails(torrent.id)}
                    onPickFiles={() => pickFiles(torrent.id)}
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
            filesAsked={filesAsked?.id === detailed.id ? filesAsked.press : null}
            onHide={() => setDetailsId(null)}
          />
        )}
      </DetailsDock>
    </Page>
  )
}

interface TorrentRowProps {
  torrent: Torrent
  /** Whether the details panel shows it: its row is ringed. */
  detailsShown: boolean
  /** Shows its details in the panel, or hides them. */
  onToggleDetails: () => void
  /** Pick Files: shows its details in the panel, at its files, which are ticked there. */
  onPickFiles: () => void
}

/** Pick Files pressed on a torrent, by its ID, and which press it was, counted while the view is open. */
interface FilesAsked {
  id: number
  press: number
}

/** One of a torrent's actions: in its right-click menu, and on its row as an icon button or in More Actions. */
interface RowAction extends MenuItem {
  icon: LucideIcon
  on: "button" | "more"
  variant?: ButtonVariant
  /** For a button that shows or hides something: whether it's shown. */
  expanded?: boolean
}

/** A torrent's row: its name, what it holds or how its file list is read; before it starts, where it goes, with Pick
 * Files and Start; once started, how far it is, its speeds, peers, ratio and time left, with Pause or Resume; why it
 * needs attention; then Show Details, Copy (its magnet link, name, hashes, folder and trackers) and Remove. A click
 * anywhere but a control shows its details too. Its right-click menu (or the menu key's, or Shift+F10's) has the
 * same actions, Copy as a submenu. */
function TorrentRow({ torrent, detailsShown, onToggleDetails, onPickFiles }: TorrentRowProps) {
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
  const stage = torrentStage(torrent, progress)
  const hold = torrent.state === "waiting" ? torrent.hold : null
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

  const actions: RowAction[] = [
    ...(pickable
      ? [
          {
            // Its files are ticked in the details panel, which this opens at them.
            label: strings.postFiles.pickFiles,
            icon: ListChecks,
            on: "button" as const,
            onSelect: onPickFiles,
          },
        ]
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
    {
      label: started ? strings.torrents.removeKeepingFiles : strings.torrents.remove,
      icon: X,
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

  return (
    <Card
      className={classes("flex items-start gap-3 p-3", detailsShown && "ring-2 ring-accent")}
      onClick={(event) => {
        if (!onAControl(event.target)) onToggleDetails()
      }}
      onContextMenu={menu.onContextMenu}
      onKeyDown={menu.openFromKey}
    >
      <div className="flex size-10 shrink-0 items-center justify-center rounded-md bg-input text-fg-muted">
        <Magnet size={20} strokeWidth={1.5} />
      </div>
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <p className="truncate font-medium" data-tooltip={title}>
          {title}
        </p>
        {reading ? (
          <p className="flex items-center gap-1.5 text-xs text-fg-secondary tabular-nums">
            {torrent.readingSince !== null && <Loader2 size={12} className="shrink-0 animate-spin" />}
            {joinDetails([
              readingStatus(torrent.readingSince, now),
              torrent.startWhenRead && strings.torrents.startsWhenRead,
            ])}
          </p>
        ) : started ? (
          <p className="truncate text-xs text-fg-secondary tabular-nums">
            {joinDetails([stage, ...torrentDetails(torrent, progress)])}
          </p>
        ) : (
          contents && <p className="truncate text-xs text-fg-secondary tabular-nums">{contents}</p>
        )}
        {(torrentRuns(torrent) || torrent.state === "moving") && (
          <ProgressBar value={torrentFraction(torrent, progress)} label={stage ?? strings.torrents.stages.downloading} />
        )}
        {torrent.lastDownload && !started && (
          <StatusMessage
            tone="warning"
            message={strings.preview.alreadyDownloaded(
              formatDay(torrent.lastDownload.downloadedAt),
              torrent.lastDownload.preset,
            )}
          />
        )}
        {video && torrent.state === "ready" && (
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
        {hold && <StatusMessage tone="neutral" message={describeHold(hold)} />}
        {filesChanged && <StatusMessage tone="warning" message={strings.torrents.filesChanged} detail={filesChanged} />}
        {torrent.state === "needsAttention" && torrent.problem && (
          <StatusMessage tone="danger" {...describeTorrentError(torrent.problem)} />
        )}
        {torrent.unpackProblem && <StatusMessage tone="danger" {...describeDownloadError(torrent.unpackProblem)} />}
        {actionError && <StatusMessage tone="danger" {...actionError} />}
      </div>
      <div className="flex shrink-0 flex-wrap items-center justify-end gap-1">
        <RowButtons actions={actions} />
        {copies.length > 0 && <MenuButton label={strings.torrents.copy.label} icon={ClipboardCopy} items={copies} />}
        <RowButtons actions={removals} />
        {removals.some((action) => action.on === "more") && (
          <Menu label={strings.torrents.moreActions} items={removals.filter((action) => action.on === "more")} />
        )}
      </div>
      {menu.at && (
        <ContextMenu
          label={strings.tiles.menu(title)}
          items={[
            ...actions,
            ...(copies.length > 0 ? [{ label: strings.torrents.copy.label, icon: ClipboardCopy, items: copies }] : []),
            ...removals,
          ]}
          at={menu.at}
          onClose={menu.close}
        />
      )}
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
