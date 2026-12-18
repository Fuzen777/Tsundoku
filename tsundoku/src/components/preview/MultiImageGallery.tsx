import { useEffect, useRef, useState, type ReactNode, type WheelEvent } from "react"
import { createPortal } from "react-dom"
import { useQuery } from "@tanstack/react-query"
import {
  ChevronLeft,
  ChevronRight,
  ExternalLink,
  FolderOpen,
  Image,
  Images,
  LayoutGrid,
  Loader2,
  Maximize2,
  Minus,
  Play,
  Plus,
  Scan,
  X,
} from "lucide-react"
import {
  fetchFanboxPostImages,
  getDownloadPreviewImages,
  openDownloadFile,
  openWebPage,
  queryKeys,
  showDownloadFileInFolder,
} from "../../api"
import type { PostPreviewImage } from "../../bindings/PostPreviewImage"
import { describeFilePreviewError, describePreviewError } from "../../errors"
import { stepImageZoom, type ImageZoom } from "../../filePreview"
import {
  galleryImageSource,
  shouldDismissGalleryOnKey,
  shouldDismissOnBackdropClick,
  stepGalleryIndex,
  type MultiImageRequest,
} from "../../multiImagePreview"
import { useImageSource } from "../../previewThumbnails"
import { isTextEntry } from "../../shortcuts"
import { strings } from "../../strings"
import { IconButton } from "../IconButton"
import { StatusMessage } from "../StatusMessage"
import { classes } from "../styles"
import { ImagePreview } from "./ImagePreview"

function requestKey(request: MultiImageRequest): string {
  return [
    request.downloadId ?? "n",
    request.fanboxUrl ?? "n",
    request.url ?? "n",
    request.title,
    request.initialIndex ?? 0,
  ].join("|")
}

interface MultiImageGalleryProps {
  request: MultiImageRequest
  onClose: () => void
}

type GalleryViewMode = "single" | "grid"

/**
 * Borderless floating overlay browsing a multi-image post (`TSUN-009`), supporting remote/cached URLs, on-demand
 * Fanbox `post.info` fetching, and local downloaded History/Downloads files with a Contact Sheet grid toggle and
 * click-outside-to-close over a translucent scrim.
 */
export function MultiImageGallery({ request, onClose }: MultiImageGalleryProps) {
  return <MultiImageSession key={requestKey(request)} request={request} onClose={onClose} />
}

