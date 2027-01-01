import type { FileContents } from "./bindings/FileContents"
import type { PostContents } from "./bindings/PostContents"
import { strings } from "./strings"

/** A size in bytes as Windows shows it: in 1024-based units, with one decimal from KB up ("22.5 MB"). */
export function formatBytes(bytes: number): string {
  const units = strings.units.bytes
  let value = bytes
  let unitIndex = 0
  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024
    unitIndex += 1
  }
  return unitIndex === 0 ? `${value} ${units[0]}` : `${value.toFixed(1)} ${units[unitIndex]}`
}

/** An amount of money given in cents, in its currency as the reader writes it ("$5.00"), or `null` without a valid
 * currency code. */
export function formatMoney(cents: number, currency: string, locale?: string): string | null {
  try {
    return new Intl.NumberFormat(locale, { style: "currency", currency }).format(cents / 100)
  } catch {
    return null
  }
}

/** A download speed: "5.2 MB/s". */
export function formatSpeed(bytesPerSecond: number): string {
  return strings.units.perSecond(formatBytes(Math.round(bytesPerSecond)))
}

/** A length as a video player shows it: "0:19", "2:23", "1:02:03". */
export function formatDuration(seconds: number): string {
  const total = Math.round(seconds)
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const remainingSeconds = String(total % 60).padStart(2, "0")
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, "0")}:${remainingSeconds}`
    : `${minutes}:${remainingSeconds}`
}

/** A calendar date given as YYYY-MM-DD, in the reader's format ("Apr 24, 2005" in US English), or the text as it is
 * when it isn't one, so a date in another form never stops a view from showing. */
export function formatCalendarDate(isoDate: string, locale?: string): string {
  // As UTC: a date without a time would otherwise shift a day in time zones west of UTC.
  const day = new Date(`${isoDate}T00:00:00Z`)
  if (Number.isNaN(day.getTime())) return isoDate
  return new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeZone: "UTC" }).format(day)
}

/** A month given as YYYY-MM, in the reader's language ("November 2026" in US English), or the text as it is when it
 * isn't one. */
export function formatMonth(isoMonth: string, locale?: string): string {
  const start = new Date(`${isoMonth}-01T00:00:00Z`)
  if (Number.isNaN(start.getTime())) return isoMonth
  return new Intl.DateTimeFormat(locale, { month: "long", year: "numeric", timeZone: "UTC" }).format(start)
}

/** The day of a moment given in seconds since 1970, in the reader's time zone and format. */
export function formatDay(secondsSinceEpoch: number, locale?: string, timeZone?: string): string {
  return new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeZone }).format(new Date(secondsSinceEpoch * 1000))
}

/** A day a site only gives roughly ("3 weeks ago" in YouTube's listings), given as YYYY-MM-DD, as how long ago it was in
 * the reader's language, as roughly: "3 weeks ago", "last month". */
export function formatRoughAge(isoDate: string, locale?: string, now = Date.now()): string {
  const day = Date.parse(`${isoDate}T00:00:00Z`)
  if (Number.isNaN(day)) return isoDate
  const days = Math.max(0, Math.floor((now - day) / 86_400_000))
  const relative = new Intl.RelativeTimeFormat(locale, { numeric: "auto" })
  if (days < 7) return relative.format(-days, "day")
  if (days < 30) return relative.format(-Math.round(days / 7), "week")
  if (days < 365) return relative.format(-Math.round(days / 30), "month")
  return relative.format(-Math.round(days / 365), "year")
}

/** Roughly how long some days are, in the reader's language: "9 months", "2 years". */
export function formatRoughSpan(days: number, locale?: string): string {
  const [value, unit] =
    days < 60 ? [days, "day"] : days < 730 ? [Math.floor(days / 30.44), "month"] : [Math.floor(days / 365.25), "year"]
  return new Intl.NumberFormat(locale, { style: "unit", unit: String(unit), unitDisplay: "long" }).format(Number(value))
}

/** How long ago a moment given in seconds since 1970 was, in the reader's language: "5 minutes ago", "yesterday". */
export function formatTimeAgo(secondsSinceEpoch: number, locale?: string, now = Date.now()): string {
  const seconds = Math.max(0, Math.round(now / 1000 - secondsSinceEpoch))
  const relative = new Intl.RelativeTimeFormat(locale, { numeric: "auto" })
  if (seconds < 60) return relative.format(0, "second")
  if (seconds < 3600) return relative.format(-Math.floor(seconds / 60), "minute")
  if (seconds < 86_400) return relative.format(-Math.floor(seconds / 3600), "hour")
  return relative.format(-Math.floor(seconds / 86_400), "day")
}

/** A moment's day in the reader's time zone as a file name has it, so files sort by it: "2026-11-06". */
export function formatFileDate(moment: Date): string {
  return [moment.getFullYear(), moment.getMonth() + 1, moment.getDate()]
    .map((part) => String(part).padStart(2, "0"))
    .join("-")
}

/** A link's site as its address names it ("mediafire.com", without "www."), for a link not read yet; the link itself
 * when it isn't an address. */
export function hostOf(link: string): string {
  try {
    return new URL(link).hostname.replace(/^www\./, "")
  } catch {
    return link
  }
}

/** A link not read yet as its row and picture name it: without "https://", "www." and a last "/"
 * ("patreon.com/sam/posts/a-1"); the link itself when it isn't an address. */
export function linkLabel(link: string): string {
  const label = link.replace(/^https?:\/\/(www\.)?/i, "")
  return label === link ? link : label.replace(/\/$/, "")
}

/** Joins the parts of a line of details that are known, skipping the rest: "jawed · youtube.com". */
export function joinDetails(parts: readonly (string | null | undefined | false)[]): string {
  return parts.filter(Boolean).join(strings.separator)
}

/** Whether a file is named after its link ("buzzheavier.com/gdu0wp25j61a"), its site included: its page only tells its
 * name to a person. A file's own name never has a "/". */
export function isNamedAfterLink({ title, siteName }: { title: string; siteName: string }): boolean {
  return title.startsWith(`${siteName}/`)
}

/** What a post or a file host's link holds: "2 images, 1 video", "1 file" (a .zip on Pixeldrain), "3 files, 1.2 GB".
 * Null for a video. */
export function formatContents({
  title,
  siteName,
  post,
  files,
}: {
  title: string
  siteName: string
  post: PostContents | null
  files: FileContents | null
}): string | null {
  if (post) return strings.preview.postContents(post.images, post.videos, post.others)
  if (files && files.bytes === 0 && isNamedAfterLink({ title, siteName })) return strings.preview.nameAfterCheck
  // A host read through the check window gives its size only once the check is passed; a Fanbox post picked from a
  // list says how many files it holds only once its download reads it (none counted yet).
  if (files && files.count > 0) {
    return strings.preview.fileContents(files.count, files.bytes > 0 ? formatBytes(files.bytes) : null)
  }
  return null
}

/** When a wait ends, given in milliseconds since 1970, in the reader's format: its time ("2:32 PM", "14:32"), with the
 * day's name before it when it isn't today ("Sat 9:05 AM"). */
export function formatClockTime(millisecondsSinceEpoch: number, locale?: string, timeZone?: string, now = Date.now()): string {
  const moment = new Date(millisecondsSinceEpoch)
  const day = new Intl.DateTimeFormat(locale, { dateStyle: "short", timeZone })
  const today = day.format(moment) === day.format(new Date(now))
  return new Intl.DateTimeFormat(locale, {
    weekday: today ? undefined : "short",
    hour: "numeric",
    minute: "2-digit",
    timeZone,
  }).format(moment)
}
