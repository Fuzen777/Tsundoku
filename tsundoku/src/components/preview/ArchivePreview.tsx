import { useMemo, useState, type MouseEvent } from "react"
import { Eye } from "lucide-react"
import type { ArchiveEntryInfo } from "../../bindings/ArchiveEntryInfo"
import type { ArchiveFormat } from "../../bindings/ArchiveFormat"
import { strings } from "../../strings"
import { useContextMenu } from "../../useContextMenu"
import { ContextMenu } from "../ContextMenu"
import { SharedFilesList } from "../SharedFilesList"
import { StatusMessage } from "../StatusMessage"

interface ArchivePreviewProps {
  format: ArchiveFormat
  readOnly: boolean
  entries: readonly ArchiveEntryInfo[]
  onPreviewEntry: (entry: ArchiveEntryInfo) => void
}

const EMPTY_SET: ReadonlySet<number> = new Set()

export function ArchivePreview({ format: _format, readOnly, entries, onPreviewEntry }: ArchivePreviewProps) {
  const fileEntries = useMemo(() => entries.filter((entry) => !entry.isDir), [entries])
  const listed = useMemo(() => fileEntries.map((entry) => ({ path: entry.path, size: entry.size })), [fileEntries])
  const menu = useContextMenu()
  const [menuEntry, setMenuEntry] = useState<ArchiveEntryInfo | null>(null)
  const text = strings.filePreview

  if (fileEntries.length === 0) {
    return (
      <div className="rounded-md border border-line bg-card p-6 text-sm text-fg-secondary">
        {text.emptyArchive}
      </div>
    )
  }

  const openEntry = (listedIndex: number) => {
    const entry = fileEntries[listedIndex]
    if (entry && !readOnly && entry.extractable) {
      onPreviewEntry(entry)
    }
  }

  return (
    <div className="flex size-full min-h-0 flex-col gap-3 p-4">
      <div className="shrink-0">
        <StatusMessage
          tone="neutral"
          message={readOnly ? text.readOnlyArchiveHint : text.previewEntryHint}
        />
      </div>
      <div className="flex min-h-0 flex-1 flex-col rounded-md border border-line bg-card p-4">
        <SharedFilesList
          files={listed}
          picked={EMPTY_SET}
          leftOut={null}
          downloadedBefore={false}
          readOnly
          fill
          onFilePreview={!readOnly ? openEntry : undefined}
          onFileMenu={
            !readOnly
              ? (listedIndex: number, event: MouseEvent<HTMLElement>) => {
                  const entry = fileEntries[listedIndex]
                  if (!entry || !entry.extractable) return
                  setMenuEntry(entry)
                  menu.onContextMenu(event)
                }
              : undefined
          }
          onChange={() => {}}
        />
      </div>
      {menu.at && menuEntry && (
        <ContextMenu
          label={menuEntry.path}
          items={[
            {
              label: text.preview,
              icon: Eye,
              onSelect: () => onPreviewEntry(menuEntry),
            },
          ]}
          at={menu.at}
          onClose={menu.close}
        />
      )}
    </div>
  )
}