function MultiImageSession({ request, onClose }: MultiImageGalleryProps) {
  const [index, setIndex] = useState(request.initialIndex ?? 0)
  const [zoom, setZoom] = useState<ImageZoom>("fit")
  const [viewMode, setViewMode] = useState<GalleryViewMode>("single")
  const [actionError, setActionError] = useState<string | null>(null)
  const dialogRef = useRef<HTMLDivElement>(null)
  const lastWheelAt = useRef(0)

  const fanboxUrl = request.fanboxUrl ?? null
  const fanboxQuery = useQuery({
    queryKey: fanboxUrl ? queryKeys.fanboxPostImages(fanboxUrl) : ["fanbox-post-images", "none"],
    queryFn: () => fetchFanboxPostImages(fanboxUrl!),
    enabled: Boolean(fanboxUrl),
    staleTime: Infinity,
    retry: false,
  })

  const downloadId = request.downloadId ?? null
  const fetchLocal = downloadId !== null && request.fileExists !== false
  const localQuery = useQuery({
    queryKey: downloadId !== null ? queryKeys.downloadPreviewImages(downloadId) : ["download-preview-images", "none"],
    queryFn: () => getDownloadPreviewImages(downloadId!),
    enabled: fetchLocal,
    staleTime: 30_000,
    retry: false,
  })

  const loading = (Boolean(fanboxUrl) && fanboxQuery.isLoading) || (fetchLocal && localQuery.isLoading)
  const loadError = fanboxUrl ? fanboxQuery.error : fetchLocal ? localQuery.error : null

  const images: readonly PostPreviewImage[] = (() => {
    if (fanboxUrl) return fanboxQuery.data ?? []
    if (fetchLocal && localQuery.data && localQuery.data.length > 0) return localQuery.data
    return request.images ?? []
  })()

  const activeIndex = images.length > 0 ? Math.min(Math.max(index, 0), images.length - 1) : 0
  const current = images[activeIndex] ?? null
  const cacheOnDisk = Boolean(request.cacheOnDisk)
  const currentSource = current ? galleryImageSource(current, cacheOnDisk) : { url: null, fallbackUrl: null }
  const resolvedCurrent = useImageSource(currentSource.url, currentSource.fallbackUrl)
  const hasPrev = activeIndex > 0
  const hasNext = activeIndex < images.length - 1

  const stepTo = (nextIndex: number) => {
    setZoom("fit")
    setActionError(null)
    setIndex(stepGalleryIndex(nextIndex, 0, images.length))
  }

  useEffect(() => {
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null
    dialogRef.current?.focus({ preventScroll: true })
    return () => {
      if (previous?.isConnected) previous.focus({ preventScroll: true })
    }
  }, [])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return
      const active = document.activeElement
      const editable = isTextEntry(active)
      if (shouldDismissGalleryOnKey(event.key, active, editable)) {
        event.preventDefault()
        onClose()
        return
      }
      if (editable || viewMode !== "single" || images.length <= 1) return
      if (event.key === "ArrowLeft" && activeIndex > 0) {
        event.preventDefault()
        setZoom("fit")
        setActionError(null)
        setIndex((prev) => stepGalleryIndex(prev, -1, images.length))
      } else if (event.key === "ArrowRight" && activeIndex < images.length - 1) {
        event.preventDefault()
        setZoom("fit")
        setActionError(null)
        setIndex((prev) => stepGalleryIndex(prev, 1, images.length))
      }
    }
    window.addEventListener("keydown", onKeyDown, true)
    return () => window.removeEventListener("keydown", onKeyDown, true)
  }, [activeIndex, images.length, onClose, viewMode])

  const handleWheel = (event: WheelEvent<HTMLDivElement>) => {
    if (viewMode !== "single" || zoom !== "fit" || images.length <= 1) return
    if (Math.abs(event.deltaY) < 12) return
    const now = performance.now()
    if (now - lastWheelAt.current < 120) return
    lastWheelAt.current = now
    if (event.deltaY > 0 && hasNext) {
      stepTo(activeIndex + 1)
    } else if (event.deltaY < 0 && hasPrev) {
      stepTo(activeIndex - 1)
    }
  }

  const runAction = (action: () => Promise<void>) => {
    setActionError(null)
    action().catch((caught: unknown) => {
      setActionError(caught instanceof Error ? caught.message : strings.errors.unexpected)
    })
  }

  const toggleViewMode = () => {
    setZoom("fit")
    setActionError(null)
    setViewMode((mode) => (mode === "single" ? "grid" : "single"))
  }

  const pillText = strings.filePreview
  const galleryText = strings.imageGallery
  const showSingleImageControls = viewMode === "single" && Boolean(current && resolvedCurrent.source)

  return createPortal(
    <div
      ref={dialogRef}
      role="dialog"
      aria-modal="true"
      aria-label={request.title}
      tabIndex={-1}
      className="fixed inset-x-0 top-14 bottom-0 z-[45] flex items-center justify-center bg-scrim outline-none backdrop-blur-[2px]"
    >
      {/* Floating minimal top-right pill */}
      <div className="pointer-events-auto absolute top-3 right-3 z-20 flex items-center gap-1 rounded-full border border-line-strong bg-bg/85 px-2.5 py-1 text-fg shadow-lg backdrop-blur-md">
        {images.length > 0 && (
          <span className="px-1.5 text-xs font-medium text-fg-secondary tabular-nums">
            {viewMode === "grid"
              ? galleryText.gridCount(images.length)
              : pillText.counter(activeIndex + 1, images.length)}
          </span>
        )}
        {showSingleImageControls && (
          <>
            {zoom !== "fit" && (
              <>
                <IconButton label={pillText.zoomOut} icon={Minus} onClick={() => setZoom(stepImageZoom(zoom, -1))} />
                <span className="min-w-10 text-center text-xs text-fg-secondary tabular-nums">
                  {`${Math.round(zoom * 100)}%`}
                </span>
                <IconButton label={pillText.zoomIn} icon={Plus} onClick={() => setZoom(stepImageZoom(zoom, 1))} />
              </>
            )}
            <IconButton
              label={zoom === "fit" ? pillText.actualSize : pillText.fitToScreen}
              icon={zoom === "fit" ? Maximize2 : Scan}
              onClick={() => setZoom(zoom === "fit" ? 1 : "fit")}
            />
          </>
        )}
        {images.length > 1 && (
          <IconButton
            label={viewMode === "grid" ? galleryText.singleView : galleryText.allImagesGrid}
            icon={viewMode === "grid" ? Image : LayoutGrid}
            aria-pressed={viewMode === "grid"}
            onClick={toggleViewMode}
          />
        )}
        {viewMode === "single" &&
          current?.localToken &&
          downloadId !== null &&
          current.position !== undefined &&
          current.position !== null && (
            <>
              <IconButton
                label={pillText.openInDefaultApp}
                icon={Play}
                onClick={() => runAction(() => openDownloadFile(downloadId, current.position!))}
              />
              <IconButton
                label={pillText.showInFolder}
                icon={FolderOpen}
                onClick={() => runAction(() => showDownloadFileInFolder(downloadId, current.position!))}
              />
            </>
          )}
        {request.url && (
          <IconButton
            label={strings.openLink}
            icon={ExternalLink}
            onClick={() => runAction(() => openWebPage(request.url!))}
          />
        )}
        <span className="mx-0.5 h-4 w-px bg-line" aria-hidden />
        <IconButton label={pillText.close} icon={X} onClick={onClose} />
      </div>

      {actionError && (
        <div className="pointer-events-auto absolute top-14 right-3 z-20 max-w-sm">
          <StatusMessage tone="danger" message={actionError} />
        </div>
      )}

      {loading ? (
        <DismissableStage onDismiss={onClose} className="flex size-full items-center justify-center p-6">
          <div className="flex flex-col items-center gap-3 rounded-lg border border-line-strong bg-bg/90 px-6 py-5 text-fg-secondary shadow-lg backdrop-blur-md">
            <Loader2 size={28} className="animate-spin text-accent" />
            <p className="text-sm">{galleryText.loading}</p>
          </div>
        </DismissableStage>
      ) : loadError && images.length === 0 ? (
        <DismissableStage onDismiss={onClose} className="flex size-full items-center justify-center p-6">
          <div className="flex max-w-md flex-col items-center gap-3 rounded-lg border border-line-strong bg-bg/90 p-5 text-center shadow-lg backdrop-blur-md">
            <StatusMessage
              tone="danger"
              {...(fanboxUrl ? describePreviewError(loadError) : describeFilePreviewError(loadError))}
            />
          </div>
        </DismissableStage>
      ) : images.length === 0 ? (
        <DismissableStage onDismiss={onClose} className="flex size-full items-center justify-center p-6">
          <div className="flex flex-col items-center gap-2 rounded-lg border border-line-strong bg-bg/90 px-6 py-5 text-fg-muted shadow-lg backdrop-blur-md">
            <Images size={28} />
            <p className="text-sm">{galleryText.noImages}</p>
          </div>
        </DismissableStage>
      ) : viewMode === "grid" ? (
        <DismissableStage
          onDismiss={onClose}
          className="flex size-full items-start justify-center overflow-y-auto px-8 pt-16 pb-8"
        >
          <div className="my-auto grid w-full max-w-5xl grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-3">
            {images.map((image, idx) => (
              <ContactSheetTile
                key={`${idx}:${image.localToken ?? image.remoteUrl ?? image.name ?? ""}`}
                image={image}
                index={idx}
                total={images.length}
                active={idx === activeIndex}
                cacheOnDisk={cacheOnDisk}
                onSelect={() => {
                  stepTo(idx)
                  setViewMode("single")
                }}
              />
            ))}
          </div>
        </DismissableStage>
      ) : (
        <>
          <div className="relative flex size-full items-center justify-center overflow-hidden" onWheel={handleWheel}>
            {hasPrev && (
              <div className="pointer-events-none absolute inset-y-0 left-4 z-10 flex items-center">
                <IconButton
                  label={pillText.previous}
                  icon={ChevronLeft}
                  variant="secondary"
                  className="pointer-events-auto rounded-full border border-line-strong bg-bg/80 shadow-lg backdrop-blur-md hover:bg-bg"
                  onClick={() => stepTo(activeIndex - 1)}
                />
              </div>
            )}
            {current && resolvedCurrent.source ? (
              <ImagePreview
                key={resolvedCurrent.source}
                url={resolvedCurrent.source}
                fileName={current.name ?? galleryText.imageLabel(activeIndex + 1, images.length)}
                zoom={zoom}
                onZoomChange={setZoom}
                onError={resolvedCurrent.advance}
                onBackdropClick={onClose}
                paddingClassName={images.length > 1 ? "px-16 pt-14 pb-24" : "p-14"}
              />
            ) : (
              <DismissableStage onDismiss={onClose} className="flex size-full items-center justify-center p-6">
                <div className="flex flex-col items-center gap-2 rounded-lg border border-line-strong bg-bg/90 px-6 py-5 text-fg-muted shadow-lg backdrop-blur-md">
                  <Images size={28} />
                  <p className="text-sm">{galleryText.noImages}</p>
                </div>
              </DismissableStage>
            )}
            {hasNext && (
              <div className="pointer-events-none absolute inset-y-0 right-4 z-10 flex items-center">
                <IconButton
                  label={pillText.next}
                  icon={ChevronRight}
                  variant="secondary"
                  className="pointer-events-auto rounded-full border border-line-strong bg-bg/80 shadow-lg backdrop-blur-md hover:bg-bg"
                  onClick={() => stepTo(activeIndex + 1)}
                />
              </div>
            )}
          </div>

          {images.length > 1 && (
            <div className="pointer-events-none absolute inset-x-4 bottom-4 z-20 flex justify-center">
              <ThumbnailStrip
                images={images}
                activeIndex={activeIndex}
                cacheOnDisk={cacheOnDisk}
                onSelect={stepTo}
              />
            </div>
          )}
        </>
      )}
    </div>,
    document.body,
  )
}

