import { useEffect, useMemo, useState, type MouseEvent, type ReactNode } from "react"
import { createPortal } from "react-dom"
import { Eye, FolderOpen, Maximize2, Minimize2, Play, X } from "lucide-react"
import { openTorrentFile, setTorrentSharedFiles, showTorrentFileInFolder, startTorrent } from "../api"
import type { PickerLayout } from "../bindings/PickerLayout"
import type { PickerView } from "../bindings/PickerView"
import type { Torrent } from "../bindings/Torrent"
import type { TorrentFileProgress } from "../bindings/TorrentFileProgress"
import { useCopy } from "../copyLink"
import { describeDownloadError, type ErrorDescription } from "../errors"
import { canOpenOrPreviewTorrentFile } from "../filePreview"
import { useAppActions } from "../navigation"
import { classifyFileName, useDoubleClickAction } from "../doubleClickAction"
import { useFileTypes, usePickerLayout, useTorrentDetails } from "../queries"
import { useTorrentProgress } from "../queueEvents"
import { sharedPickedOf, type ListedFile } from "../sharedFiles"
import { strings } from "../strings"
import {
  fileProgress,
  picksFiles,
  torrentContentsSummary,
  torrentFilePath,
  torrentFolder,
  torrentStreams,
  torrentTitle,
} from "../torrents"
import { useContextMenu } from "../useContextMenu"
import { Button } from "./Button"
import { Card } from "./Card"
import { ContextMenu } from "./ContextMenu"
import { IconButton } from "./IconButton"
import { PickerViewControls } from "./PickerViewControls"
import { SavedSharedFiles } from "./SavedSharedFiles"
import { SharedFilesList } from "./SharedFilesList"
import { ToggleButton } from "./SegmentedControl"
import { StatusMessage } from "./StatusMessage"
import { TorrentTile } from "./TorrentRowParts"
import { Tooltip } from "./Tooltip"

/** The views the files picker offers: a file has no picture of its own, so Masonry would only repeat Gallery. */
const FILE_VIEWS: readonly PickerView[] = ["list", "gallery"]

interface TorrentFilesPickerProps {
  torrent: Torrent
  /** Opens in full page (Settings → Adding Links' Pick in Full Page, as a listing's picker does). */
  startFullPage: boolean
  startBlocked?: boolean
  onClose: () => void
}

/**
 * A torrent's files, opened by Pick Files on its row (or its right-click menu) or Pick Files / Show Files in its details
 * panel's summary. Before it starts, its files to tick, as a shared folder's (`SavedSharedFiles`), with the type boxes,
 * the filter, and Start and Done under them; once started, each file with how far it's downloaded, read again every
 * second while it runs, a file's right-click copying its full path. List shows them as a tree of rows, Gallery as a card
 * per file under its folder's row, remembered in the settings (`pickers.torrentFiles`). As the listing picker, it lays
 * itself over the whole window (View in Full Page, as it opens with Pick in Full Page), or sits as a card over the
 * torrents taking at most 60% of the window's height, its files scrolling inside; Escape leaves the full page.
 */
