import { useEffect, useRef, useState, type MouseEvent, type ReactNode, type Ref } from "react"
import { ClipboardCopy, PanelBottomClose } from "lucide-react"
import { setTorrentSharedFiles } from "../api"
import type { Torrent } from "../bindings/Torrent"
import { useCopy } from "../copyLink"
import { describeDownloadError, type ErrorDescription } from "../errors"
import { MOTION_MS } from "../motion"
import { formatBytes, formatSpeed, joinDetails } from "../format"
import { useTorrentDetails, useTorrentOptions } from "../queries"
import { strings } from "../strings"
import { useTorrentCopies } from "../torrentCopies"
import {
  dhtOn,
  fileProgressText,
  peersBySpeed,
  picksFiles,
  torrentFilePath,
  torrentFolder,
  torrentStreams,
  torrentTitle,
  trackerAnswerText,
  trackerName,
} from "../torrents"
import { useContextMenu } from "../useContextMenu"
import { Card } from "./Card"
import { ContextMenu } from "./ContextMenu"
import { IconButton } from "./IconButton"
import type { MenuItem } from "./Menu"
import { MenuButton } from "./MenuButton"
import { SavedSharedFiles } from "./SavedSharedFiles"
import { StatusMessage } from "./StatusMessage"

/**
 * A torrent's details, in the panel along the bottom of the Torrents view (`DetailsDock`): its folder and info hashes,
 * each tracker with its last answer, the peers connected while it runs, and last, each file with how much of it is
 * downloaded. Read again every second while it runs. Before it starts, a torrent of several files has them there as the
 * list to tick (Pick Files on its row opens the panel at them), so they're never listed twice. Copy, by Hide Details,
 * opens the torrent's Copy list; a tracker's, a peer's or a file's right-click menu copies its own.
 */
export function TorrentDetailsPanel({
  torrent,
  filesAsked,
  onHide,
}: {
  torrent: Torrent
  /** Which press of Pick Files on it showed the panel, if one did: its files are then scrolled into sight. */
  filesAsked: number | null
  onHide: () => void
}) {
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
  const peers = peersBySpeed(details?.peers ?? [])
  const picking = picksFiles(torrent) ? torrent.video : null
  const [pickError, setPickError] = useState<ErrorDescription | null>(null)
  const filesSection = useRef<HTMLElement>(null)
  // Once the panel has risen, so the files' place is where it ends.
  useEffect(() => {
    if (filesAsked === null) return
    const wait = window.setTimeout(
      () => filesSection.current?.scrollIntoView({ block: "start", behavior: "smooth" }),
      MOTION_MS,
    )
    return () => window.clearTimeout(wait)
  }, [filesAsked])
  /** A line's right-click: its own Copy actions, at the pointer. */
  const openLineMenu = (event: MouseEvent<HTMLElement>, items: MenuItem[]) => {
    setLineItems(items)
    lineMenu.onContextMenu(event)
  }
  return (
    <Card className="flex flex-col gap-3 p-3">
      <div className="flex items-center gap-1">
        <p className="mr-2 min-w-0 flex-1 truncate font-medium" data-tooltip={torrentTitle(torrent)}>
          {torrentTitle(torrent)}
        </p>
        {copies.length > 0 && <MenuButton label={copyText.label} icon={ClipboardCopy} items={copies} />}
        <IconButton label={strings.tiles.hideDetails} icon={PanelBottomClose} onClick={onHide} />
      </div>
      {error && <StatusMessage tone="danger" {...describeDownloadError(error)} />}
      <div className="grid gap-3 sm:grid-cols-2">
        {folder && (
          <Section title={text.folder}>
            <p className="font-mono text-xs break-all text-fg-secondary select-text">{folder}</p>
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
      {picking ? (
        <Section title={text.files} ref={filesSection}>
          <SavedSharedFiles
            video={picking}
            downloadedBefore={torrent.lastDownload !== null}
            save={(picked) => {
              setPickError(null)
              return setTorrentSharedFiles(torrent.id, [...picked])
            }}
            onError={(problem) => setPickError(describeDownloadError(problem))}
          />
          {pickError && <StatusMessage tone="danger" {...pickError} />}
        </Section>
      ) : (
        details &&
        details.files.length > 0 && (
          <Section title={text.files} ref={filesSection}>
            <ul className="flex flex-col">
              {details.files.map((file) => (
                <li
                  key={file.path}
                  className="flex items-baseline gap-3 py-0.5 text-xs tabular-nums"
                  onContextMenu={(event) => {
                    if (!folder) return
                    const path = torrentFilePath(folder, file.path)
                    openLineMenu(event, [
                      { label: copyText.filePath.label, onSelect: () => copy(path, copyText.filePath) },
                    ])
                  }}
                >
                  <span
                    className={file.picked ? "min-w-0 flex-1 truncate" : "min-w-0 flex-1 truncate text-fg-muted"}
                    data-tooltip={file.path}
                  >
                    {file.path}
                  </span>
                  <span className="shrink-0 text-fg-secondary">{formatBytes(file.size)}</span>
                  <span className="w-16 shrink-0 text-right text-fg-secondary">{fileProgressText(file)}</span>
                </li>
              ))}
            </ul>
          </Section>
        )
      )}
      {lineMenu.at && (
        <ContextMenu label={copyText.label} items={lineItems} at={lineMenu.at} onClose={lineMenu.close} />
      )}
    </Card>
  )
}

/** A part of the details, under its heading. */
function Section({ title, children, ref }: { title: string; children: ReactNode; ref?: Ref<HTMLElement> }) {
  return (
    <section ref={ref} className="flex min-w-0 flex-col gap-1">
      <h3 className="text-xs font-medium text-fg-muted">{title}</h3>
      {children}
    </section>
  )
}
