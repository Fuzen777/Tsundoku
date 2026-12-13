import { useState, type MouseEvent, type ReactNode } from "react"
import { ClipboardCopy, Eye, Files, FolderOpen, FolderPen, FolderTree, ListChecks, PanelBottomClose, Play, Undo2 } from "lucide-react"
import { openTorrent, showTorrentInFolder } from "../api"
import type { Torrent } from "../bindings/Torrent"
import type { TorrentFileProgress } from "../bindings/TorrentFileProgress"
import { useCopy } from "../copyLink"
import { describeDownloadError, type ErrorDescription } from "../errors"
import { canOpenOrPreviewTorrent } from "../filePreview"
import { FileTypeIcon } from "./FileTypeIcon"
import { formatBytes, formatSpeed, joinDetails } from "../format"
import { useAppActions } from "../navigation"
import { useFileTypes, useTorrentDetails, useTorrentOptions } from "../queries"
import { strings } from "../strings"
import { useTorrentCopies } from "../torrentCopies"
import { useTorrentMoves } from "../torrentMoves"
import {
  dhtOn,
  peersBySpeed,
  picksFiles,
  showsFiles,
  torrentContentsSummary,
  torrentFolder,
  torrentStreams,
  torrentTitle,
  trackerAnswerText,
  trackerName,
  typeProgressText,
} from "../torrents"
import { useContextMenu } from "../useContextMenu"
import { Button } from "./Button"
import { Card } from "./Card"
import { ContextMenu } from "./ContextMenu"
import { IconButton } from "./IconButton"
import { Menu, type MenuItem } from "./Menu"
import { MenuButton } from "./MenuButton"
import { StatusMessage } from "./StatusMessage"
import { classes } from "./styles"

/**
 * A torrent's details, in the panel along the bottom of the Torrents view (`DetailsDock`): first what it holds at a
 * glance (`ContentsSummary`), beside its folder and info hashes; then each tracker with its last answer, and the peers
 * connected while it runs. Read again every second while it runs. Its files themselves are in the files picker, which
 * the summary's Pick Files (before it starts) or Show Files (after) opens. Copy, by Hide Details, opens the torrent's
 * Copy list; a tracker's or a peer's right-click menu copies its own.
 */
