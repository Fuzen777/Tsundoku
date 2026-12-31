import type { CookieAttribution } from "./bindings/CookieAttribution"
import type { CookiesBrowser } from "./bindings/CookiesBrowser"
import type { CookieSource } from "./bindings/CookieSource"
import type { DiscoveredCookieSource } from "./bindings/DiscoveredCookieSource"
import { strings } from "./strings"

export const DEFAULT_CONTAINER_STORE_ID = "firefox-default"

const FIREFOX_FAMILY_BROWSERS = new Set<CookiesBrowser>([
  "firefox",
  "zen",
  "libreWolf",
  "floorp",
  "waterfox",
])

export const COMMON_COOKIE_SITES = [
  "x.com",
  "instagram.com",
  "youtube.com",
  "tiktok.com",
  "reddit.com",
  "patreon.com",
  "pixiv.net",
  "bsky.app",
  "twitch.tv",
  "facebook.com",
  "nicovideo.jp",
  "bilibili.com",
] as const

export interface CookieSourceGroup {
  browser: CookiesBrowser
  label: string
  items: DiscoveredCookieSource[]
}

/** Whether `browser` belongs to the Firefox/Gecko family and supports containers (`userContextId`). */
export function isFirefoxFamilyBrowser(browser: CookiesBrowser | null | undefined): boolean {
  return browser !== null && browser !== undefined && FIREFOX_FAMILY_BROWSERS.has(browser)
}

/** Human-readable browser display label matching Settings → Cookies. */
export function browserDisplayName(browser: CookiesBrowser): string {
  return browser === "automatic" ? strings.cookieSources.automatic : strings.settings.browsers[browser]
}

/** Normalizes a Firefox/Zen container ID (`"firefox-default"` or `"firefox-container-<positive digits>"`). */
export function normalizeContainerId(raw: string | null | undefined): string | null {
  const trimmed = raw?.trim()
  if (!trimmed) return null
  if (trimmed === DEFAULT_CONTAINER_STORE_ID) return DEFAULT_CONTAINER_STORE_ID
  const match = /^firefox-container-(\d+)$/.exec(trimmed)
  if (!match) return null
  const id = Number.parseInt(match[1], 10)
  return Number.isSafeInteger(id) && id > 0 ? `firefox-container-${id}` : null
}

/** Normalizes a `CookieSource`, returning `null` when it represents Automatic. */
export function normalizeCookieSource(source: CookieSource | null | undefined): CookieSource | null {
  if (!source) return null
  const browser = source.browser && source.browser !== "automatic" ? source.browser : undefined
  const profile = source.profile?.trim() || undefined
  const normalizedContainer = normalizeContainerId(source.container) ?? undefined
  const container = browser && !isFirefoxFamilyBrowser(browser) ? undefined : normalizedContainer
  if (!browser && !profile && !container) return null
  const normalized: CookieSource = {}
  if (browser) normalized.browser = browser
  if (profile) normalized.profile = profile
  if (container) normalized.container = container
  return normalized
}

/** Compares two optional `CookieSource` selections after canonical normalization. */
export function sameCookieSource(
  first: CookieSource | null | undefined,
  second: CookieSource | null | undefined,
): boolean {
  const a = normalizeCookieSource(first)
  const b = normalizeCookieSource(second)
  if (!a || !b) return a === b
  return (
    (a.browser ?? null) === (b.browser ?? null) &&
    (a.profile ?? null) === (b.profile ?? null) &&
    (a.container ?? null) === (b.container ?? null)
  )
}

/** Encodes a `CookieSource` (or `null` for Automatic) as a lossless string key for HTML `<option>` values. */
export function cookieSourceKey(source: CookieSource | null | undefined): string {
  const normalized = normalizeCookieSource(source)
  if (!normalized) return ""
  return JSON.stringify([normalized.browser ?? null, normalized.profile ?? null, normalized.container ?? null])
}

/** Decodes a key produced by `cookieSourceKey` back into a normalized `CookieSource`, or `null`. */
export function parseCookieSourceKey(key: string): CookieSource | null {
  if (!key) return null
  try {
    const parsed: unknown = JSON.parse(key)
    if (!Array.isArray(parsed) || parsed.length !== 3) return null
    const [browser, profile, container] = parsed
    return normalizeCookieSource({
      browser: typeof browser === "string" ? (browser as CookiesBrowser) : undefined,
      profile: typeof profile === "string" ? profile : undefined,
      container: typeof container === "string" ? container : undefined,
    })
  } catch {
    return null
  }
}

function fallbackContainerName(storeId: string): string {
  if (storeId === DEFAULT_CONTAINER_STORE_ID) return strings.cookieSources.noContainer
  const match = /^firefox-container-(\d+)$/.exec(storeId)
  if (match) return strings.cookieSources.fallbackContainer(Number(match[1]))
  return storeId
}