export function TorrentFilesPicker({ torrent, startFullPage, startBlocked = false, onClose }: TorrentFilesPickerProps) {
  const [fullPage, setFullPage] = useState(startFullPage)
  const { layout, change: changeLayout } = usePickerLayout("torrentFiles")
  const progress = useTorrentProgress(torrent)
  const { data: details, error: detailsError } = useTorrentDetails(torrent.id, torrentStreams(torrent))
  const picking = picksFiles(torrent) ? torrent.video : null
  const title = torrentTitle(torrent)
  const summary = torrentContentsSummary(torrent, details?.files ?? null, useFileTypes())

  // Escape leaves the full page.
  useEffect(() => {
    if (!fullPage) return
    const leave = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented) setFullPage(false)
    }
    window.addEventListener("keydown", leave)
    return () => window.removeEventListener("keydown", leave)
  }, [fullPage])

  const controls = (
    <>
      <ToggleButton
        label={strings.sharedFiles.groupByType}
        hint={strings.sharedFiles.groupByTypeHint}
        pressed={layout.groupByType}
        onChange={(groupByType) => changeLayout((latest) => ({ ...latest, groupByType }))}
      />
      <PickerViewControls
        layout={shownLayout(layout)}
        views={FILE_VIEWS}
        sizeLabels={strings.torrents.filesPicker.sizes}
        onChange={changeLayout}
      />
      <IconButton
        label={fullPage ? strings.picker.exitFullPage : strings.picker.fullPage}
        icon={fullPage ? Minimize2 : Maximize2}
        onClick={() => setFullPage((wasFull) => !wasFull)}
      />
    </>
  )
  const view = layout.view === "list" ? "list" : "gallery"
  const content = (
    <>
      <div className="flex items-start gap-3">
        <TorrentTile torrent={torrent} progress={progress} />
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <p className="line-clamp-2 font-semibold select-text" data-tooltip={title}>
            {title}
          </p>
          {summary && <p className="text-xs text-fg-secondary tabular-nums">{summary.whole}</p>}
        </div>
        <IconButton label={strings.preview.close} icon={X} onClick={onClose} />
      </div>
      {picking ? (
        <PickedFiles torrent={torrent} view={view} size={layout.size} groupByType={layout.groupByType} controls={controls} startBlocked={startBlocked} onClose={onClose} />
      ) : detailsError ? (
        <StatusMessage tone="danger" {...describeDownloadError(detailsError)} />
      ) : (
        details &&
        details.files.length > 0 && (
          <StartedFiles torrent={torrent} files={details.files} view={view} size={layout.size} groupByType={layout.groupByType} controls={controls} />
        )
      )}
    </>
  )
  if (!fullPage) return <Card className="flex max-h-[60vh] min-h-0 flex-col gap-3 p-4">{content}</Card>
  // Over the whole window but its title bar (the tabs' row, 56 px), as the listing picker's full page: the title bar
  // stays in reach, since Windows' Snap Layouts sits over its Maximize.
  return createPortal(
    <div role="dialog" aria-label={title} className="fixed inset-x-0 top-14 bottom-0 z-40 flex flex-col gap-4 bg-bg p-6">
      {content}
    </div>,
    document.body,
  )
}

/** The layout as the files picker shows it: Masonry, which it doesn't offer, as Gallery. */
function shownLayout(layout: PickerLayout): PickerLayout {
  return layout.view === "masonry" ? { ...layout, view: "gallery" } : layout
}

interface FilesProps {
  torrent: Torrent
  view: "list" | "gallery"
  size: number
  groupByType: boolean
  /** The view controls and View in Full Page, on the line over the files. */
  controls: ReactNode
}

/** A torrent's files to tick before it starts, saved as they change, then Start (Download Again for one the history
 * has), which closes the picker, and Done. Start is off while nothing is ticked. */
function PickedFiles({
  torrent,
  view,
  size,
  groupByType,
  controls,
  startBlocked,
  onClose,
}: FilesProps & { startBlocked: boolean; onClose: () => void }) {
  const [error, setError] = useState<ErrorDescription | null>(null)
  const [starting, setStarting] = useState(false)
  const video = torrent.video
  const nothingPicked = sharedPickedOf(video?.sharedFiles ?? []).size === 0
  if (!video) return null
  const start = () => {
    setError(null)
    setStarting(true)
    startTorrent(torrent.id).then(onClose, (caught: unknown) => {
      setStarting(false)
      setError(describeDownloadError(caught))
    })
  }
  return (
    <>
      <SavedSharedFiles
        video={video}
        downloadedBefore={torrent.lastDownload !== null}
        save={(picked) => {
          setError(null)
          return setTorrentSharedFiles(torrent.id, [...picked])
        }}
        onError={(problem) => setError(describeDownloadError(problem))}
        view={view}
        size={size}
        groupByType={groupByType}
        fill
        controls={controls}
      />
      <div className="flex flex-col items-end gap-2">
        {error && <StatusMessage tone="danger" {...error} />}
        <div className="flex flex-wrap items-center justify-end gap-2">
          <Button onClick={onClose}>{strings.torrents.filesPicker.done}</Button>
          {torrent.state === "ready" &&
            (() => {
              const startButton = (
                <Button variant="primary" loading={starting} disabled={nothingPicked || startBlocked} onClick={start}>
                  {torrent.lastDownload ? strings.torrents.downloadAgain : strings.torrents.start}
                </Button>
              )
              return startBlocked ? (
                <Tooltip label={strings.torrents.startNeedsRoot}>{startButton}</Tooltip>
              ) : (
                startButton
              )
            })()}
        </div>
      </div>
    </>
  )
}

/** A started torrent's files, as its details read them every second while it runs: those picked ticked (they can't be
 * changed once it started), each with how far it's downloaded. A file's right-click copies its full path. */
