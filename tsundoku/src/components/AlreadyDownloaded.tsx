import { useState } from "react"
import { Eye, FolderOpen, Play } from "lucide-react"
import { openDownload, showDownloadInFolder } from "../api"
import type { PastDownload } from "../bindings/PastDownload"
import { describeHistoryError, type ErrorDescription } from "../errors"
import { formatDay } from "../format"
import { useAppActions } from "../navigation"
import { strings } from "../strings"
import { IconButton } from "./IconButton"
import { StatusMessage } from "./StatusMessage"

/** The duplicate warning: when and how the item was downloaded, and where the previous file is. */
export function AlreadyDownloaded({ download }: { download: PastDownload }) {
  const { previewFile } = useAppActions()
  const [openError, setOpenError] = useState<ErrorDescription | null>(null)
  const run = (action: (downloadId: number) => Promise<void>) => {
    setOpenError(null)
    action(download.id).catch((error: unknown) => setOpenError(describeHistoryError(error)))
  }
  return (
    <>
      <StatusMessage
        tone="warning"
        message={strings.preview.alreadyDownloaded(formatDay(download.downloadedAt), download.preset)}
        detail={download.filePath}
      >
        {download.fileExists ? (
          <>
            <IconButton
              label={strings.filePreview.preview}
              icon={Eye}
              variant="secondary"
              onClick={() => previewFile({ kind: "download", downloadId: download.id, position: null })}
            />
            <IconButton
              label={strings.preview.openFile}
              icon={Play}
              variant="secondary"
              onClick={() => run(openDownload)}
            />
            <IconButton
              label={strings.preview.showInFolder}
              icon={FolderOpen}
              onClick={() => run(showDownloadInFolder)}
            />
          </>
        ) : (
          <p className="text-xs text-fg-secondary">{strings.history.errors.fileMissing}</p>
        )}
      </StatusMessage>
      {openError && <StatusMessage tone="danger" {...openError} />}
    </>
  )
}
