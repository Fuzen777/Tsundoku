import type { QueueItem } from "./bindings/QueueItem"
import { formatBytes } from "./format"
import { hasMeaningfulProgress } from "./queueItems"
import { strings } from "./strings"

const FORBIDDEN_HEADER_NAMES = new Set([
  "host",
  "connection",
  "content-length",
  "transfer-encoding",
  "range",
  "accept-encoding",
  "te",
  "trailer",
  "upgrade",
  "keep-alive",
  "proxy-connection",
])

const HEADER_NAME_PATTERN = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/
const EXPIRED_ERROR_DETAIL = /\b(403|410|forbidden|expired|gone)\b/i

/** Whether a download supports mid-download URL refresh (paused/failed direct HTTP or single-file host download). */
export function canRelinkQueueItem(item: QueueItem): boolean {
  if (item.state !== "stopped" && item.state !== "failed") return false
  if (!item.video || item.result != null) return false
  if (item.video.post != null || item.preset != null) return false
  if (item.error?.kind === "unpack") return false
  if (item.video.direct != null) return true
  return item.video.files?.count === 1 && (item.video.sharedFiles?.length ?? 0) <= 1
}

/** Whether inline `FailureFixes` should prominently offer **Update Download Link…** for a failed download. */
export function shouldSuggestRelink(item: QueueItem): boolean {
  if (!canRelinkQueueItem(item) || item.state !== "failed" || !item.error) return false
  if (item.error.kind === "directLinkExpired") return true
  if (item.error.kind === "ytDlp") {
    const inner = item.error.error
    if (inner.kind === "unavailable") return true
    if (inner.kind === "failed") {
      return EXPIRED_ERROR_DETAIL.test(inner.detail)
    }
  }
  return false
}

/** Validates a replacement URL in the relink modal; returns a plain-English error or `null`. */
export function validateRelinkUrl(raw: string): string | null {
  const trimmed = raw.trim()
  if (!trimmed) return strings.queue.relink.validation.emptyUrl
  try {
    const parsed = new URL(trimmed)
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
      return strings.queue.relink.validation.invalidUrl
    }
    return null
  } catch {
    return strings.queue.relink.validation.invalidUrl
  }
}

/** Validates line-delimited `Header-Name: value` entries without repeating secret header values. */
export function validateExtraHeaders(raw: string): string | null {
  const lines = raw.split(/\r?\n/)
  for (let index = 0; index < lines.length; index++) {
    const line = lines[index].trim()
    if (!line) continue
    const lineNumber = index + 1
    const colon = line.indexOf(":")
    if (colon <= 0) {
      return strings.queue.relink.validation.invalidHeader(lineNumber)
    }
    const name = line.slice(0, colon).trim()
    const value = line.slice(colon + 1).trim()
    if (!name || !value || !HEADER_NAME_PATTERN.test(name)) {
      return strings.queue.relink.validation.invalidHeader(lineNumber)
    }
    if (FORBIDDEN_HEADER_NAMES.has(name.toLowerCase())) {
      return strings.queue.relink.validation.reservedHeader(lineNumber, name.toLowerCase())
    }
  }
  return null
}

/** One-line summary explaining what partial bytes will be kept and what size the new link must match. */
export function relinkSummaryLine(item: QueueItem): string {
  const expected =
    (item.video.files && item.video.files.bytes > 0 ? item.video.files.bytes : null) ??
    (item.progress?.totalBytes && item.progress.totalBytes > 0 ? item.progress.totalBytes : null)
  const downloaded =
    hasMeaningfulProgress(item.progress) && item.progress.downloadedBytes && item.progress.downloadedBytes > 0
      ? item.progress.downloadedBytes
      : null
  if (downloaded !== null && expected !== null) {
    return strings.queue.relink.resumeFrom(formatBytes(downloaded), formatBytes(expected))
  }
  if (expected !== null) {
    return strings.queue.relink.expectedSize(formatBytes(expected))
  }
  return strings.queue.relink.sizeUnknownHint
}
