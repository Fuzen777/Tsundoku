import { previewAssetUrl, sitePictureUrl } from "./api"
import type { HistoryVideo } from "./bindings/HistoryVideo"
import type { PostPreviewImage } from "./bindings/PostPreviewImage"
import type { VideoInfo } from "./bindings/VideoInfo"
import { cachedPreviewSource, type PreviewImageSource } from "./previewThumbnails"

export interface MultiImageRequest {
  title: string
  subtitle?: string
  url?: string
  downloadId?: number | null
  fileExists?: boolean
  images?: readonly PostPreviewImage[]
  fanboxUrl?: string | null
  cacheOnDisk?: boolean
  initialIndex?: number
}

export interface VideoGalleryInfo {
  count: number | null
  images: PostPreviewImage[]
  fanboxOnDemand: boolean
}

export interface HistoryGalleryInfo {
  count: number
  fallbackImages: PostPreviewImage[]
}

/** Collects remote image preview entries from a post (`postFiles`) or Fanbox/Patreon `sharedFiles`. */
export function extractVideoPreviewImages(video: VideoInfo): PostPreviewImage[] {
  const fromPost = (video.postFiles ?? []).flatMap((file): PostPreviewImage[] =>
    file.thumbnailUrl
      ? [
          {
            name: file.name,
            remoteUrl: file.thumbnailUrl,
            video: file.video,
          },
        ]
      : [],
  )
  if (fromPost.length > 0) return fromPost

  return (video.sharedFiles ?? []).flatMap((file): PostPreviewImage[] => {
    if (!file.thumbnailUrl) return []
    const name = file.path.split(/[\\/]/).pop() ?? file.path
    return [
      {
        name,
        remoteUrl: file.thumbnailUrl,
        video: false,
      },
    ]
  })
}

/** Unlocked Fanbox listing items carry `files.count === 0` until opened; images load on demand via `post.info`. */
export function canFetchFanboxImages(video: VideoInfo): boolean {
  return (
    video.site === "fanbox" &&
    !video.fanbox?.locked &&
    (video.files?.count ?? 0) === 0 &&
    extractVideoPreviewImages(video).length === 0
  )
}

/** Returns gallery metadata when a video/post has multiple previewable images or on-demand Fanbox images. */
export function videoGalleryInfo(video: VideoInfo): VideoGalleryInfo | null {
  const images = extractVideoPreviewImages(video)
  if (images.length >= 2) {
    return { count: images.length, images, fanboxOnDemand: false }
  }
  if (canFetchFanboxImages(video)) {
    return { count: null, images: [], fanboxOnDemand: true }
  }
  return null
}

/** Returns gallery metadata when a History entry represents a multi-image post. */
export function historyGalleryInfo(video: HistoryVideo): HistoryGalleryInfo | null {
  const fallbackImages = extractVideoPreviewImages(video as VideoInfo)
  const declaredImages = video.post?.images ?? 0
  const postFileCount = video.post !== null ? video.lastDownload.fileCount : 0
  const count = Math.max(declaredImages, fallbackImages.length, postFileCount)
  if (declaredImages >= 2 || fallbackImages.length >= 2 || (video.post !== null && postFileCount >= 2)) {
    return { count, fallbackImages }
  }
  return null
}

/** Resolves primary and fallback URLs for an image entry in `MultiImageGallery`. */
export function galleryImageSource(image: PostPreviewImage, cacheOnDisk: boolean): PreviewImageSource {
  if (image.localToken) {
    return { url: previewAssetUrl(image.localToken), fallbackUrl: null }
  }
  if (!image.remoteUrl) {
    return { url: null, fallbackUrl: null }
  }
  if (cacheOnDisk) {
    return cachedPreviewSource(image.remoteUrl)
  }
  return { url: sitePictureUrl(image.remoteUrl), fallbackUrl: null }
}

/** Whether a click on an overlay's empty backdrop should dismiss it (ignoring releases after panning/dragging). */
export function shouldDismissOnBackdropClick(
  pointerDownOnBackdrop: boolean,
  clickOnBackdrop: boolean,
  didDrag: boolean,
): boolean {
  return pointerDownOnBackdrop && clickOnBackdrop && !didDrag
}

/** Whether a key press in `MultiImageGallery` should dismiss the overlay without hijacking focused buttons or inputs. */
export function shouldDismissGalleryOnKey(
  key: string,
  activeElement: { tagName?: string } | null,
  isEditable: boolean,
): boolean {
  if (key === "Escape") return true
  if (key !== " " || isEditable) return false
  const tag = activeElement?.tagName?.toUpperCase()
  return tag !== "BUTTON" && tag !== "A"
}

/** Clamps a step by `delta` within `[0, total - 1]`. */
export function stepGalleryIndex(current: number, delta: number, total: number): number {
  if (total <= 0) return 0
  return Math.min(Math.max(current + delta, 0), total - 1)
}
