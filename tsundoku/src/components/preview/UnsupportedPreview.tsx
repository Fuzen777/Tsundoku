import { FolderOpen, Play } from "lucide-react"
import { typeOfFile } from "../../fileTypes"
import { formatBytes, formatDay } from "../../format"
import { useFileTypes } from "../../queries"
import { strings } from "../../strings"
import { Button } from "../Button"
import { FileTypeIcon } from "../FileTypeIcon"

interface UnsupportedPreviewProps {
  fileName: string
  extension: string
  size: number | null
  modifiedAt: number | null
  reason: string
  onOpenExternal: () => void
  onShowInFolder: () => void
}

export function UnsupportedPreview({
  fileName,
  extension,
  size,
  modifiedAt,
  reason,
  onOpenExternal,
  onShowInFolder,
}: UnsupportedPreviewProps) {
  const fileTypes = useFileTypes()
  const typeId = typeOfFile(fileTypes, fileName)
  const text = strings.filePreview

  return (
    <div className="flex w-full max-w-md flex-col items-center gap-4 rounded-md border border-line bg-card p-6 text-center shadow-lg">
      <div className="flex size-16 items-center justify-center rounded-md bg-input text-fg-secondary">
        <FileTypeIcon id={typeId} size={30} />
      </div>
      <div className="flex min-w-0 flex-col gap-1">
        <h2 className="text-base font-semibold text-fg">{text.unsupportedTitle}</h2>
        <p className="truncate font-mono text-xs text-fg-secondary select-text" data-tooltip={fileName}>
          {fileName}
        </p>
        <p className="text-xs text-fg-muted">{reason}</p>
      </div>
      <dl className="grid w-full grid-cols-[auto_1fr] gap-x-4 gap-y-1 rounded-md border border-line bg-surface px-3 py-2 text-left text-xs">
        {extension && (
          <>
            <dt className="text-fg-muted">{text.typeLabel}</dt>
            <dd className="font-mono text-fg-secondary uppercase">.{extension}</dd>
          </>
        )}
        {size !== null && (
          <>
            <dt className="text-fg-muted">{text.size}</dt>
            <dd className="text-fg-secondary tabular-nums">{formatBytes(size)}</dd>
          </>
        )}
        {modifiedAt !== null && (
          <>
            <dt className="text-fg-muted">{text.modified}</dt>
            <dd className="text-fg-secondary tabular-nums">{formatDay(modifiedAt)}</dd>
          </>
        )}
      </dl>
      <div className="flex flex-wrap justify-center gap-2 pt-1">
        <Button onClick={onShowInFolder}>
          <FolderOpen size={14} />
          {text.showInFolder}
        </Button>
        <Button variant="primary" onClick={onOpenExternal}>
          <Play size={14} />
          {text.openInDefaultApp}
        </Button>
      </div>
    </div>
  )
}