/** Finds a discovered cookie source matching `source` (exact normalized match first, then case-insensitive profile). */
export function findDiscoveredCookieSource(
  source: CookieSource | null | undefined,
  discovered: readonly DiscoveredCookieSource[] = [],
): DiscoveredCookieSource | undefined {
  const normalized = normalizeCookieSource(source)
  if (!normalized) return undefined
  const exact = discovered.find((candidate) => sameCookieSource(candidate.source, normalized))
  if (exact) return exact
  return discovered.find(
    (candidate) =>
      (candidate.source.browser ?? null) === (normalized.browser ?? null) &&
      (candidate.source.container ?? null) === (normalized.container ?? null) &&
      (candidate.source.profile?.toLowerCase() ?? null) === (normalized.profile?.toLowerCase() ?? null),
  )
}

/** Formats a `CookieSource` as `Browser · Profile · Container` (or `null` when Automatic). */
export function formatCookieSourceLabel(
  source: CookieSource | null | undefined,
  discovered: readonly DiscoveredCookieSource[] = [],
): string | null {
  const normalized = normalizeCookieSource(source)
  if (!normalized) return null
  const matched = findDiscoveredCookieSource(normalized, discovered)
  const parts: string[] = []
  if (normalized.browser) parts.push(browserDisplayName(normalized.browser))
  const profileLabel = matched?.profileName ?? normalized.profile
  if (profileLabel) parts.push(profileLabel)
  if (normalized.container) {
    parts.push(matched?.containerName ?? fallbackContainerName(normalized.container))
  }
  return parts.length > 0 ? parts.join(" · ") : null
}

/** Formats a resolved `CookieAttribution` for display badges (`Browser · Profile · Container`). */
export function formatCookieAttributionLabel(
  attribution: CookieAttribution | null | undefined,
  discovered: readonly DiscoveredCookieSource[] = [],
): string | null {
  if (!attribution) return null
  const matched = findDiscoveredCookieSource(attribution.source, discovered)
  const parts: string[] = []
  if (attribution.source.browser) parts.push(browserDisplayName(attribution.source.browser))
  if (attribution.profileName) parts.push(attribution.profileName)
  else if (attribution.source.profile) parts.push(attribution.source.profile)
  const containerLabel =
    attribution.containerName ??
    (attribution.source.container
      ? (matched?.containerName ?? fallbackContainerName(attribution.source.container))
      : null)
  if (containerLabel) parts.push(containerLabel)
  return parts.length > 0 ? parts.join(" · ") : null
}

/**
 * Concise option label inside a browser group (`Profile · Container` or `Profile`), or the browser's own name when it's
 * picked as a whole, as those whose extension gives their sign-ins are.
 */
export function formatCookieSourceOption(item: DiscoveredCookieSource): string {
  const label = [item.profileName, item.containerName].filter(Boolean).join(" · ")
  return label || browserDisplayName(item.source.browser ?? "automatic")
}

/** Groups discovered cookie sources by browser, preserving discovery order. */
export function groupDiscoveredCookieSources(
  discovered: readonly DiscoveredCookieSource[],
): CookieSourceGroup[] {
  const byBrowser = new Map<CookiesBrowser, DiscoveredCookieSource[]>()
  for (const item of discovered) {
    const browser = item.source.browser ?? "automatic"
    const existing = byBrowser.get(browser)
    if (existing) existing.push(item)
    else byBrowser.set(browser, [item])
  }
  return [...byBrowser.entries()].map(([browser, items]) => ({
    browser,
    label: browserDisplayName(browser),
    items,
  }))
}

/** Tailwind dot color class for a Firefox/Zen container color token. */
export function containerColorDotClass(color: string | null | undefined): string | null {
  switch (color) {
    case "blue":
      return "bg-sky-500"
    case "turquoise":
      return "bg-teal-400"
    case "green":
      return "bg-emerald-500"
    case "yellow":
      return "bg-amber-400"
    case "orange":
      return "bg-orange-500"
    case "red":
      return "bg-rose-500"
    case "pink":
      return "bg-pink-500"
    case "purple":
      return "bg-violet-500"
    case "toolbar":
      return "bg-zinc-400"
    default:
      return null
  }
}

/** Normalizes a typed site domain or URL key for Per-Site Cookie Sources (`https://www.X.com/i` -> `x.com`). */
export function normalizeSiteCookieKey(raw: string): string {
  const trimmed = raw.trim().toLowerCase()
  const withoutScheme = trimmed.includes("://") ? trimmed.split("://", 2)[1] : trimmed
  const authority = withoutScheme.split(/[/?#]/, 1)[0] ?? ""
  const at = authority.lastIndexOf("@")
  const host = (at >= 0 ? authority.slice(at + 1) : authority).split(":", 1)[0] ?? ""
  return host.replace(/^www\./, "").replace(/^\.+|\.+$/g, "")
}

/** Whether a capture-phase scroll event came from outside an open popover panel. */
export function shouldCloseOnScroll(
  panel: Pick<Node, "contains"> | null,
  target: EventTarget | null,
): boolean {
  if (!panel || !target) return true
  return !panel.contains(target as Node)
}
