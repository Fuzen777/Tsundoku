// Pure helpers and non-invasive preset CSS generators for opt-in restyling of links and images in Tsundoku.

/** @typedef {'downloaded' | 'queued'} RestyleStatus */
/**
 * How marked images and text links look, each with a highlight and a badge of its own.
 * @typedef {{ images: 'none' | 'outline' | 'dim', imagesBadge: boolean, links: 'none' | 'tint' | 'dim', linksBadge: boolean }} RestyleStyle
 */

export const IMAGE_HIGHLIGHTS = ['none', 'outline', 'dim']
export const LINK_HIGHLIGHTS = ['none', 'tint', 'dim']

/** @type {RestyleStyle} */
export const DEFAULT_RESTYLE_STYLE = { images: 'dim', imagesBadge: true, links: 'dim', linksBadge: true }

/** What the three styles before the extension's 0.6.0 (`restylePreset`) are now. */
const OLD_PRESETS = {
  'dimmed-badge': DEFAULT_RESTYLE_STYLE,
  'outline-badge': { images: 'outline', imagesBadge: true, links: 'tint', linksBadge: true },
  'badge-only': { images: 'none', imagesBadge: true, links: 'none', linksBadge: true },
}

export const MIN_MEDIA_SIZE = 48

export const CHECK_CHUNK_SIZE = 200

export const STATE_TITLES = {
  downloaded: 'Downloaded in Tsundoku',
  pending: 'Pending in Tsundoku',
  downloading: 'Downloading in Tsundoku',
  'needs-you': 'Needs You in Tsundoku',
}

export const RESTYLE_STORAGE_KEYS = [
  'restyleEnabled',
  'restyleImages',
  'restyleImagesBadge',
  'restyleLinks',
  'restyleLinksBadge',
  'restylePreset',
  'restyleCustomCss',
  'restylePausedSites',
  'restyleHideMode',
  'restyleHideSites',
  'restyleHideExceptSites',
]

/**
 * Normalizes a hostname or URL to a lowercase bare hostname without trailing dots.
 * @param {string | null | undefined} value
 * @returns {string}
 */
