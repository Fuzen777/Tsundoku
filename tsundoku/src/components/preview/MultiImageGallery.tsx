import { useEffect, useRef, useState, type WheelEvent } from "react"
import { useQuery } from "@tanstack/react-query"
import { ExternalLink, FolderOpen, Images, Loader2, Play } from "lucide-react"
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
import type { ImageZoom } from "../../filePreview"
import { galleryImageSource, type MultiImageRequest } from "../../multiImagePreview"
import { useImageSource } from "../../previewThumbnails"
import { strings } from "../../strings"
import { IconButton } from "../IconButton"
import { Lightbox } from "../Lightbox"
import { StatusMessage } from "../StatusMessage"
import { classes } from "../styles"
import { ImagePreview, ImagePreviewToolbar } from "./ImagePreview"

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

/**
 * Full-window lightbox gallery browsing a multi-image post (`TSUN-009`), supporting remote/cached URLs, on-demand
 * Fanbox `post.info` fetching, and local downloaded History/Downloads files inside the shared `Lightbox` shell.
 */
export function MultiImageGallery({ request, onClose }: MultiImageGalleryProps) {
  return <MultiImageSession key={requestKey(request)} request={request} onClose={onClose} />
}

function MultiImageSession({ request, onClose }: MultiImageGalleryProps) {
  const [index, setIndex] = useState(request.initialIndex ?? 0)
  const [zoom, setZoom] = useState<ImageZoom>("fit")
  const [actionError, setActionError] = useState<string | null>(null)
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

  const stepTo = (nextIndex: number) => {
    setZoom("fit")
    setActionError(null)
    setIndex(nextIndex)
  }

  const handleWheel = (event: WheelEvent<HTMLDivElement>) => {
    if (zoom !== "fit" || images.length <= 1) return
    if (Math.abs(event.deltaY) < 12) return
    const now = performance.now()
    if (now - lastWheelAt.current < 120) return
    lastWheelAt.current = now
    if (event.deltaY > 0 && activeIndex < images.length - 1) {
      stepTo(activeIndex + 1)
    } else if (event.deltaY < 0 && activeIndex > 0) {
      stepTo(activeIndex - 1)
    }
  }

  const runAction = (action: () => Promise<void>) => {
    setActionError(null)
    action().catch((caught: unknown) => {
      setActionError(caught instanceof Error ? caught.message : strings.errors.unexpected)
    })
  }

  const actions = (
    <>
      {current?.localToken && downloadId !== null && current.position !== undefined && current.position !== null && (
        <>
          <IconButton
            label={strings.filePreview.openInDefaultApp}
            icon={Play}
            onClick={() => runAction(() => openDownloadFile(downloadId, current.position!))}
          />
          <IconButton
            label={strings.filePreview.showInFolder}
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
    </>
  )

  const subtitle = [request.subtitle, current?.name, actionError].filter(Boolean).join(" · ") || undefined

  return (
    <Lightbox
      title={request.title}
      subtitle={subtitle}
      counter={images.length > 0 ? strings.filePreview.counter(activeIndex + 1, images.length) : undefined}
      toolbar={current ? <ImagePreviewToolbar zoom={zoom} onZoomChange={setZoom} /> : undefined}
      actions={actions}
      hasPrev={activeIndex > 0}
      hasNext={activeIndex < images.length - 1}
      onPrev={() => stepTo(Math.max(0, activeIndex - 1))}
      onNext={() => stepTo(Math.min(images.length - 1, activeIndex + 1))}
      footer={
        images.length > 1 ? (
          <ThumbnailStrip
            images={images}
            activeIndex={activeIndex}
            cacheOnDisk={cacheOnDisk}
            onSelect={stepTo}
          />
        ) : undefined
      }
      onClose={onClose}
    >
      <div className="flex size-full items-center justify-center overflow-hidden" onWheel={handleWheel}>
        {loading ? (
          <div className="flex flex-col items-center gap-3 text-fg-secondary">
            <Loader2 size={28} className="animate-spin text-accent" />
            <p className="text-sm">{strings.imageGallery.loading}</p>
          </div>
        ) : loadError && images.length === 0 ? (
          <div className="flex max-w-md flex-col items-center gap-3 p-6 text-center">
            <StatusMessage
              tone="danger"
              {...(fanboxUrl ? describePreviewError(loadError) : describeFilePreviewError(loadError))}
            />
          </div>
        ) : current && resolvedCurrent.source ? (
          <ImagePreview
            key={resolvedCurrent.source}
            url={resolvedCurrent.source}
            fileName={current.name ?? strings.imageGallery.imageLabel(activeIndex + 1, images.length)}
            zoom={zoom}
            onZoomChange={setZoom}
            onError={resolvedCurrent.advance}
          />
        ) : (
          <div className="flex flex-col items-center gap-2 text-fg-muted">
            <Images size={28} />
            <p className="text-sm">{strings.imageGallery.noImages}</p>
          </div>
        )}
      </div>
    </Lightbox>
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
      className="flex items-center justify-start gap-2 overflow-x-auto bg-surface px-4 py-2"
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
        "relative size-14 shrink-0 overflow-hidden rounded-md bg-input transition-opacity focus-visible:outline-2 focus-visible:outline-accent",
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
