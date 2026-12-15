import { HardDrive } from "lucide-react"
import { pickFolder } from "../api"
import { useSaveTorrentOptions } from "../queries"
import { strings } from "../strings"
import { Button } from "./Button"
import { Card } from "./Card"
import { StatusMessage } from "./StatusMessage"

const text = strings.torrents.rootBanner

/**
 * The Torrents view's sticky banner while Settings → Torrents → Torrent Folder isn't chosen (TSUN-083): Choose Folder…
 * or Use Download Folder, with no other way to dismiss it. Nothing once a choice is saved.
 */
export function TorrentRootBanner() {
  const { options, save, error } = useSaveTorrentOptions()
  if (options?.root.kind !== "notChosen") return null

  async function chooseFolder() {
    const chosen = await pickFolder(text.chooseTitle)
    if (chosen) await save({ root: { kind: "folder", path: chosen } })
  }

  return (
    <Card className="flex flex-col gap-2 p-3" role="region" aria-label={text.title}>
      <div className="flex gap-2">
        <HardDrive size={16} aria-hidden className="mt-0.5 shrink-0 text-fg-secondary" />
        <div className="flex min-w-0 flex-col gap-0.5">
          <p className="font-medium">{text.title}</p>
          <p className="text-xs text-fg-muted">{text.body}</p>
          <div className="mt-1.5 flex flex-wrap gap-2">
            <Button size="sm" variant="primary" onClick={() => void chooseFolder()}>
              {text.chooseFolder}
            </Button>
            <Button size="sm" onClick={() => void save({ root: { kind: "downloadFolder" } })}>
              {text.useDownloadFolder}
            </Button>
          </div>
        </div>
      </div>
      {error && <StatusMessage tone="danger" {...error} />}
    </Card>
  )
}
