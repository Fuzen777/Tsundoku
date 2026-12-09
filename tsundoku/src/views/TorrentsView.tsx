import { useState } from "react"
import { CircleStop, Download, Link, ListChecks, Loader2, Magnet, Play, RefreshCw, X } from "lucide-react"
import {
  confirmWithUser,
  removeTorrents,
  restoreRemovedTorrents,
  resumeTorrent,
  setTorrentFolder,
  setTorrentRule,
  setTorrentSharedFiles,
  startTorrent,
  stopTorrent,
  tryTorrentAgain,
} from "../api"
import type { Torrent } from "../bindings/Torrent"
import { Card } from "../components/Card"
import { DestinationLine, PickedRuleWarning } from "../components/DestinationLine"
import { EmptyState } from "../components/EmptyState"
import { IconButton } from "../components/IconButton"
import { Menu } from "../components/Menu"
import { Page } from "../components/Page"
import { PresentItem } from "../components/PresentItem"
import { ProgressBar } from "../components/ProgressBar"
import { SavedSharedFiles } from "../components/SavedSharedFiles"
import { StatusMessage } from "../components/StatusMessage"
import { WaysToAdd, type WayToAdd } from "../components/WaysToAdd"
import { useCopyLink } from "../copyLink"
import { describeDownloadError, describeTorrentError, type ErrorDescription } from "../errors"
import { joinDetails } from "../format"
import { describeHold, useNowEverySecond } from "../holds"
import { ListKeysContext, useListKeys } from "../presence"
import { useTorrents } from "../queries"
import { useTorrentProgress } from "../queueEvents"
import { strings } from "../strings"
import {
  canStop,
  canTryAgain,
  hasStarted,
  picksFiles,
  readingStatus,
  torrentContents,
  torrentDetails,
  torrentFraction,
  torrentRuns,
  torrentStage,
  torrentTitle,
} from "../torrents"
import { useOfferUndo } from "../undo"

/** The ways to add a torrent the empty view offers: a magnet link pasted, or copied while the watcher is on. */
const TORRENT_WAYS: readonly WayToAdd[] = ["paste", "watch"]

/**
 * Magnet links and .torrent files, from the moment they're added until they're removed: a magnet link while its file
 * list is asked of its peers, then each torrent with its files, its size and where the rules send it, Start, and once
 * started how its download comes along; or why it needs attention.
 */
export function TorrentsView() {
  const { data: torrents = [] } = useTorrents()
  const listKeys = useListKeys(
    "torrents",
    torrents.map((torrent) => torrent.id),
  )
  return (
    <Page title={strings.nav.torrents}>
      {torrents.length === 0 ? (
        <EmptyState icon={Magnet} title={strings.torrents.emptyTitle} body={strings.torrents.emptyBody}>
          <WaysToAdd ways={TORRENT_WAYS} />
        </EmptyState>
      ) : (
        <ListKeysContext value={listKeys}>
          <div className="flex flex-col gap-2">
            {torrents.map((torrent) => (
              <PresentItem key={torrent.id} itemKey={torrent.id}>
                <TorrentRow torrent={torrent} />
              </PresentItem>
            ))}
          </div>
        </ListKeysContext>
      )}
    </Page>
  )
}

/** A torrent's row: its name, what it holds or how its file list is read; before it starts, where it goes, with Pick
 * Files and Start; once started, how far it is, its speeds, peers, ratio and time left, with Stop or Resume; why it
 * needs attention; then Copy Link and Remove. */
function TorrentRow({ torrent }: { torrent: Torrent }) {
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
    <Card className="flex items-start gap-3 p-3">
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
            {readingStatus(torrent.readingSince, now)}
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
            downloadedBefore={false}
            save={(picked) => setTorrentSharedFiles(torrent.id, [...picked])}
            onError={(error) => setActionError(describeDownloadError(error))}
          />
        )}
        {hold && <StatusMessage tone="neutral" message={describeHold(hold)} />}
        {torrent.state === "needsAttention" && torrent.problem && (
          <StatusMessage tone="danger" {...describeTorrentError(torrent.problem)} />
        )}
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
        {torrent.state === "ready" && (
          <IconButton
            label={strings.torrents.start}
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
        {canTryAgain(torrent) && (
          <IconButton
            label={strings.torrents.tryAgain}
            icon={RefreshCw}
            variant="secondary"
            onClick={() => act(() => tryTorrentAgain(torrent.id))}
          />
        )}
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
