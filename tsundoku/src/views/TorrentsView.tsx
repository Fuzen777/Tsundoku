import { useRef, useState } from "react"
import {
  CircleStop,
  Download,
  Link,
  ListChecks,
  Loader2,
  Magnet,
  PanelBottomClose,
  PanelBottomOpen,
  Play,
  RefreshCw,
  X,
} from "lucide-react"
import {
  confirmWithUser,
  removeTorrents,
  restoreRemovedTorrents,
  resumeSeeding,
  resumeTorrent,
  setTorrentFolder,
  setTorrentRule,
  setTorrentSharedFiles,
  startTorrent,
  stopSeeding,
  stopTorrent,
  tryTorrentAgain,
} from "../api"
import type { Torrent } from "../bindings/Torrent"
import { Card } from "../components/Card"
import { useFilterChapters } from "../chapters"
import { DetailsDock } from "../components/DetailsDock"
import { DestinationLine, PickedRuleWarning } from "../components/DestinationLine"
import { EmptyState } from "../components/EmptyState"
import { IconButton } from "../components/IconButton"
import { Menu } from "../components/Menu"
import { Page } from "../components/Page"
import { PresentItem } from "../components/PresentItem"
import { ProgressBar } from "../components/ProgressBar"
import { SavedSharedFiles } from "../components/SavedSharedFiles"
import { StatusMessage } from "../components/StatusMessage"
import { TorrentDetailsPanel } from "../components/TorrentDetailsPanel"
import { classes } from "../components/styles"
import { WaysToAdd, type WayToAdd } from "../components/WaysToAdd"
import { useCopyLink } from "../copyLink"
import { describeDownloadError, describeTorrentError, type ErrorDescription } from "../errors"
import { formatDay, joinDetails } from "../format"
import { describeHold, useNowEverySecond } from "../holds"
import { ListKeysContext, useListKeys } from "../presence"
import { useTorrents } from "../queries"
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
import { useOfferUndo } from "../undo"

/** The ways to add a torrent the empty view offers: a magnet link pasted, or copied while the watcher is on. */
const TORRENT_WAYS: readonly WayToAdd[] = ["paste", "watch"]

/** The filter picked last, kept while the app runs, as other views keep their folded groups. */
let keptFilter: TorrentFilter = "all"

/**
 * Magnet links and .torrent files, from the moment they're added until they're removed: a magnet link while its file
 * list is asked of its peers, then each torrent with its files, its size and where the rules send it, Start, and once
 * started how its download comes along; or why it needs attention. The sidebar lists its filters with their counts; a
 * torrent clicked shows its details in the panel along the bottom.
 */
