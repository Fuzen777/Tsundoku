import type { LongPathsStatus } from "./bindings/LongPathsStatus"
import type { QueueItem } from "./bindings/QueueItem"
import { describeDownloadError } from "./errors"

const PATH_TOO_LONG_PATTERNS = [
  "os error 206",
  "winerror 206",
  "errno 36",
  "filename or extension is too long",
  "file name too long",
  "path too long",
  "path is too long",
  "exceeds 260",
  "max_path",
] as const

/** Matches path-length error strings reported by Windows or download tools (`TSUN-107`). */
export function isPathTooLongText(text: string): boolean {
  const lower = text.toLowerCase()
  return PATH_TOO_LONG_PATTERNS.some((pattern) => lower.includes(pattern))
}

/** Returns the first failed queue item whose error indicates a Windows path-length limit. */
export function findPathTooLongQueueItem(items: readonly QueueItem[]): QueueItem | null {
  for (const item of items) {
    if (item.state !== "failed" || !item.error) continue
    const error = describeDownloadError(item.error)
    const combined = `${error.message} ${error.detail ?? ""}`
    if (isPathTooLongText(combined)) return item
  }
  return null
}

/** True when a contextual prompt or banner should be shown to enable Windows Long Paths. */
export function shouldShowLongPathsOffer(
  status: LongPathsStatus | undefined,
  hasTrigger: boolean,
  dismissedForSession: boolean,
): boolean {
  if (!status || status.enabled || status.offerDismissed || dismissedForSession) return false
  return hasTrigger
}

/** True when First-Run Setup should show a quiet optional Long Paths prompt. */
export function shouldShowFirstRunLongPathsOffer(status: LongPathsStatus | undefined): boolean {
  return Boolean(status && !status.enabled && !status.offerDismissed)
}
