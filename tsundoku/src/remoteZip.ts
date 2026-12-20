import type { RemoteZipFallback } from "./bindings/RemoteZipFallback"
import type { VideoInfo } from "./bindings/VideoInfo"
import { strings } from "./strings"

/** Whether a direct HTTP archive item (`.zip`, `.7z`, `.rar`) can be inspected on demand via HTTP `Range` requests. */
export function canInspectRemoteZip(video: VideoInfo | null | undefined): boolean {
  return Boolean(
    video?.direct?.remoteZipInspectable &&
      !video.direct.remoteZipInspected &&
      (video.sharedFiles?.length ?? 0) === 0,
  )
}

/** Whether an inspected remote archive is read-only (e.g., single-block solid `.7z` or solid `.rar`) and must download whole. */
export function isReadOnlyRemoteArchive(video: VideoInfo | null | undefined): boolean {
  return Boolean(video?.direct?.remoteZipInspected && video.direct.remoteArchiveSelectable === false)
}

/** User-facing sentence explaining why remote archive inspection fell back to downloading the whole archive. */
export function remoteZipFallbackMessage(reason: RemoteZipFallback): string {
  return strings.remoteZip.fallback[reason]
}
