import { useState } from "react"
import {
  Check,
  CircleAlert,
  ClipboardCopy,
  Clock,
  Download,
  ExternalLink,
  Eye,
  FileText,
  Film,
  FolderInput,
  FolderOpen,
  Globe,
  Images,
  KeyRound,
  Link,
  Link2,
  ListStart,
  PanelBottomClose,
  PanelBottomOpen,
  Pause,
  Pencil,
  Play,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Trash2,
  X,
  type LucideIcon,
} from "lucide-react"
import {
  cancelDownload,
  downloadNext,
  openBrowser,
  openCheckWindow,
  openDownload,
  openWebPage,
  resumeDownload,
  retryDownload,
  showDownloadInFolder,
  stopDownload,
  switchQueueMirror,
  tryDownloadNow,
} from "../api"
import type { QueueItem } from "../bindings/QueueItem"
import type { QueueState } from "../bindings/QueueState"
import { useCopyLink } from "../copyLink"
import { describeDownloadError, type ErrorDescription } from "../errors"
import { joinDetails } from "../format"
import { describeHold, waitedBrowser } from "../holds"
import { videoGalleryInfo } from "../multiImagePreview"
import { alternateMirrors, switchMirrorMenuItems } from "../mirrors"
import { useAppActions } from "../navigation"
import { moreExplainSubmenu } from "../explainRule"
import { cachedPreviewSource } from "../previewThumbnails"
import { knownTileShapes } from "../masonryLayout"
import { classifyQueueItem, useDoubleClickAction } from "../doubleClickAction"
import { usePackages } from "../queries"
import { useDownloadProgress } from "../queueEvents"
import {
  changeFolder,
  copyDownloadDetails,
  hasMeaningfulProgress,
  moveToFolder,
  queuePackageMenuItems,
  shownStage,
  sizeDetails,
  stageLabel,
  useItemActions,
  useQueueLook,
} from "../queueItems"
import { queueRenameTarget } from "../rename"
import { tileActions, type TileAction } from "../queueSources"
import { strings } from "../strings"
import type { TileRows } from "../tileRows"
import { ItemTile, ItemTiles, type TilePlace } from "./ItemTiles"
import { ImagesBadge } from "./ImagesBadge"
import { TileLabel } from "./MediaTiles"
import { MirrorsPill } from "./MirrorsPill"
import type { MenuItem } from "./Menu"
import { ProgressBar } from "./ProgressBar"
import type { RowOpening } from "./QueueRow"
import { StatusMessage } from "./StatusMessage"
import { SiteIcon } from "./SiteIcon"

const text = strings.tiles

interface QueueTilesProps {
  items: readonly QueueItem[]
  view: "masonry" | "gallery"
  /** The step of the size buttons (`TILE_WIDTHS`). */
  size: number
  /** The view's download whose row shows in the details panel. */
  rows: TileRows<RowOpening>
}

/**
 * Downloads as pictures (`ItemTiles`), in Masonry or Gallery: a run of them in the Downloads view, or a source's under
 * its heading. Each is its picture alone (its title when it has none), with where it stands in its corner (left out
 * where its status's heading says it) and a bar while it downloads; its title and status are its hover text. A
 * right-click (or the menu key) opens its actions, which its row shows as buttons in List; a click shows its row in
 * the details panel along the bottom of the view (`QueueView`), with everything a row has (its error, log, password
 * field), and a second click hides it. A double-click on a finished one opens its file. Gallery cuts them to squares
 * when they're all posts, else to 16:9.
 */
export function QueueTiles({ items, view, size, rows }: QueueTilesProps) {
  const [error, setError] = useState<ErrorDescription | null>(null)
  const galleryRatio = items.every((item) => item.video.post !== null) ? 1 : 16 / 9

  return (
    <div className="flex flex-col gap-2">
      {error && <StatusMessage tone="danger" {...error} />}
      <ItemTiles
        items={items}
        view={view}
        size={size}
        keyOf={(item) => item.id}
        galleryRatio={galleryRatio}
        shownId={rows.shown?.id ?? null}
        estimateHeight={(item, tileWidth) => {
          const thumbUrl = cachedPreviewSource(item.video.thumbnailUrl).url
          if (!thumbUrl) return 96
          const shape = knownTileShapes.get(thumbUrl) ?? (item.video.post !== null ? 4 / 5 : 16 / 9)
          return tileWidth / shape
        }}
        renderTile={(item, place) => (
          <QueueTile item={item} place={place} onShow={rows.show} onHide={rows.hide} onError={setError} />
        )}
      />
    </div>
  )
}

interface QueueTileProps {
  item: QueueItem
  place: TilePlace
  onShow: (id: number, opens: RowOpening) => void
  onHide: () => void
  onError: (error: ErrorDescription | null) => void
}

/** The icon in a picture's corner for where its download stands, and its color. */
const STATE_ICONS: Record<QueueState, { icon: LucideIcon; className: string }> = {
  running: { icon: Download, className: "text-accent" },
  waiting: { icon: Clock, className: "text-fg-secondary" },
  stopped: { icon: Pause, className: "text-fg-secondary" },
  failed: { icon: CircleAlert, className: "text-danger" },
  done: { icon: Check, className: "text-success" },
}