export function TorrentsView() {
  const { data: torrents = [] } = useTorrents()
  const [filter, setFilter] = useState<TorrentFilter>(keptFilter)
  const [detailsId, setDetailsId] = useState<number | null>(null)
  const scrollRef = useRef<HTMLDivElement>(null)
  const counted = useTorrentsComputed((progressOf) => JSON.stringify(filterCounts(torrents, progressOf)))
  const counts = JSON.parse(counted) as Record<TorrentFilter, number>
  const fitting = useTorrentsComputed((progressOf) =>
    torrents
      .filter((torrent) => fitsFilter(torrent, progressOf(torrent), filter))
      .map((torrent) => torrent.id)
      .join(","),
  )
  const shownIds = new Set(fitting.split(",").filter(Boolean).map(Number))
  const shown = torrents.filter((torrent) => shownIds.has(torrent.id))
  useFilterChapters({
    view: "torrents",
    filters: TORRENT_FILTERS.map((id) => ({ id, title: strings.torrents.filters[id], count: counts[id] })),
    picked: filter,
    onPick: (id) => {
      if (!isTorrentFilter(id)) return
      keptFilter = id
      setFilter(id)
    },
    scrollRef,
  })
  const listKeys = useListKeys(
    "torrents",
    shown.map((torrent) => torrent.id),
  )
  // Gone from the list, its details close.
  const detailed = torrents.find((torrent) => torrent.id === detailsId) ?? null
  const toggleDetails = (id: number) => setDetailsId((current) => (current === id ? null : id))
  return (
    <Page title={strings.nav.torrents} scrollRef={scrollRef}>
      {torrents.length === 0 ? (
        <EmptyState icon={Magnet} title={strings.torrents.emptyTitle} body={strings.torrents.emptyBody}>
          <WaysToAdd ways={TORRENT_WAYS} />
        </EmptyState>
      ) : shown.length === 0 ? (
        <p className="text-sm text-fg-muted">{strings.torrents.noneInFilter}</p>
      ) : (
        <ListKeysContext value={listKeys}>
          {/* Padded so the ring of the row whose details show isn't cut off at the top. */}
          <div className="flex flex-col gap-2 pt-0.5">
            {shown.map((torrent) => (
              <PresentItem key={torrent.id} itemKey={torrent.id}>
                <TorrentRow
                  torrent={torrent}
                  detailsShown={torrent.id === detailsId}
                  onToggleDetails={() => toggleDetails(torrent.id)}
                />
              </PresentItem>
            ))}
          </div>
        </ListKeysContext>
      )}
      <DetailsDock>
        {detailed && <TorrentDetailsPanel torrent={detailed} onHide={() => setDetailsId(null)} />}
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
}

/** A torrent's row: its name, what it holds or how its file list is read; before it starts, where it goes, with Pick
 * Files and Start; once started, how far it is, its speeds, peers, ratio and time left, with Stop or Resume; why it
 * needs attention; then Show Details, Copy Link and Remove. A click anywhere but a control shows its details too. */
function TorrentRow({ torrent, detailsShown, onToggleDetails }: TorrentRowProps) {
  const [actionError, setActionError] = useState<ErrorDescription | null>(null)
  const [showsFiles, setShowsFiles] = useState(false)
  const copyLink = useCopyLink()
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

  return (
    <Card
      className={classes("flex items-start gap-3 p-3", detailsShown && "ring-2 ring-accent")}
      onClick={(event) => {
        if (!onAControl(event.target)) onToggleDetails()
      }}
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
        {torrentRuns(torrent) && (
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
        {video && pickable && showsFiles && (
          <SavedSharedFiles
            video={video}
            downloadedBefore={torrent.lastDownload !== null}
            save={(picked) => setTorrentSharedFiles(torrent.id, [...picked])}
            onError={(error) => setActionError(describeDownloadError(error))}
          />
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
        {pickable && (
          <IconButton
            label={showsFiles ? strings.postFiles.hideFiles : strings.postFiles.pickFiles}
            icon={ListChecks}
            aria-expanded={showsFiles}
            onClick={() => setShowsFiles((shown) => !shown)}
          />
        )}
        {(torrent.state === "ready" || (reading && !torrent.startWhenRead)) && (
          <IconButton
            label={torrent.lastDownload ? strings.torrents.downloadAgain : strings.torrents.start}
            icon={Download}
            variant="secondary"
            onClick={() => act(() => startTorrent(torrent.id))}
          />
        )}
        {canStop(torrent) && (
          <IconButton
            label={strings.torrents.stop}
            icon={CircleStop}
            variant="secondary"
            onClick={() => act(() => stopTorrent(torrent.id))}
          />
        )}
        {torrent.state === "stopped" && (
          <IconButton
            label={strings.torrents.resume}
            icon={Play}
            variant="secondary"
            onClick={() => act(() => resumeTorrent(torrent.id))}
          />
        )}
        {torrent.state === "seeding" && (
          <IconButton
            label={strings.torrents.stopSeeding}
            icon={CircleStop}
            variant="secondary"
            onClick={() => act(() => stopSeeding(torrent.id))}
          />
        )}
        {canResumeSeeding(torrent) && (
          <IconButton
            label={strings.torrents.resumeSeeding}
            icon={Play}
            variant="secondary"
            onClick={() => act(() => resumeSeeding(torrent.id))}
          />
        )}
        {canTryAgain(torrent) && (
          <IconButton
            label={strings.torrents.tryAgain}
            icon={RefreshCw}
            variant="secondary"
            onClick={() => act(() => tryTorrentAgain(torrent.id))}
          />
        )}
        <IconButton
          label={detailsShown ? strings.tiles.hideDetails : strings.torrents.showDetails}
          icon={detailsShown ? PanelBottomClose : PanelBottomOpen}
          aria-expanded={detailsShown}
          onClick={onToggleDetails}
        />
        {torrent.link && (
          <IconButton label={strings.copyLink.label} icon={Link} onClick={() => copyLink(torrent.link ?? "")} />
        )}
        <IconButton
          label={started ? strings.torrents.removeKeepingFiles : strings.torrents.remove}
          icon={X}
          onClick={() => act(() => remove([torrent.id]))}
        />
        {started && (
          <Menu
            label={strings.torrents.moreActions}
            items={[{ label: strings.torrents.removeWithFiles, danger: true, onSelect: () => act(removeWithFiles) }]}
          />
        )}
      </div>
    </Card>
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
