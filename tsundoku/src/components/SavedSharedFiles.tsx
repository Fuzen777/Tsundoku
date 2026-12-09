import { useMemo } from "react"
import type { VideoInfo } from "../bindings/VideoInfo"
import { useHeldTicks } from "../heldTicks"
import { useLeftOutSharedFiles } from "../queries"
import { sharedLeftOutMessage, sharedPickedOf } from "../sharedFiles"
import { SharedFilesList } from "./SharedFilesList"
import { StatusMessage } from "./StatusMessage"

interface SavedSharedFilesProps {
  video: VideoInfo
  /** A folder downloaded before starts with the files it didn't take then. */
  downloadedBefore: boolean
  save: (picked: Set<number>) => Promise<void>
  onError: (error: unknown) => void
}

/** A read shared folder's files to pick from, as on the preview card, with ticks kept on what they belong to (a
 * pending link, a torrent), saved as they change. */
export function SavedSharedFiles({ video, downloadedBefore, save, onError }: SavedSharedFilesProps) {
  const { data: leftOut } = useLeftOutSharedFiles(video, downloadedBefore)
  const files = video.sharedFiles
  const saved = useMemo(() => sharedPickedOf(files ?? []), [files])
  const [picked, change] = useHeldTicks(saved, save, onError)
  return (
    <div className="flex flex-col gap-2 pt-1">
      {leftOut && <StatusMessage tone="neutral" message={sharedLeftOutMessage(leftOut, picked)} />}
      <SharedFilesList
        files={files ?? []}
        picked={picked}
        leftOut={leftOut ?? null}
        downloadedBefore={downloadedBefore}
        onChange={change}
      />
    </div>
  )
}
