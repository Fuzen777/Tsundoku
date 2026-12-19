import type { DownloadError } from "./bindings/DownloadError"
import type { PreviewError } from "./bindings/PreviewError"
import type { SiteSignIn } from "./bindings/SiteSignIn"
import { isCoreError, type ErrorDescription } from "./errors"
import { strings } from "./strings"

export interface SiteSignInTarget {
  site: string
  displayName: string
  loginUrl: string
}

/** Extracts a direct built-in site sign-in target when `error` indicates an account/cookie failure on a link. */
export function siteSignInTarget(error: unknown, link?: string): SiteSignInTarget | null {
  const failure = isCoreError<DownloadError>(error) && error.kind === "ytDlp" ? error.error : error
  if (!isCoreError<PreviewError>(failure) || failure.kind !== "signInRequired") {
    return null
  }
  const host = extractHost(link)
  const site = host ?? inferDomainFromSiteName(failure.site)
  if (!site) return null
  const displayName = failure.site?.trim() || site
  const loginUrl = host ? `https://${host}/` : `https://${site}/`
  return { site, displayName, loginUrl }
}

/** Turns a `SiteSignInError` (or unexpected IPC error string) into a user-facing `ErrorDescription`. */
export function describeSiteSignInError(caught: unknown): ErrorDescription {
  const errors = strings.settings.signIns.siteErrors
  if (isCoreError<{ kind: string; detail?: string }>(caught)) {
    switch (caught.kind) {
      case "invalidSite":
        return { message: errors.invalidSite }
      case "noCookies":
        return { message: errors.noCookies }
      case "invalidCookieFile":
        return { message: errors.invalidCookieFile, detail: caught.detail }
      case "notFound":
        return { message: errors.notFound }
      case "storage":
        return { message: errors.storage, detail: caught.detail }
    }
  }
  return { message: String(caught) }
}

/** Matches `siteSignIn.label` concisely for row headings (`"Main EH"` + `"exhentai.org"`). */
export function isDistinctLabel(signIn: Pick<SiteSignIn, "label" | "site">): boolean {
  return signIn.label.trim().toLowerCase() !== signIn.site.trim().toLowerCase()
}

function extractHost(rawLink?: string): string | null {
  if (!rawLink) return null
  try {
    const url = new URL(rawLink)
    if (url.protocol !== "http:" && url.protocol !== "https:") return null
    const clean = url.hostname.toLowerCase().replace(/^www\./, "")
    return clean.includes(".") ? clean : null
  } catch {
    return null
  }
}

function inferDomainFromSiteName(siteName: string | null): string | null {
  switch (siteName?.trim().toLowerCase()) {
    case "instagram":
      return "instagram.com"
    case "x":
      return "x.com"
    case "youtube":
      return "youtube.com"
    case "tiktok":
      return "tiktok.com"
    case "reddit":
      return "reddit.com"
    case "facebook":
      return "facebook.com"
    case "twitch":
      return "twitch.tv"
    case "niconico":
      return "nicovideo.jp"
    case "bilibili":
      return "bilibili.com"
    case "patreon":
      return "patreon.com"
    default:
      return null
  }
}
