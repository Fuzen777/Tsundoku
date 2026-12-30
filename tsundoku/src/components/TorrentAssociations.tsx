import { FileAssociationsPicker } from "@fuzen/ui/react"
import { useState } from "react"
import { openDefaultApps, reapplyTorrentHandlers } from "../api"
import type { TorrentOptions } from "../bindings/TorrentOptions"
import { useIdentity } from "../identity"
import { useTorrentHandlersStatus } from "../queries"
import { strings } from "../strings"
import { handlersOf, tickedHandlers } from "../torrents"
import { StatusMessage } from "./StatusMessage"

const text = strings.settings

interface TorrentAssociationsProps {
  options: TorrentOptions | undefined
  save: (changes: Partial<TorrentOptions>) => Promise<unknown>
}

/**
 * Open with Tsundoku, in Settings → Torrents and the first-run setup: the shared picker for magnet links and .torrent
 * files, with who Windows opens them with now, read every 2 seconds, and the steps for what only Windows' Default Apps
 * settings can change.
 */
export function TorrentAssociations({ options, save }: TorrentAssociationsProps) {
  const { data: status, refetch } = useTorrentHandlersStatus()
  const { isDev } = useIdentity()
  const [failure, setFailure] = useState<{ message: string; detail: string } | null>(null)

  const attempt = (action: () => Promise<void>, message: string) => {
    setFailure(null)
    action()
      .then(() => refetch())
      .catch((caught: unknown) => setFailure({ message, detail: String(caught) }))
  }

  return (
    <>
      <p className="text-xs text-fg-muted">{isDev ? text.openWithDevHint : text.openWithHint}</p>
      {!isDev && options && status && (
        <FileAssociationsPicker
          appName="Tsundoku"
          className="open-with-picker"
          selectedIds={tickedHandlers(options.handlers)}
          status={status}
          onChangeSelected={(ids) => {
            setFailure(null)
            void save({ handlers: handlersOf(ids) }).then(() => refetch())
          }}
          onRefreshStatus={() => void refetch()}
          onReapply={() => attempt(reapplyTorrentHandlers, text.reapplyFailed)}
          onOpenDefaultApps={() => attempt(openDefaultApps, text.defaultAppsFailed)}
        />
      )}
      {failure && <StatusMessage tone="danger" {...failure} />}
    </>
  )
}
