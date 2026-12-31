import { useRef, useState } from "react"
import { Badge } from "@fuzen/ui/react"
import {
  ClipboardCopy,
  ExternalLink,
  Eye,
  FileText,
  FolderInput,
  FolderOpen,
  Globe,
  Images,
  KeyRound,
  Link,
  Link2,
  ListStart,
  PanelBottomClose,
  Pause,
  Pencil,
  Play,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react"
import {
  cancelDownload,
  downloadNext,
  enterArchivePassword,
  enterDownloadPassword,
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
  tryNextQueueMirror,
} from "../api"
import type { QueueItem } from "../bindings/QueueItem"
import { useCopyLink } from "../copyLink"
import { describeDownloadError, fixFor, type ErrorDescription } from "../errors"
import { formatContents, joinDetails } from "../format"
import { canTryNow, describeHold, holdEnd, useTimeLeft, waitedBrowser } from "../holds"
import { videoGalleryInfo } from "../multiImagePreview"
import { alternateMirrors, switchMirrorMenuItems } from "../mirrors"
import { useAppActions } from "../navigation"
import { explainRuleMenuItem, moreExplainSubmenu } from "../explainRule"
import { pickSummary } from "../postFiles"
import { cachedPreviewSource } from "../previewThumbnails"
import { classifyQueueItem, useDoubleClickAction } from "../doubleClickAction"
import { usePackages } from "../queries"
import { justFinished, useDownloadProgress } from "../queueEvents"
import {
  changeFolder,
  copyDownloadDetails,
  hasMeaningfulProgress,
  moveToFolder,
  onAControl,
  queuePackageMenuItems,
  shownStage,
  sizeDetails,
  stageLabel,
  useItemActions,
  useQueueLook,
} from "../queueItems"
import { queueRenameTarget } from "../rename"
import { formatClipBadge } from "../clipTrimmer"
import { canRelinkQueueItem, shouldSuggestRelink } from "../relink"
import { strings } from "../strings"
import { tileActions, type TileAction } from "../queueSources"
import { useContextMenu } from "../useContextMenu"
import { AlreadyDownloaded } from "./AlreadyDownloaded"
import { Button } from "./Button"
import { Card } from "./Card"
import { ContextMenu } from "./ContextMenu"
import { CopyDetailsButton } from "./CopyDetailsButton"
import { FailureFixes } from "./FailureFixes"
import { MirrorsPill } from "./MirrorsPill"
import { IconButton } from "./IconButton"
import { ImagesBadge } from "./ImagesBadge"
import { LogPanel } from "./LogPanel"
import { Menu, type MenuItem } from "./Menu"
import { PasswordForm } from "./PasswordForm"
import { ProgressBar } from "./ProgressBar"
import { StatusMessage } from "./StatusMessage"
import { WaitingForBrowser } from "./WaitingForBrowser"
import { Thumbnail } from "./Thumbnail"
import { classes } from "./styles"
import { SiteThumbnail } from "./SiteThumbnail"

/** What a download's row opens with, when it's shown for a picture in the Queue's Masonry or Gallery: its log, or the
 * field for its password. */
export type RowOpening = "log" | "password" | null

interface QueueRowProps {
  item: QueueItem
  opens?: RowOpening
  /** Shown for a picture: hides the row again, with a button of its own. */
  onHide?: () => void
  logOpen?: boolean
  onToggleLog?: () => void
  enteringPassword?: boolean
  onEnteringPasswordChange?: (entering: boolean) => void
}

/** A download in the Downloads view: its picture, title, what it's doing (left out where its status's heading says it)
 * and its actions. A double-click on a finished one opens its file, as Open File does. */
export function QueueRow({
  item,
  opens = null,
  onHide,
  logOpen,
  onToggleLog,
  enteringPassword,
  onEnteringPasswordChange,
}: QueueRowProps) {
  const progress = useDownloadProgress(item)
  const [actionError, setActionError] = useState<ErrorDescription | null>(null)
  const [localShowsLog, setLocalShowsLog] = useState(opens === "log")
  const showsLog = logOpen ?? localShowsLog
  const toggleShownLog = onToggleLog ?? (() => setLocalShowsLog((shown) => !shown))
  const hold = item.state === "waiting" ? item.hold : null
  // The check window saving the file shows as a download, with its progress.
  const savingInWindow = hold?.kind === "windowDownload"
  const stage = savingInWindow ? strings.queue.stages.downloading : stageLabel(item, progress)
  const holdTimeLeft = useTimeLeft(hold ? holdEnd(hold) : null)
  // Enter Password shows the field; it's sent once, then the download runs with it.
  const [localEntersPassword, setLocalEntersPassword] = useState(opens === "password")
  const entersPassword = enteringPassword ?? localEntersPassword
  const setEntersPassword = onEnteringPasswordChange ?? setLocalEntersPassword
  const [sendingPassword, setSendingPassword] = useState(false)
  const { data: packages } = usePackages()
  const { act, removeWithUndo, actOnFile } = useItemActions(item, setActionError)
  const opensFile = item.state === "done" && item.result !== null
  const look = useQueueLook()
  const copyLink = useCopyLink()
  const menu = useContextMenu()
  const { previewFile, previewImages, explainRule } = useAppActions()
  const rowRef = useRef<HTMLDivElement>(null)
  const doubleClick = useDoubleClickAction(rowRef)
  const doubleClickKey = `queue:${item.id}`
  const launchWarning = doubleClick.armedWarning(doubleClickKey)
  const gallery = videoGalleryInfo(item.video)
  const openBuiltInPreview = () => {
    if (!item.result) return
    previewFile({ kind: "download", downloadId: item.result.downloadId, position: null })
  }
  const openGallery = gallery
    ? () =>
        previewImages({
          title: item.video.title,
          subtitle: joinDetails([item.video.uploader, item.video.siteName]),
          url: item.video.url,
          downloadId: opensFile ? item.result!.downloadId : null,
          fileExists: opensFile,
          images: gallery.images,
          fanboxUrl: gallery.fanboxOnDemand ? item.video.url : null,
          cacheOnDisk: !opensFile,
        })
    : undefined

  const copyDetails = () => {
    if (!item.error) return
    setActionError(null)
    copyDownloadDetails(item.id, describeDownloadError(item.error)).catch((caught: unknown) =>
      setActionError(describeDownloadError(caught)),
    )
  }

  const menuItem = (action: Exclude<TileAction, "details">): MenuItem => {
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
        return { label: queue.enterPassword, icon: KeyRound, onSelect: () => setEntersPassword(true) }
      case "resume":
        return {
          label: item.previousDownload ? queue.downloadAgain : queue.resume,
          icon: Play,
          onSelect: () => act(resumeDownload),
        }
      case "retry":
        return { label: queue.retry, icon: RefreshCw, onSelect: () => act(retryDownload) }
      case "relink":
        return { label: queue.relink.menuLabel, icon: Link2, onSelect: () => look.onRelink?.(item) }
      case "previewImages":
        return { label: strings.imageGallery.previewImages, icon: Images, onSelect: () => openGallery?.() }
      case "preview":
        return { label: strings.filePreview.preview, icon: Eye, onSelect: openBuiltInPreview }
      case "openFile":
        return { label: queue.openFile, icon: Play, onSelect: () => actOnFile(openDownload) }
      case "showInFolder":
        return { label: queue.showInFolder, icon: FolderOpen, onSelect: () => actOnFile(showDownloadInFolder) }
      case "showLog":
        return {
          label: showsLog ? queue.hideLog : queue.showLog,
          icon: FileText,
          onSelect: toggleShownLog,
        }
      case "copyDetails":
        return { label: queue.copyDetails, icon: ClipboardCopy, onSelect: copyDetails }
      case "openLink":
        return {
          label: strings.openLink,
          icon: ExternalLink,
          onSelect: () => {
            setActionError(null)
            openWebPage(item.video.url).catch((caught: unknown) => setActionError(describeDownloadError(caught)))
          },
        }
      case "copyLink":
        return { label: strings.copyLink.label, icon: Link, onSelect: () => copyLink(item.video.url) }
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

  const thumbnail = cachedPreviewSource(item.video.thumbnailUrl)

  const canSpacePreview = opensFile || Boolean(openGallery)

  return (
    <Card
      ref={rowRef}
      data-item={item.id}
      // A click focuses it, for F2, though Tab goes past it.
      tabIndex={canSpacePreview ? 0 : -1}
      // A download that just finished flashes green as it's drawn, in Downloading or again under Done.
      className={classes(
        "relative flex items-start gap-3 p-3",
        canSpacePreview ? "focus-visible:outline-2 focus-visible:outline-accent" : "outline-none",
        justFinished(item.id) && "motion-safe:animate-finished",
      )}
      onContextMenu={menu.onContextMenu}
      onBlur={doubleClick.onBlurDisarm(doubleClickKey)}
      onKeyDown={(event) => {
        if (canSpacePreview && event.key === " " && !event.altKey && !event.ctrlKey && !event.metaKey && !onAControl(event.target)) {
          event.preventDefault()
          if (openGallery) openGallery()
          else openBuiltInPreview()
          return
        }
        menu.openFromKey(event)
      }}
      onAuxClick={(event) => {
        if (opensFile && event.button === 1 && !onAControl(event.target)) {
          event.preventDefault()
          openBuiltInPreview()
        }
      }}
      onDoubleClick={(event) => {
        if (!opensFile || onAControl(event.target)) return
        doubleClick.trigger({
          targetKey: doubleClickKey,
          classification: classifyQueueItem(item),
          onInApp: openBuiltInPreview,
          onSystem: () => actOnFile(openDownload),
          onFolder: () => actOnFile(showDownloadInFolder),
        })
      }}
      // Its double-click opens the file rather than selecting a word of its title, and middle-click previews without autoscroll.
      onMouseDown={(event) => {
        if (opensFile && (event.detail > 1 || event.button === 1) && !onAControl(event.target)) event.preventDefault()
      }}
    >
      {item.video.thumbnailUrl ? (
        <Thumbnail
          key={item.video.thumbnailUrl}
          url={thumbnail.url}
          fallbackUrl={thumbnail.fallbackUrl}
          className="w-24"
        />
      ) : (
        <SiteThumbnail page={item.video.url} site={item.video.siteName} className="w-24" />
      )}
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <div className="flex min-w-0 items-center gap-2">
          <p className="min-w-0 truncate font-medium" data-tooltip={item.video.title}>
            {item.video.title}
          </p>
          {waitedBrowser(item) !== null && (
            <Badge tone="warning">{strings.waitingForBrowser.badge(waitedBrowser(item) ?? "")}</Badge>
          )}
        </div>
        <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
          <p className="min-w-0 truncate text-xs text-fg-secondary tabular-nums">
            {joinDetails([
              item.preset?.name ?? pickSummary(item.video) ?? formatContents(item.video),
              item.clipRange ? formatClipBadge(item.clipRange, item.exactCut) : null,
              shownStage(stage, item, look),
              ...sizeDetails(item, progress),
            ])}
          </p>
          <MirrorsPill
            mirrors={item.mirrors}
            activeUrl={item.video.url}
            activeHostName={item.video.siteName}
            onSwitch={
              item.state !== "done"
                ? (url) => act((id) => switchQueueMirror(id, url).then(() => undefined))
                : undefined
            }
          />
        </div>
        {hold?.kind === "browserClosed" && <WaitingForBrowser browser={hold.browser} waits="download" />}
        {hold && hold.kind !== "browserClosed" && (
          <StatusMessage tone="neutral" message={describeHold(hold)} detail={holdTimeLeft ?? undefined}>
            {hold.kind === "browserCheck" && (
              <Button size="sm" onClick={() => act(openCheckWindow)}>
                {strings.queue.openCheck}
              </Button>
            )}
            {hold.kind === "needsPassword" &&
              (entersPassword ? (
                <PasswordForm
                  size="sm"
                  busy={sendingPassword}
                  onUnlock={(password) => {
                    setSendingPassword(true)
                    act((id) =>
                      enterDownloadPassword(id, password).finally(() => {
                        setSendingPassword(false)
                        setEntersPassword(false)
                      }),
                    )
                  }}
                />
              ) : (
                <Button size="sm" onClick={() => setEntersPassword(true)}>
                  {strings.queue.enterPassword}
                </Button>
              ))}
          </StatusMessage>
        )}
        {item.state === "failed" && item.error && (
          <StatusMessage tone="danger" {...describeDownloadError(item.error)}>
            {(fixFor(item.error) ||
              alternateMirrors(item.mirrors, item.video.url).length > 0 ||
              shouldSuggestRelink(item)) && (
              <FailureFixes
                error={item.error}
                link={item.video.url}
                mirrors={item.mirrors}
                activeUrl={item.video.url}
                activeHostName={item.video.siteName}
                onRelink={shouldSuggestRelink(item) ? () => look.onRelink?.(item) : undefined}
                onTryAnotherMirror={() => act((id) => tryNextQueueMirror(id).then(() => undefined))}
                onSwitchMirror={(url) => act((id) => switchQueueMirror(id, url).then(() => undefined))}
                // Unpacking again, or downloading once Pixiv's or Fanbox's sign-in window is done.
                onRetry={
                  item.error.kind === "unpack" || ["pixivSignIn", "fanboxSignIn"].includes(fixFor(item.error) ?? "")
                    ? () => act(retryDownload)
                    : undefined
                }
                onSignInDone={() => act(retryDownload)}
                // An archive's password, once entered, retries at once: it only unpacks.
                onArchivePassword={(password) => act((id) => enterArchivePassword(id, password))}
              />
            )}
          </StatusMessage>
        )}
        {item.state === "stopped" && item.previousDownload && (
          <AlreadyDownloaded download={item.previousDownload} />
        )}
        {launchWarning && <StatusMessage tone="warning" message={launchWarning} />}
        {actionError && <StatusMessage tone="danger" {...actionError} />}
        {showsLog && item.state !== "waiting" && <LogPanel downloadId={item.id} live={item.state === "running"} />}
      </div>
      <div className="flex shrink-0 flex-wrap items-start justify-end gap-1">
        {gallery && openGallery && <ImagesBadge variant="row" count={gallery.count} onClick={openGallery} />}
        {(item.state === "running" || item.state === "waiting") && (
          <IconButton
            label={strings.queue.pause}
            icon={Pause}
            variant="secondary"
            onClick={() => act(stopDownload)}
          />
        )}
        {canTryNow(hold) && (
          <IconButton label={strings.queue.tryNow} icon={RefreshCw} onClick={() => act(tryDownloadNow)} />
        )}
        {item.state === "stopped" && (
          <IconButton
            label={item.previousDownload ? strings.queue.downloadAgain : strings.queue.resume}
            icon={Play}
            variant="secondary"
            onClick={() => act(resumeDownload)}
          />
        )}
        {item.state === "failed" && (
          <IconButton
            label={strings.queue.retry}
            icon={RefreshCw}
            variant="secondary"
            onClick={() => act(retryDownload)}
          />
        )}
        {item.state === "done" && (
          <>
            <IconButton
              label={strings.filePreview.preview}
              icon={Eye}
              variant="secondary"
              onClick={openBuiltInPreview}
            />
            <IconButton
              label={strings.queue.openFile}
              icon={Play}
              variant="secondary"
              onClick={() => actOnFile(openDownload)}
            />
            <IconButton
              label={strings.queue.showInFolder}
              icon={FolderOpen}
              onClick={() => actOnFile(showDownloadInFolder)}
            />
          </>
        )}
        {item.state !== "waiting" && (
          <IconButton
            label={showsLog ? strings.queue.hideLog : strings.queue.showLog}
            icon={FileText}
            aria-expanded={showsLog}
            onClick={toggleShownLog}
          />
        )}
        {item.state === "failed" && item.error && (
          <CopyDetailsButton id={item.id} error={describeDownloadError(item.error)} onError={setActionError} />
        )}
        <IconButton label={strings.copyLink.label} icon={Link} onClick={() => copyLink(item.video.url)} />
        {item.state === "done" ? (
          <IconButton label={strings.queue.removeFinished} icon={X} onClick={() => act(removeWithUndo)} />
        ) : (
          <IconButton label={strings.queue.cancel} icon={Trash2} onClick={() => act(cancelDownload)} />
        )}
        <Menu
          label={strings.queue.moreActions}
          items={[
            ...(item.state === "waiting" ? [{ label: strings.queue.downloadNext, onSelect: () => act(downloadNext) }] : []),
            ...(canRelinkQueueItem(item)
              ? [{ label: strings.queue.relink.menuLabel, onSelect: () => look.onRelink?.(item) }]
              : []),
            ...(item.state === "waiting" || item.state === "stopped" || item.state === "failed"
              ? [
                  { label: strings.queue.changeFolder, onSelect: () => act((id) => changeFolder(id, item)) },
                  ...(item.folderChosen
                    ? [{ label: strings.queue.usualFolder, onSelect: () => act((id) => moveToFolder(id, item, null)) }]
                    : []),
                ]
              : []),
            explainRuleMenuItem(explainRule, { kind: "queue", id: item.id }),
          ]}
        />
        {onHide && <IconButton label={strings.tiles.hideDetails} icon={PanelBottomClose} onClick={onHide} />}
      </div>
      {item.state === "running" || savingInWindow ? (
        <ProgressBar value={progress?.fraction ?? undefined} label={stage} />
      ) : (
        (item.state === "stopped" || item.state === "waiting") &&
        hasMeaningfulProgress(progress) &&
        progress.fraction !== null &&
        progress.fraction > 0 && (
          <ProgressBar value={progress.fraction} label={stage} tone="muted" />
        )
      )}
      {menu.at && (
        <ContextMenu
          label={strings.tiles.menu(item.video.title)}
          items={(() => {
            const base = tileActions(item)
              .filter((action): action is Exclude<TileAction, "details"> => action !== "details")
              .map(menuItem)
            const pkgItems = queuePackageMenuItems(item, packages, look.onNewPackage, (action) => {
              setActionError(null)
              action().catch((caught: unknown) => setActionError(describeDownloadError(caught)))
            })
            const mirrorItems =
              item.state !== "done"
                ? switchMirrorMenuItems({
                    mirrors: item.mirrors,
                    activeUrl: item.video.url,
                    activeHostName: item.video.siteName,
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
          })()}
          at={menu.at}
          onClose={menu.close}
        />
      )}
    </Card>
  )
}