function StartedFiles({ torrent, files, view, size, groupByType, controls }: FilesProps & { files: readonly TorrentFileProgress[] }) {
  const { previewFile } = useAppActions()
  const doubleClick = useDoubleClickAction()
  const listed = useListedFiles(files)
  const picked = useMemo(() => new Set(files.flatMap((file, index) => (file.picked ? [index] : []))), [files])
  const folder = torrent.downloadFolder ?? torrentFolder(torrent)
  const copy = useCopy()
  const menu = useContextMenu()
  const [menuFile, setMenuFile] = useState<{ index: number; path: string } | null>(null)
  const [fileError, setFileError] = useState<ErrorDescription | null>(null)
  const copyText = strings.torrents.copy

  const runFileAction = (action: () => Promise<void>) => {
    setFileError(null)
    action().catch((caught: unknown) => setFileError(describeDownloadError(caught)))
  }

  const canUse = (index: number) => {
    const file = files[index]
    return file !== undefined && canOpenOrPreviewTorrentFile(torrent, file)
  }

  const launchWarning = doubleClick.armed ? doubleClick.armedWarning(doubleClick.armed.key) : null

  return (
    <>
      {launchWarning && <StatusMessage tone="warning" message={launchWarning} />}
      {fileError && <StatusMessage tone="danger" {...fileError} />}
      <SharedFilesList
        files={listed}
        picked={picked}
        leftOut={null}
        downloadedBefore={false}
        readOnly
        view={view}
        size={size}
        groupByType={groupByType}
        fill
        controls={controls}
        progressOf={(index) => (files[index] ? fileProgress(files[index]) : null)}
        onFilePreview={(index) => {
          if (canUse(index)) previewFile({ kind: "torrent", torrentId: torrent.id, fileIndex: index })
        }}
        onFileOpen={(index) => {
          if (!canUse(index)) return
          const file = files[index]
          if (!file) return
          doubleClick.trigger({
            targetKey: `torrent-file:${torrent.id}:${index}`,
            classification: classifyFileName(file.path),
            onInApp: () => previewFile({ kind: "torrent", torrentId: torrent.id, fileIndex: index }),
            onSystem: () => runFileAction(() => openTorrentFile(torrent.id, index)),
            onFolder: () => runFileAction(() => showTorrentFileInFolder(torrent.id, index)),
          })
        }}
        onFileMenu={
          folder
            ? (index: number, event: MouseEvent<HTMLElement>) => {
                const file = files[index]
                if (!file) return
                setMenuFile({ index, path: torrentFilePath(folder, file.path) })
                menu.onContextMenu(event)
              }
            : undefined
        }
        onChange={() => {}}
      />
      {menu.at && menuFile && (
        <ContextMenu
          label={copyText.label}
          items={[
            ...(canUse(menuFile.index)
              ? [
                  {
                    label: strings.torrents.preview,
                    icon: Eye,
                    onSelect: () => previewFile({ kind: "torrent", torrentId: torrent.id, fileIndex: menuFile.index }),
                  },
                  {
                    label: strings.torrents.openFile,
                    icon: Play,
                    onSelect: () => runFileAction(() => openTorrentFile(torrent.id, menuFile.index)),
                  },
                  {
                    label: strings.torrents.showInFolder,
                    icon: FolderOpen,
                    onSelect: () => runFileAction(() => showTorrentFileInFolder(torrent.id, menuFile.index)),
                  },
                ]
              : []),
            { label: copyText.filePath.label, onSelect: () => copy(menuFile.path, copyText.filePath) },
          ]}
          at={menu.at}
          onClose={menu.close}
        />
      )}
    </>
  )
}

/** A torrent's files as the list takes them, kept the same while their paths and sizes are, so the tree isn't worked out
 * again each time their progress is read. */
function useListedFiles(files: readonly TorrentFileProgress[]): readonly ListedFile[] {
  const [listed, setListed] = useState<readonly ListedFile[]>(() => listedOf(files))
  if (!sameListing(listed, files)) setListed(listedOf(files))
  return listed
}

function listedOf(files: readonly TorrentFileProgress[]): ListedFile[] {
  return files.map(({ path, size }) => ({ path, size }))
}

function sameListing(listed: readonly ListedFile[], files: readonly TorrentFileProgress[]): boolean {
  return listed.length === files.length && files.every((file, index) => listed[index].path === file.path && listed[index].size === file.size)
}