export function TorrentDetailsPanel({
  torrent,
  onShowFiles,
  onHide,
}: {
  torrent: Torrent
  /** Opens the files picker on it. */
  onShowFiles: () => void
  onHide: () => void
}) {
  const { previewFile } = useAppActions()
  const running = torrentStreams(torrent)
  const { data: details, error } = useTorrentDetails(torrent.id, running)
  const { data: options } = useTorrentOptions()
  const copies = useTorrentCopies(torrent)
  const copy = useCopy()
  const lineMenu = useContextMenu()
  const [lineItems, setLineItems] = useState<MenuItem[]>([])
  const text = strings.torrents.details
  const copyText = strings.torrents.copy
  const folder = torrentFolder(torrent)
  const [moveError, setMoveError] = useState<ErrorDescription | null>(null)
  const canOpen = canOpenOrPreviewTorrent(torrent)
  const runFileAction = (action: () => Promise<void>) => {
    setMoveError(null)
    action().catch((failure: unknown) => setMoveError(describeDownloadError(failure)))
  }
  const moves = useTorrentMoves(torrent, (action) => {
    setMoveError(null)
    action().catch((failure: unknown) => setMoveError(describeDownloadError(failure)))
  })
  const peers = peersBySpeed(details?.peers ?? [])
  /** A line's right-click: its own Copy actions, at the pointer. */
  const openLineMenu = (event: MouseEvent<HTMLElement>, items: MenuItem[]) => {
    setLineItems(items)
    lineMenu.onContextMenu(event)
  }
  return (
    <Card className="@container flex flex-col gap-3 p-3">
      <div className="flex items-center gap-1">
        <p className="mr-2 min-w-0 flex-1 truncate font-medium" data-tooltip={torrentTitle(torrent)}>
          {torrentTitle(torrent)}
        </p>
        {canOpen && (
          <>
            <IconButton
              label={strings.torrents.preview}
              icon={Eye}
              variant="secondary"
              onClick={() => previewFile({ kind: "torrent", torrentId: torrent.id, fileIndex: null })}
            />
            <IconButton
              label={strings.torrents.openFile}
              icon={Play}
              onClick={() => runFileAction(() => openTorrent(torrent.id))}
            />
            <IconButton
              label={strings.torrents.showInFolder}
              icon={FolderOpen}
              onClick={() => runFileAction(() => showTorrentInFolder(torrent.id))}
            />
          </>
        )}
        {copies.length > 0 && <MenuButton label={copyText.label} icon={ClipboardCopy} items={copies} />}
        <IconButton label={strings.tiles.hideDetails} icon={PanelBottomClose} onClick={onHide} />
      </div>
      {error && <StatusMessage tone="danger" {...describeDownloadError(error)} />}
      <div className="grid gap-3 @3xl:grid-cols-2">
        <ContentsSummary torrent={torrent} files={details?.files ?? null} onShowFiles={onShowFiles} />
        <div className="flex min-w-0 flex-col gap-3">
          {folder && (
            <Section
              title={text.folder}
              action={
                moves.movable && (
                  <span className="-my-1 flex shrink-0 items-center">
                    <IconButton label={strings.preview.chooseFolder} icon={FolderPen} onClick={moves.chooseFolder} />
                    {moves.usualFolder && (
                      <IconButton label={strings.preview.usualFolder} icon={Undo2} onClick={moves.usualFolder} />
                    )}
                    {moves.rules && moves.rules.length > 0 && (
                      <Menu label={strings.preview.applyRule} icon={FolderTree} items={moves.rules} />
                    )}
                    {moves.matchingRules && (
                      <IconButton label={strings.preview.matchingRules} icon={Undo2} onClick={moves.matchingRules} />
                    )}
                  </span>
                )
              }
            >
              <p className="font-mono text-xs break-all text-fg-secondary select-text">{folder}</p>
              {torrent.extractedTo ? (
                torrent.archivesCleaned ? (
                  <p className="text-xs text-fg-muted">{strings.torrents.archiveCleanedAfterSeeding}</p>
                ) : torrent.moveTo && torrent.state !== "moving" ? (
                  <p className="text-xs break-all text-fg-muted">
                    {strings.torrents.archiveMovesOnceComplete(torrent.moveTo)}
                  </p>
                ) : (
                  torrent.downloadFolder &&
                  torrent.downloadFolder.toLowerCase() !== torrent.extractedTo.toLowerCase() && (
                    <p className="text-xs break-all text-fg-muted">
                      {strings.torrents.archiveSeedsFrom(torrent.downloadFolder)}
                    </p>
                  )
                )
              ) : (
                torrent.moveTo &&
                torrent.state !== "moving" && (
                  <p className="text-xs break-all text-fg-muted">{strings.torrents.movesOnceComplete(torrent.moveTo)}</p>
                )
              )}
              {moveError && <StatusMessage tone="danger" {...moveError} />}
            </Section>
          )}
          <Section title={text.hashes}>
            <dl className="grid grid-cols-[auto_1fr] gap-x-2 font-mono text-xs text-fg-secondary">
              {torrent.v1Hash && (
                <>
                  <dt className="text-fg-muted">{text.v1Hash}</dt>
                  <dd className="break-all select-text">{torrent.v1Hash}</dd>
                </>
              )}
              {torrent.v2Hash && (
                <>
                  <dt className="text-fg-muted">{text.v2Hash}</dt>
                  <dd className="break-all select-text">{torrent.v2Hash}</dd>
                </>
              )}
            </dl>
          </Section>
        </div>
      </div>
      {details && (
        <Section title={text.trackers}>
          {details.trackers.length === 0 ? (
            <p className="text-xs text-fg-muted">
              {!options || dhtOn(options) ? text.noTrackers : text.noTrackersWithoutDht}
            </p>
          ) : (
            <ul className="flex flex-col">
              {details.trackers.map((tracker) => (
                <li
                  key={tracker.url}
                  className="flex items-baseline gap-3 py-0.5 text-xs"
                  onContextMenu={(event) => {
                    const name = trackerName(torrent.trackers, tracker.url)
                    openLineMenu(event, [
                      {
                        label: copyText.trackerUrls(1).label,
                        onSelect: () => copy(tracker.url, copyText.trackerUrls(1)),
                      },
                      { label: copyText.trackerNames(1).label, onSelect: () => copy(name, copyText.trackerNames(1)) },
                    ])
                  }}
                >
                  <span className="min-w-0 flex-1 truncate font-mono text-fg-secondary" data-tooltip={tracker.url}>
                    {tracker.url}
                  </span>
                  <span
                    className={
                      tracker.answer.kind === "refused" ? "shrink-0 text-danger" : "shrink-0 text-fg-secondary"
                    }
                  >
                    {trackerAnswerText(tracker.answer)}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </Section>
      )}
      {running && (
        <Section title={text.peers}>
          {peers.length === 0 ? (
            <p className="text-xs text-fg-muted">{text.noPeers}</p>
          ) : (
            <ul className="flex flex-col">
              {peers.map((peer) => (
                <li
                  key={peer.address}
                  className="flex items-baseline gap-3 py-0.5 text-xs tabular-nums"
                  onContextMenu={(event) =>
                    openLineMenu(event, [
                      { label: copyText.peerAddress.label, onSelect: () => copy(peer.address, copyText.peerAddress) },
                    ])
                  }
                >
                  <span className="w-48 shrink-0 truncate font-mono text-fg-secondary" data-tooltip={peer.address}>
                    {peer.address}
                  </span>
                  <span className="min-w-0 flex-1 truncate">{peer.client}</span>
                  <span className="shrink-0 text-fg-secondary">
                    {joinDetails([
                      strings.torrents.downloadSpeed(formatSpeed(peer.downloadSpeed)),
                      strings.torrents.uploadSpeed(formatSpeed(peer.uploadSpeed)),
                      text.peerProgress(Math.floor(peer.progress * 100)),
                    ])}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </Section>
      )}
      {lineMenu.at && (
        <ContextMenu label={copyText.label} items={lineItems} at={lineMenu.at} onClose={lineMenu.close} />
      )}
    </Card>
  )
}

interface ContentsSummaryProps {
  torrent: Torrent
  /** Its details' files, which say how much of each is downloaded, once read. */
  files: readonly TorrentFileProgress[] | null
  onShowFiles: () => void
}

/** What a torrent holds, at a glance: "24 files · 8.4 GB · 3 folders" (the files picked of all of them while some are
 * left out), then a line per type of file (`torrentContentsSummary`), its icon, name, files and size, and once it started
 * how much of them is downloaded; a type left out is muted. Pick Files (before it starts) or Show Files (after), for a
 * torrent of several files, opens the files picker. Nothing before its file list is read. */
function ContentsSummary({ torrent, files, onShowFiles }: ContentsSummaryProps) {
  const summary = torrentContentsSummary(torrent, files, useFileTypes())
  if (!summary) return null
  const text = strings.torrents.details
  const picking = picksFiles(torrent)
  const action = showsFiles(torrent) && (
    <Button size="sm" variant="ghost" onClick={onShowFiles}>
      {picking ? <ListChecks size={14} aria-hidden /> : <Files size={14} aria-hidden />}
      {picking ? strings.postFiles.pickFiles : strings.torrents.showFiles}
    </Button>
  )
  return (
    <Section title={text.contents} action={action}>
      <p className="text-xs text-fg-secondary tabular-nums">{summary.line}</p>
      <ul
        className={classes(
          "grid items-center gap-x-3 gap-y-0.5 text-xs tabular-nums",
          summary.started
            ? "grid-cols-[auto_minmax(0,auto)_auto_auto_auto]"
            : "grid-cols-[auto_minmax(0,auto)_auto_auto]",
          "w-max max-w-full",
        )}
      >
        {summary.types.map((total) => {
          const leftOut = total.picked === 0
          return (
            <li key={total.type.id} className={classes("contents", leftOut ? "text-fg-muted" : "text-fg-secondary")}>
              <FileTypeIcon id={total.type.id} size={14} className="text-fg-muted" aria-hidden />
              <span className={classes("truncate", !leftOut && "text-fg")}>{total.type.name}</span>
              <span className="text-right whitespace-nowrap">{text.contentsFiles(total.picked, total.files)}</span>
              <span className="text-right whitespace-nowrap">
                {text.contentsSize(
                  formatBytes(total.pickedBytes),
                  total.picked < total.files ? formatBytes(total.bytes) : null,
                )}
              </span>
              {summary.started && <span className="text-right whitespace-nowrap">{typeProgressText(total)}</span>}
            </li>
          )
        })}
      </ul>
    </Section>
  )
}

/** A part of the details, under its heading, with a button on the heading's right when it has one. */
function Section({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="flex min-w-0 flex-col gap-1">
      {action ? (
        <div className="flex min-h-7 items-center justify-between gap-2">
          <h3 className="text-xs font-medium text-fg-muted">{title}</h3>
          {action}
        </div>
      ) : (
        <h3 className="text-xs font-medium text-fg-muted">{title}</h3>
      )}
      {children}
    </section>
  )
}
