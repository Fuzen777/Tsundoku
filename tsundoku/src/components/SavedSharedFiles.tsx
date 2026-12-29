import { useMemo, type ReactNode } from "react"
import type { VideoInfo } from "../bindings/VideoInfo"
import { useHeldTicks } from "../heldTicks"
import { useLeftOutSharedFiles } from "../queries"
import { isReadOnlyRemoteArchive } from "../remoteZip"
import { sharedLeftOutMessage, sharedPickedOf } from "../sharedFiles"
import { strings } from "../strings"
import { SharedFilesList } from "./SharedFilesList"
import { StatusMessage } from "./StatusMessage"
import { classes } from "./styles"

interface SavedSharedFilesProps {
  video: VideoInfo
  /** A folder downloaded before starts with the files it didn't take then. */
  downloadedBefore: boolean
  save: (picked: Set<number>) => Promise<void>
  onError: (error: unknown) => void
  /** In the files picker: its view (List or Gallery) and size, filling its card or full page, with its view controls
   * over the files. */
  view?: "list" | "gallery"
  size?: number
  fill?: boolean
  groupByType?: boolean
  controls?: ReactNode
}

/** A read shared folder's files to pick from, as on the preview card, with ticks kept on what they belong to (a
 * pending link, a torrent), saved as they change. */
export function SavedSharedFiles({
  video,
  downloadedBefore,
  save,
  onError,
  view,
  size,
  fill = false,
  groupByType,
  controls,
}: SavedSharedFilesProps) {
  const { data: leftOut } = useLeftOutSharedFiles(video, downloadedBefore)
  const files = video.sharedFiles
  const readOnlyArchive = isReadOnlyRemoteArchive(video)
  const saved = useMemo(() => sharedPickedOf(files ?? []), [files])
  const [picked, change] = useHeldTicks(saved, save, onError)
  return (
    <div className={classes("flex flex-col gap-2 pt-1", fill && "min-h-0 flex-1")}>
      {readOnlyArchive ? (
        <StatusMessage tone="neutral" message={strings.remoteZip.solidReadOnlyNote} />
      ) : (
        leftOut && <StatusMessage tone="neutral" message={sharedLeftOutMessage(leftOut, picked)} />
      )}
      <SharedFilesList
        files={files ?? []}
        picked={picked}
        leftOut={leftOut ?? null}
        downloadedBefore={downloadedBefore}
        selectable={!readOnlyArchive}
        view={view}
        size={size}
        fill={fill}
        groupByType={groupByType}
        controls={controls}
        onChange={change}
      />
    </div>
  )
}
