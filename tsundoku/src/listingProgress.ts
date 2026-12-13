import type { ListingKind } from "./bindings/ListingKind"
import type { ListingProgress } from "./bindings/ListingProgress"
import { formatDuration } from "./format"
import { useNowEverySecond, useTimeLeft } from "./holds"
import { strings } from "./strings"

function nounPlural(kind: ListingKind | null): string {
  switch (kind) {
    case "channel":
      return strings.picker.nouns.video[1]
    case "account":
      return strings.picker.nouns.post[1]
    default:
      return strings.picker.nouns.item[1]
  }
}

/** Normalized progress fraction `[0, 1]`, or `undefined` when indeterminate. */
export function listingProgressFraction(progress: ListingProgress | null): number | undefined {
  if (!progress) return undefined
  switch (progress.kind) {
    case "connecting":
    case "readingProfile":
      return undefined
    case "readingPage": {
      if (progress.items !== null && progress.totalItems !== null && progress.totalItems > 0 && progress.items > 0) {
        return Math.min(progress.items / progress.totalItems, 1)
      }
      if (progress.totalPages !== null && progress.totalPages > 0) {
        return Math.min(Math.max(progress.page - 0.5, 0.05) / progress.totalPages, 0.98)
      }
      return undefined
    }
    case "readingItems":
      if (progress.total !== null && progress.total > 0) {
        return Math.min(progress.items / progress.total, 1)
      }
      return undefined
    case "waiting":
      if (progress.fractionNum !== null && progress.fractionDen !== null && progress.fractionDen > 0) {
        return Math.min(progress.fractionNum / progress.fractionDen, 1)
      }
      return undefined
  }
}

/** Formats a `ListingProgress` update into a human-readable sentence-case status line. */
export function describeListingProgress(
  progress: ListingProgress | null,
  kind: ListingKind | null,
  fallback: string,
  options: { waitLeft?: string | null; remainingSeconds?: number | null } = {},
): string {
  if (!progress) return fallback
  const text = strings.listingProgress
  const noun = nounPlural(kind)
  switch (progress.kind) {
    case "connecting":
      return text.connecting
    case "readingProfile":
      return text.readingProfile
    case "readingPage":
      return text.readingPage({
        noun,
        page: progress.page,
        totalPages: progress.totalPages,
        approximate: progress.approximate,
        items: progress.items,
        totalItems: progress.totalItems,
      })
    case "readingItems":
      return text.readingItems(noun, progress.items, progress.total)
    case "waiting": {
      const secs = options.remainingSeconds ?? progress.seconds
      if (secs !== null && secs > 0) {
        return text.waitingSeconds(progress.site, secs)
      }
      if (options.waitLeft) {
        return text.waitingRateLimit(progress.site, options.waitLeft)
      }
      return text.waitingGeneric(progress.site)
    }
  }
}

/** Live text + progress bar fraction for any active listing read, counting down waits every second. */
export function useListingProgressDisplay(
  progress: ListingProgress | null,
  kind: ListingKind | null,
  fallback: string,
): { text: string; fraction: number | undefined } {
  const isWaiting = progress?.kind === "waiting"
  const isRateLimit = isWaiting && progress.seconds === null && progress.until !== null
  const isSleepCountdown = isWaiting && progress.seconds !== null && progress.until !== null
  const waitLeft = useTimeLeft(isRateLimit ? progress.until : null)
  const now = useNowEverySecond(isSleepCountdown)
  const remainingSeconds = isSleepCountdown
    ? Math.max(0, Math.ceil((progress.until! - now) / 1000))
    : null
  const formattedRateLimit =
    waitLeft ?? (isRateLimit ? strings.queue.timeLeft(formatDuration(0)) : null)
  return {
    text: describeListingProgress(progress, kind, fallback, {
      waitLeft: formattedRateLimit,
      remainingSeconds,
    }),
    fraction: listingProgressFraction(progress),
  }
}