function QueueTile({ item, place, onShow, onHide, onError }: QueueTileProps) {
  const { data: packages } = usePackages()
  const progress = useDownloadProgress(item)
  const { act, removeWithUndo, actOnFile } = useItemActions(item, onError)
  const copyLink = useCopyLink()
  const { previewFile, previewImages, explainRule } = useAppActions()
  const doubleClick = useDoubleClickAction()
  const doubleClickKey = `queue-tile:${item.id}`
  const launchWarning = doubleClick.armedWarning(doubleClickKey)
  const { shown, labels } = place

  const { video, state } = item
  const hold = state === "waiting" ? item.hold : null
  // The check window saving the file shows as a download, with its progress.
  const savingInWindow = hold?.kind === "windowDownload"
  const stage = savingInWindow ? strings.queue.stages.downloading : stageLabel(item, progress)
  const look = useQueueLook()
  const status = joinDetails([shownStage(stage, item, look), ...sizeDetails(item, progress)])
  const error = state === "failed" && item.error ? describeDownloadError(item.error) : null
  const downloading = state === "running" || savingInWindow
  const pausedFraction =
    !downloading &&
    (state === "stopped" || state === "waiting") &&
    hasMeaningfulProgress(progress) &&
    progress.fraction !== null &&
    progress.fraction > 0
      ? progress.fraction
      : null
  const percent =
    downloading && progress?.fraction != null
      ? Math.round(progress.fraction * 100)
      : pausedFraction !== null
        ? Math.round(Math.min(Math.max(pausedFraction, 0), 1) * 100)
        : null
  const isPost = video.post !== null
  const shownState = downloading ? "running" : state
  const { icon: StateIcon, className: stateColor } = STATE_ICONS[shownState]
  // Grouped by status, the heading says where it stands, unless the check window downloads it while it waits.
  const showsState = !(look.byStatus && shownState === state)
  const cornerLabel = showsState || (percent !== null && labels !== "hidden")
  const opensFile = state === "done" && item.result !== null
  const gallery = videoGalleryInfo(video)
  const openGallery = gallery
    ? () =>
        previewImages({
          title: video.title,
          subtitle: joinDetails([video.uploader, video.siteName]),
          url: video.url,
          downloadId: opensFile ? item.result!.downloadId : null,
          fileExists: opensFile,
          images: gallery.images,
          fanboxUrl: gallery.fanboxOnDemand ? video.url : null,
          cacheOnDisk: !opensFile,
        })
    : undefined
  const origin = joinDetails([video.uploader, video.siteName])
  const hint = [
    video.title,
    origin,
    status,
    hold && describeHold(hold),
    error?.message,
    opensFile && text.openHint,
    text.hint,
  ]
    .filter(Boolean)
    .join("\n")

  const copyDetails = () => {
    if (!error) return
    onError(null)
    copyDownloadDetails(item.id, error).catch((caught: unknown) => onError(describeDownloadError(caught)))
  }
  const menuItem = (action: TileAction): MenuItem => {
    const queue = strings.queue
    switch (action) {
      case "stop":
        return { label: queue.pause, icon: Pause, onSelect: () => act(stopDownload) }
      case "tryNow":
        return { label: queue.tryNow, icon: RefreshCw, onSelect: () => act(tryDownloadNow) }
      case "openCheck":
        return { label: queue.openCheck, icon: ShieldCheck, onSelect: () => act(openCheckWindow) }
      case "openBrowser": {
        const browser = waitedBrowser(item) ?? ""
        return {
          label: strings.waitingForBrowser.openAction(browser),
          icon: Globe,
          onSelect: () => act(() => openBrowser(browser)),
        }
      }
      case "enterPassword":
        return { label: queue.enterPassword, icon: KeyRound, onSelect: () => onShow(item.id, "password") }
      case "resume":
        return { label: queue.resume, icon: Play, onSelect: () => act(resumeDownload) }
      case "retry":
        return { label: queue.retry, icon: RefreshCw, onSelect: () => act(retryDownload) }
      case "relink":
        return { label: queue.relink.menuLabel, icon: Link2, onSelect: () => look.onRelink?.(item) }
      case "previewImages":
        return { label: strings.imageGallery.previewImages, icon: Images, onSelect: () => openGallery?.() }
      case "preview":
        return {
          label: strings.filePreview.preview,
          icon: Eye,
          onSelect: () => {
            if (item.result) previewFile({ kind: "download", downloadId: item.result.downloadId, position: null })
          },
        }
      case "openFile":
        return { label: queue.openFile, icon: Play, onSelect: () => actOnFile(openDownload) }
      case "showInFolder":
        return { label: queue.showInFolder, icon: FolderOpen, onSelect: () => actOnFile(showDownloadInFolder) }
      case "showLog":
        return { label: queue.showLog, icon: FileText, onSelect: () => onShow(item.id, "log") }
      case "copyDetails":
        return { label: queue.copyDetails, icon: ClipboardCopy, onSelect: copyDetails }
      case "openLink":
        return { label: strings.openLink, icon: ExternalLink, onSelect: () => void openWebPage(video.url).catch((caught: unknown) => onError(describeDownloadError(caught))) }
      case "copyLink":
        return { label: strings.copyLink.label, icon: Link, onSelect: () => copyLink(video.url) }
      case "details":
        return shown
          ? { label: text.hideDetails, icon: PanelBottomClose, onSelect: onHide }
          : { label: text.showDetails, icon: PanelBottomOpen, onSelect: () => onShow(item.id, null) }
      case "rename": {
        const target = queueRenameTarget(item)
        return {
          label: target.kind === "file" ? strings.rename.renameFile : strings.rename.renameFolder,
          icon: Pencil,
          onSelect: () => look.onRename?.(item),
        }
      }
      case "downloadNext":
        return { label: queue.downloadNext, icon: ListStart, onSelect: () => act(downloadNext) }
      case "changeFolder":
        return { label: queue.changeFolder, icon: FolderInput, onSelect: () => act((id) => changeFolder(id, item)) }
      case "usualFolder":
        return { label: queue.usualFolder, icon: RotateCcw, onSelect: () => act((id) => moveToFolder(id, item, null)) }
      case "remove":
        return { label: queue.removeFinished, icon: X, onSelect: () => act(removeWithUndo) }
      case "cancel":
        return { label: queue.cancel, icon: Trash2, danger: true, onSelect: () => act(cancelDownload) }
    }
  }

  const thumbnail = cachedPreviewSource(video.thumbnailUrl)
  return (
    <ItemTile
      id={item.id}
      place={place}
      title={video.title}
      thumbnailUrl={thumbnail.url}
      fallbackThumbnailUrl={thumbnail.fallbackUrl}
      fallbackIcon={isPost ? Images : Film}
      siteIcon={<SiteIcon page={video.url} site={video.siteName} />}
      shape={isPost ? 4 / 5 : 16 / 9}
      hint={hint}
      ariaLabel={joinDetails([video.title, status])}
      dimmed={(state === "waiting" || state === "stopped") && !savingInWindow}
      failed={state === "failed"}
      warning={launchWarning}
      corner={
        cornerLabel && (
          <TileLabel>
            <span className="flex items-center gap-1">
              {showsState && <StateIcon size={12} className={stateColor} />}
              {percent !== null && labels !== "hidden" && `${percent}%`}
            </span>
          </TileLabel>
        )
      }
      bottomRight={
        (alternateMirrors(item.mirrors, video.url).length > 0 || openGallery) && (
          <>
            <MirrorsPill
              variant="tile"
              mirrors={item.mirrors}
              activeUrl={video.url}
              activeHostName={video.siteName}
              onSwitch={
                state !== "done" ? (url) => act((id) => switchQueueMirror(id, url).then(() => undefined)) : undefined
              }
            />
            {gallery && openGallery && <ImagesBadge variant="tile" count={gallery.count} onClick={openGallery} />}
          </>
        )
      }
      bottom={
        downloading ? (
          <ProgressBar value={progress?.fraction ?? undefined} label={stage} rounded="tile" />
        ) : pausedFraction !== null ? (
          <ProgressBar value={pausedFraction} label={stage} tone="muted" rounded="tile" />
        ) : undefined
      }
      menuLabel={text.menu(video.title)}
      menuItems={() => {
        const base = tileActions(item).map(menuItem)
        const pkgItems = queuePackageMenuItems(item, packages, look.onNewPackage, (action) => {
          onError(null)
          action().catch((caught: unknown) => onError(describeDownloadError(caught)))
        })
        const mirrorItems =
          state !== "done"
            ? switchMirrorMenuItems({
                mirrors: item.mirrors,
                activeUrl: video.url,
                activeHostName: video.siteName,
                onSwitch: (url) => act((id) => switchQueueMirror(id, url).then(() => undefined)),
              })
            : []
        const extra = [
          ...pkgItems,
          ...mirrorItems,
          moreExplainSubmenu(explainRule, { kind: "queue", id: item.id }),
        ]
        const tailIndex = base.length - 1
        return [...base.slice(0, tailIndex), ...extra, ...base.slice(tailIndex)]
      }}
      onToggle={() => (shown ? onHide() : onShow(item.id, null))}
      onOpen={
        opensFile && item.result
          ? () =>
              doubleClick.trigger({
                targetKey: doubleClickKey,
                classification: classifyQueueItem(item),
                onInApp: () =>
                  previewFile({ kind: "download", downloadId: item.result!.downloadId, position: null }),
                onSystem: () => actOnFile(openDownload),
                onFolder: () => actOnFile(showDownloadInFolder),
              })
          : undefined
      }
      onPreview={
        openGallery
          ? openGallery
          : opensFile && item.result
            ? () => previewFile({ kind: "download", downloadId: item.result!.downloadId, position: null })
            : undefined
      }
    />
  )
}
