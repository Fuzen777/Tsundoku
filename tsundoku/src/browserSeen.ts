import type { LeftReason } from "./bindings/LeftReason"
import type { SeenDownload } from "./bindings/SeenDownload"
import { formatBytes, formatTimeAgo, joinDetails } from "./format"
import { strings } from "./strings"

const text = strings.settings.browser
/** How many downloads Seen in the Browser keeps, as the core does (`SEEN_KEPT`). */
const SEEN_KEPT = 200

/** The list with a download that changed: in its place when it's there, else first (the newest), the oldest dropped
 * past what the core keeps. */
export function withSeen(seen: readonly SeenDownload[] | undefined, download: SeenDownload): SeenDownload[] {
  const list = seen ?? []
  const index = list.findIndex((entry) => entry.id === download.id)
  if (index >= 0) return list.map((entry, place) => (place === index ? download : entry))
  return [download, ...list].slice(0, SEEN_KEPT)
}

/** Why the browser keeps a download, as Settings → Browser says it. */
export function seenReason(reason: LeftReason): string {
  switch (reason.kind) {
    case "refused":
      return text.reasons.refused(reason.status)
    case "page":
      return text.reasons.page
    case "noSize":
      return text.reasons.noSize
    case "otherSize":
      return text.reasons.otherSize(formatBytes(reason.site), formatBytes(reason.browser))
    case "noAnswer":
      return text.reasons.noAnswer
    case "unreachable":
      return text.reasons.unreachable
    case "redirects":
      return text.reasons.redirects
    case "notWeb":
      return text.reasons.notWeb
    case "late":
      return text.reasons.late((reason.ms / 1000).toFixed(1))
    case "noReply":
      return text.reasons.noReply
    case "form":
      return text.reasons.form(reason.method)
    case "pickedFolder":
      return text.reasons.pickedFolder
    case "notTorrent":
      return text.reasons.notTorrent
    case "rule":
      return text.reasons.rule(reason.rule, reason.name)
    case "bypassed":
      return text.reasons.bypassed
  }
}

/** A download's line of details: its site, size, when, how long Tsundoku's answer took and what the browser did. */
export function seenDetails(download: SeenDownload, now = Date.now()): string {
  const browser = download.browser
  return joinDetails([
    download.site,
    download.size !== null && formatBytes(download.size),
    formatTimeAgo(download.at / 1000, undefined, now),
    download.via === "downloads" && text.caughtOnceStarted,
    download.redirected && text.afterRedirect,
    download.answeredIn !== null && text.answeredIn(download.answeredIn),
    browser?.kind === "finished" && text.browserFinished,
    browser?.kind === "cancelled" && text.browserCancelled,
    browser?.kind === "failed" && text.browserFailed,
  ])
}
