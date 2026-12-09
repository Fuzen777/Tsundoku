import { useState } from "react"
import { Link, ListChecks, Loader2, Magnet, RefreshCw, X } from "lucide-react"
import {
  removeTorrents,
  restoreRemovedTorrents,
  setTorrentFolder,
  setTorrentRule,
  setTorrentSharedFiles,
  tryTorrentAgain,
} from "../api"
import type { Torrent } from "../bindings/Torrent"
import { Card } from "../components/Card"
import { DestinationLine, PickedRuleWarning } from "../components/DestinationLine"
import { EmptyState } from "../components/EmptyState"
import { IconButton } from "../components/IconButton"
import { Page } from "../components/Page"
import { PresentItem } from "../components/PresentItem"
import { SavedSharedFiles } from "../components/SavedSharedFiles"
import { StatusMessage } from "../components/StatusMessage"
import { WaysToAdd, type WayToAdd } from "../components/WaysToAdd"
import { useCopyLink } from "../copyLink"
import { describeDownloadError, describeTorrentError, type ErrorDescription } from "../errors"
import { useNowEverySecond } from "../holds"
import { ListKeysContext, useListKeys } from "../presence"
import { useTorrents } from "../queries"
import { strings } from "../strings"
import { canTryAgain, picksFiles, readingStatus, torrentContents, torrentTitle } from "../torrents"
import { useOfferUndo } from "../undo"

/** The ways to add a torrent the empty view offers: a magnet link pasted, or copied while the watcher is on. */
const TORRENT_WAYS: readonly WayToAdd[] = ["paste", "watch"]

/**
 * Magnet links and .torrent files, from the moment they're added until they're removed: a magnet link while its file
 * list is asked of its peers, then each torrent with its files, its size and where the rules send it, or why it needs
 * attention. Nothing downloads from here yet.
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

/** A torrent's row: its name, what it holds or how its file list is read, where it goes, and why it needs attention;
 * then Pick Files, Try Again, Copy Link and Remove. */
function TorrentRow({ torrent }: { torrent: Torrent }) {
  const [actionError, setActionError] = useState<ErrorDescription | null>(null)
  const [showsFiles, setShowsFiles] = useState(false)
  const copyLink = useCopyLink()
  const remove = useRemoveTorrents()
  const reading = torrent.state === "gettingFileList"
  const now = useNowEverySecond(reading && torrent.readingSince !== null)
  const title = torrentTitle(torrent)
  const contents = torrentContents(torrent)
  const video = torrent.video
  const pickable = picksFiles(torrent)
  const destination = torrent.destination ?? undefined

  const act = (action: () => Promise<void>) => {
    setActionError(null)
    action().catch((error: unknown) => setActionError(describeDownloadError(error)))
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
        ) : (
          contents && <p className="truncate text-xs text-fg-secondary tabular-nums">{contents}</p>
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
        <IconButton label={strings.torrents.remove} icon={X} onClick={() => act(() => remove([torrent.id]))} />
      </div>
    </Card>
  )
}

/** Removes torrents, then offers for a few seconds to put them back as they were. */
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