export function normalizeHost(value) {
  if (typeof value !== 'string') return ''
  const trimmed = value.trim().toLowerCase()
  if (!trimmed) return ''
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(trimmed)) {
    try {
      return new URL(trimmed).hostname.replace(/\.+$/, '').toLowerCase()
    } catch {
      return ''
    }
  }
  const withoutPath = trimmed.split(/[/?#]/)[0] ?? ''
  const withoutPort = withoutPath.replace(/:\d+$/, '')
  return withoutPort.replace(/^\.+|\.+$/g, '')
}

/**
 * The stored choices for images and links. One never made comes from the older single style, if there was one.
 * @param {Record<string, unknown> | null | undefined} stored
 * @returns {RestyleStyle}
 */
export function normalizeRestyleStyle(stored) {
  const start = Object.hasOwn(OLD_PRESETS, String(stored?.restylePreset))
    ? OLD_PRESETS[/** @type {keyof typeof OLD_PRESETS} */ (stored?.restylePreset)]
    : DEFAULT_RESTYLE_STYLE
  const pick = (value, choices, otherwise) => (choices.includes(value) ? value : otherwise)
  return {
    images: pick(stored?.restyleImages, IMAGE_HIGHLIGHTS, start.images),
    imagesBadge: typeof stored?.restyleImagesBadge === 'boolean' ? stored.restyleImagesBadge : start.imagesBadge,
    links: pick(stored?.restyleLinks, LINK_HIGHLIGHTS, start.links),
    linksBadge: typeof stored?.restyleLinksBadge === 'boolean' ? stored.restyleLinksBadge : start.linksBadge,
  }
}

/**
 * A style as `browser.storage.local` keeps it.
 * @param {RestyleStyle} style
 */
export function storedRestyleStyle(style) {
  return {
    restyleImages: style.images,
    restyleImagesBadge: style.imagesBadge,
    restyleLinks: style.links,
    restyleLinksBadge: style.linksBadge,
  }
}

/**
 * A stored list of sites, as hosts, sorted and each once.
 * @param {unknown} sites
 * @returns {string[]}
 */
function normalizeSites(sites) {
  const hosts = Array.isArray(sites) ? sites.map((site) => normalizeHost(site)) : []
  return Array.from(new Set(hosts.filter(Boolean))).sort()
}

/**
 * Normalizes persisted restyling settings from `browser.storage.local`.
 * @param {Record<string, unknown> | null | undefined} stored
 * @returns {{ enabled: boolean, style: RestyleStyle, customCss: string, pausedSites: string[] } & HidingSettings}
 */
export function normalizeRestyleSettings(stored) {
  return {
    enabled: stored?.restyleEnabled === true,
    style: normalizeRestyleStyle(stored),
    customCss: typeof stored?.restyleCustomCss === 'string' ? stored.restyleCustomCss : '',
    pausedSites: normalizeSites(stored?.restylePausedSites),
    hideMode: stored?.restyleHideMode === 'blacklist' ? 'blacklist' : 'whitelist',
    hideSites: normalizeSites(stored?.restyleHideSites),
    hideExceptSites: normalizeSites(stored?.restyleHideExceptSites),
  }
}

/**
 * Whether `host` is in a list of sites, such as the paused ones.
 * @param {string | null | undefined} host
 * @param {readonly string[] | null | undefined} sites
 * @returns {boolean}
 */
export function isSiteListed(host, sites) {
  const normalized = normalizeHost(host)
  return Boolean(normalized) && normalizeSites(sites).includes(normalized)
}

/**
 * Returns a list of sites with `host` added or removed.
 * @param {readonly string[] | null | undefined} sites
 * @param {string | null | undefined} host
 * @param {boolean} listed
 * @returns {string[]}
 */
export function toggleListedSite(sites, host, listed) {
  const target = normalizeHost(host)
  const others = normalizeSites(sites).filter((site) => site !== target)
  return normalizeSites(listed ? [...others, target] : others)
}

/**
 * Where downloaded works are hidden: only on `hideSites` (whitelist), or everywhere but on `hideExceptSites` (blacklist).
 * @typedef {{ hideMode: 'whitelist' | 'blacklist', hideSites: string[], hideExceptSites: string[] }} HidingSettings
 */

/**
 * Whether downloaded works are hidden on `host`. With the blacklist, a frame also follows the page it's in.
 * @param {HidingSettings} settings
 * @param {string | null | undefined} host
 * @param {string | null | undefined} [pageHost]
 * @returns {boolean}
 */
export function hidesDownloaded(settings, host, pageHost) {
  if (settings.hideMode !== 'blacklist') return isSiteListed(host, settings.hideSites)
  return Boolean(normalizeHost(host)) && ![host, pageHost].some((site) => isSiteListed(site, settings.hideExceptSites))
}

/**
 * What to store so that downloaded works are hidden on `host`, or shown. Only the list in use changes.
 * @param {HidingSettings} settings
 * @param {string | null | undefined} host
 * @param {boolean} hides
 * @returns {{ restyleHideSites: string[] } | { restyleHideExceptSites: string[] }}
 */
export function storedHiding(settings, host, hides) {
  return settings.hideMode === 'blacklist'
    ? { restyleHideExceptSites: toggleListedSite(settings.hideExceptSites, host, !hides) }
    : { restyleHideSites: toggleListedSite(settings.hideSites, host, hides) }
}

/**
 * What the popup says of the works on a page: how many of them are downloaded, out of how many when that's known.
 * @param {{ downloaded: number, total: number | null } | null | undefined} count
 * @returns {string}
 */
export function describeWorkCount(count) {
  if (!count || count.total === 0) return 'No Works Found on This Page'
  if (count.total === null) return `${count.downloaded} Already Downloaded`
  return `${count.downloaded} of ${count.total} Already Downloaded`
}

/**
 * Whether a URL should be queried against Tsundoku (`http:`, `https:`, or `magnet:`).
 * @param {string | null | undefined} url
 * @returns {boolean}
 */
export function shouldScanUrl(url) {
  if (typeof url !== 'string') return false
  const trimmed = url.trim()
  if (!trimmed) return false
  return /^(https?|magnet):/i.test(trimmed)
}

/**
 * The links a download is known by on a page: its own, before and after any redirect, and its page's, unless that's a
 * site's front page, which the files taken from it don't make a downloaded work.
 * @param {{ url?: unknown, firstUrl?: unknown, page?: unknown }} download
 * @returns {string[]}
 */
export function linksToMark({ url, firstUrl, page }) {
  const links = [url, firstUrl]
  if (!/^https?:\/\/[^/?#]+\/?(#.*)?$/i.test(String(page ?? '').trim())) links.push(page)
  return links.filter(shouldScanUrl)
}

/**
 * Deduplicates `urls` (preserving order) and splits them into batches of at most `size`.
 * @param {readonly (string | null | undefined)[]} urls
 * @param {number} [size]
 * @returns {string[][]}
 */
export function chunkUrls(urls, size = CHECK_CHUNK_SIZE) {
  const safeSize = Math.max(1, Math.floor(size))
  const unique = []
  const seen = new Set()
  for (const raw of urls) {
    if (!shouldScanUrl(raw)) continue
    const value = /** @type {string} */ (raw)
    if (seen.has(value)) continue
    seen.add(value)
    unique.push(value)
  }
  const chunks = []
  for (let index = 0; index < unique.length; index += safeSize) {
    chunks.push(unique.slice(index, index + safeSize))
  }
  return chunks
}

/**
 * Merges an incoming status into an existing one while enforcing `downloaded` > `queued` precedence.
 * @param {RestyleStatus | null | undefined} existing
 * @param {RestyleStatus | null | undefined} incoming
 * @returns {RestyleStatus | null}
 */
export function mergeStatus(existing, incoming) {
  if (existing === 'downloaded' || incoming === 'downloaded') return 'downloaded'
  if (existing === 'queued' || incoming === 'queued') return 'queued'
  return null
}

/**
 * Whether a browser tab is eligible for live restyle pushes and refreshes.
 * @param {{ id?: unknown, incognito?: boolean, url?: string | null } | null | undefined} tab
 * @param {{ enabled?: boolean, pausedSites?: readonly string[] } | null | undefined} settings
 * @returns {boolean}
 */
export function isRestyleTargetTab(tab, settings) {
  if (!settings || settings.enabled !== true) return false
  if (!tab || typeof tab.id !== 'number' || tab.incognito) return false
  const url = typeof tab.url === 'string' ? tab.url : ''
  if (!/^https?:/i.test(url)) return false
  return !isSiteListed(url, settings.pausedSites)
}

/**
 * Partitions eligible restyle tabs into immediately visible (`active`) and background (`hidden`) tab IDs.
 * @param {readonly Array<{ id?: unknown, incognito?: boolean, url?: string | null, active?: boolean }> | null | undefined} tabs
 * @param {{ enabled?: boolean, pausedSites?: readonly string[] } | null | undefined} settings
 * @returns {{ activeTabIds: number[], hiddenTabIds: number[] }}
 */
export function partitionRestyleTabs(tabs, settings) {
  const activeTabIds = []
  const hiddenTabIds = []
  if (!Array.isArray(tabs)) return { activeTabIds, hiddenTabIds }
  for (const tab of tabs) {
    if (!isRestyleTargetTab(tab, settings)) continue
    if (tab.active === true) activeTabIds.push(/** @type {number} */ (tab.id))
    else hiddenTabIds.push(/** @type {number} */ (tab.id))
  }
  return { activeTabIds, hiddenTabIds }
}

/**
 * The page's own styles for a style: dimming and tinting only, never anything that changes the layout. Outlines and
 * badges are drawn in the extension's layer over the page (`restyleOverlay.js`).
 * @param {Partial<RestyleStyle> | null | undefined} style
 * @returns {string}
 */
export function buildStyleCss(style) {
  const chosen = { ...DEFAULT_RESTYLE_STYLE, ...style }
  const media = [
    'a[data-tsundoku-kind="media"][data-tsundoku-status]',
    'area[data-tsundoku-kind="media"][data-tsundoku-status]',
  ]
  const alone = '[data-tsundoku-kind="media"][data-tsundoku-status][data-tsundoku-media="1"]'
  const link = 'a[data-tsundoku-kind="link"][data-tsundoku-status]'
  const active = ':is(:hover, :focus-visible)'
  const dimmed = []
  let css = ''

  if (chosen.images === 'dim') {
    const pictures = [...media.map((owner) => `${owner} [data-tsundoku-media="1"]`), alone]
    const pointedAt = [...media.map((owner) => `${owner}${active} [data-tsundoku-media="1"]`), `${alone}${active}`]
    css += `
${pictures.join(',\n')} {
  opacity: 0.48 !important;
  transition: opacity 150ms ease !important;
}
${pointedAt.join(',\n')} {
  opacity: 1 !important;
}
`
    dimmed.push(...pictures)
  }

  if (chosen.links === 'dim') {
    css += `
${link} {
  opacity: 0.65 !important;
  transition: opacity 150ms ease !important;
}
${link}${active} {
  opacity: 1 !important;
}
`
    dimmed.push(link)
  }

  if (chosen.links === 'tint') {
    css += `
[data-tsundoku-tint] {
  --tsundoku-tint: color-mix(in srgb, #165e83 13%, transparent);
  background: linear-gradient(var(--tsundoku-tint), var(--tsundoku-tint)) left top / var(--tsundoku-tint-width, 100%) 100% no-repeat !important;
  border-radius: 3px !important;
}
[data-tsundoku-tint="downloaded"] {
  --tsundoku-tint: color-mix(in srgb, #15803d 13%, transparent);
}
[data-tsundoku-tint="attention"] {
  --tsundoku-tint: color-mix(in srgb, #b45309 15%, transparent);
}
`
  }

  if (dimmed.length > 0) {
    css += `
@media (prefers-reduced-motion: reduce) {
  ${dimmed.join(',\n  ')} {
    transition: none !important;
  }
}
`
  }
  return css
}