function DismissableStage({
  onDismiss,
  className,
  children,
}: {
  onDismiss: () => void
  className: string
  children: ReactNode
}) {
  const pointerDownOnBackdrop = useRef(false)
  return (
    <div
      className={className}
      onPointerDown={(event) => {
        pointerDownOnBackdrop.current = event.target === event.currentTarget
      }}
      onClick={(event) => {
        const dismiss = shouldDismissOnBackdropClick(
          pointerDownOnBackdrop.current,
          event.target === event.currentTarget,
          false,
        )
        pointerDownOnBackdrop.current = false
        if (dismiss) onDismiss()
      }}
    >
      {children}
    </div>
  )
}

function ContactSheetTile({
  image,
  index,
  total,
  active,
  cacheOnDisk,
  onSelect,
}: {
  image: PostPreviewImage
  index: number
  total: number
  active: boolean
  cacheOnDisk: boolean
  onSelect: () => void
}) {
  const src = galleryImageSource(image, cacheOnDisk)
  const { source, advance } = useImageSource(src.url, src.fallbackUrl)
  const label = strings.imageGallery.imageLabel(index + 1, total)

  return (
    <button
      type="button"
      aria-label={label}
      data-tooltip={image.name ?? label}
      onClick={onSelect}
      className={classes(
        "group relative aspect-square overflow-hidden rounded-lg border border-line-strong bg-bg/85 shadow-md transition-transform hover:scale-[1.01] focus-visible:outline-2 focus-visible:outline-accent",
        active && "ring-2 ring-accent",
      )}
    >
      {source ? (
        <img
          src={source}
          alt=""
          loading="lazy"
          draggable={false}
          referrerPolicy="no-referrer"
          className="size-full object-cover"
          onError={advance}
        />
      ) : (
        <span className="flex size-full items-center justify-center text-fg-muted">
          <Images size={20} />
        </span>
      )}
      <span className="absolute bottom-1.5 left-1.5 rounded bg-bg/85 px-1.5 py-0.5 text-xs font-medium text-fg tabular-nums">
        {index + 1}
      </span>
      {image.video && (
        <span className="absolute right-1.5 bottom-1.5 rounded bg-bg/85 p-1 text-fg">
          <Play size={11} fill="currentColor" aria-hidden />
        </span>
      )}
    </button>
  )
}

