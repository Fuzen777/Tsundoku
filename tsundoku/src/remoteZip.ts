import type { RemoteZipFallback } from "./bindings/RemoteZipFallback"
import type { VideoInfo } from "./bindings/VideoInfo"
import { strings } from "./strings"

/** Whether a direct HTTP `.zip` item can be inspected on demand via HTTP `Range` requests (`TSUN-130`). */
export function canInspectRemoteZip(video: VideoInfo | null | undefined): boolean {
  return Boolean(
    video?.direct?.remoteZipInspectable &&
      !video.direct.remoteZipInspected &&
      (video.sharedFiles?.length ?? 0) === 0,
  )
}

/** User-facing sentence explaining why remote `.zip` inspection fell back to downloading the whole archive. */
export function remoteZipFallbackMessage(reason: RemoteZipFallback): string {
  return strings.remoteZip.fallback[reason]
}
