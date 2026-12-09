import type { ReactNode } from "react"
import { PanelBottomClose } from "lucide-react"
import type { Torrent } from "../bindings/Torrent"
import { describeDownloadError } from "../errors"
import { formatBytes, formatSpeed, joinDetails } from "../format"
import { useTorrentDetails, useTorrentOptions } from "../queries"
import { strings } from "../strings"
import { dhtOn, fileProgressText, peersBySpeed, torrentStreams, torrentTitle, trackerAnswerText } from "../torrents"
import { Card } from "./Card"
import { IconButton } from "./IconButton"
import { StatusMessage } from "./StatusMessage"

/**
 * A torrent's details, in the panel along the bottom of the Torrents view (`DetailsDock`): its folder and info hashes,
 * each file with how much of it is downloaded, the peers connected while it runs, and each tracker with its last
 * answer. Read again every second while it runs.
 */
export function TorrentDetailsPanel({ torrent, onHide }: { torrent: Torrent; onHide: () => void }) {
  const running = torrentStreams(torrent)
  const { data: details, error } = useTorrentDetails(torrent.id, running)
  const { data: options } = useTorrentOptions()
  const text = strings.torrents.details
  const folder = torrent.downloadFolder ?? torrent.folder ?? torrent.destination?.folder ?? null
  const peers = peersBySpeed(details?.peers ?? [])
  return (
    <Card className="flex flex-col gap-3 p-3">
      <div className="flex items-center gap-3">
        <p className="min-w-0 flex-1 truncate font-medium" data-tooltip={torrentTitle(torrent)}>
          {torrentTitle(torrent)}
        </p>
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
      {details && details.files.length > 0 && (
        <Section title={text.files}>
          <ul className="flex flex-col">
            {details.files.map((file) => (
              <li key={file.path} className="flex items-baseline gap-3 py-0.5 text-xs tabular-nums">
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
      )}
      {running && (
        <Section title={text.peers}>
          {peers.length === 0 ? (
            <p className="text-xs text-fg-muted">{text.noPeers}</p>
          ) : (
            <ul className="flex flex-col">
              {peers.map((peer) => (
                <li key={peer.address} className="flex items-baseline gap-3 py-0.5 text-xs tabular-nums">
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
      {details && (
        <Section title={text.trackers}>
          {details.trackers.length === 0 ? (
            <p className="text-xs text-fg-muted">
              {!options || dhtOn(options) ? text.noTrackers : text.noTrackersWithoutDht}
            </p>
          ) : (
            <ul className="flex flex-col">
              {details.trackers.map((tracker) => (
                <li key={tracker.url} className="flex items-baseline gap-3 py-0.5 text-xs">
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
    </Card>
  )
}

/** A part of the details, under its heading. */
function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="flex min-w-0 flex-col gap-1">
      <h3 className="text-xs font-medium text-fg-muted">{title}</h3>
      {children}
    </section>
  )
}