function ThumbnailStrip({
  images,
  activeIndex,
  cacheOnDisk,
  onSelect,
}: {
  images: readonly PostPreviewImage[]
  activeIndex: number
  cacheOnDisk: boolean
  onSelect: (index: number) => void
}) {
  const stripRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    const container = stripRef.current
    if (!container) return
    const item = container.children[activeIndex]
    if (!(item instanceof HTMLElement)) return
    const targetLeft = item.offsetLeft - container.clientWidth / 2 + item.offsetWidth / 2
    container.scrollTo({ left: Math.max(0, targetLeft), behavior: "smooth" })
  }, [activeIndex])

  return (
    <div
      ref={stripRef}
      className="pointer-events-auto flex max-w-full items-center gap-1.5 overflow-x-auto rounded-xl border border-line-strong bg-bg/85 p-2 shadow-lg backdrop-blur-md"
    >
      {images.map((image, idx) => (
        <GalleryThumb
          key={`${idx}:${image.localToken ?? image.remoteUrl ?? image.name ?? ""}`}
          image={image}
          index={idx}
          total={images.length}
          active={idx === activeIndex}
          cacheOnDisk={cacheOnDisk}
          onSelect={() => onSelect(idx)}
        />
      ))}
    </div>
  )
}

function GalleryThumb({
  image,
  index,
  total,
  active,
  cacheOnDisk,
  onSelect,
}: {
  image: PostPreviewImage
  index: number
  total: number
  active: boolean
  cacheOnDisk: boolean
  onSelect: () => void
}) {
  const src = galleryImageSource(image, cacheOnDisk)
  const { source, advance } = useImageSource(src.url, src.fallbackUrl)
  const label = strings.imageGallery.imageLabel(index + 1, total)

  return (
    <button
      type="button"
      aria-label={label}
      aria-pressed={active}
      data-tooltip={image.name ?? label}
      onClick={onSelect}
      className={classes(
        "relative size-12 shrink-0 overflow-hidden rounded-md bg-input transition-opacity focus-visible:outline-2 focus-visible:outline-accent",
        active ? "ring-2 ring-accent" : "opacity-65 hover:opacity-100",
      )}
    >
      {source ? (
        <img
          src={source}
          alt=""
          loading="lazy"
          draggable={false}
          referrerPolicy="no-referrer"
          className="size-full object-cover"
          onError={advance}
        />
      ) : (
        <span className="flex size-full items-center justify-center text-fg-muted">
          <Images size={16} />
        </span>
      )}
      {image.video && (
        <span className="absolute right-0.5 bottom-0.5 rounded bg-bg/85 p-0.5 text-fg">
          <Play size={10} fill="currentColor" aria-hidden />
        </span>
      )}
    </button>
  )
}
