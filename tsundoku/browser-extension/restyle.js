// Pure helpers and preset CSS generators for opt-in restyling of links and images already in Tsundoku.

/** @typedef {'downloaded' | 'queued'} RestyleStatus */
/** @typedef {'dimmed-badge' | 'outline-badge' | 'badge-only'} RestylePreset */

/** @type {readonly RestylePreset[]} */
export const RESTYLE_PRESETS = ['dimmed-badge', 'outline-badge', 'badge-only']

/** @type {RestylePreset} */
export const DEFAULT_RESTYLE_PRESET = 'dimmed-badge'

export const CHECK_CHUNK_SIZE = 200

export const STATUS_TITLES = {
  downloaded: 'Downloaded in Tsundoku',
  queued: 'In Tsundoku',
}

export const RESTYLE_STORAGE_KEYS = [
  'restyleEnabled',
  'restylePreset',
  'restyleCustomCss',
  'restylePausedSites',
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
 * Normalizes persisted restyling settings from `browser.storage.local`.
 * @param {Record<string, unknown> | null | undefined} stored
 * @returns {{ enabled: boolean, preset: RestylePreset, customCss: string, pausedSites: string[] }}
 */
export function normalizeRestyleSettings(stored) {
  const preset =
    typeof stored?.restylePreset === 'string' &&
    RESTYLE_PRESETS.includes(/** @type {RestylePreset} */ (stored.restylePreset))
      ? /** @type {RestylePreset} */ (stored.restylePreset)
      : DEFAULT_RESTYLE_PRESET
  const rawPaused = Array.isArray(stored?.restylePausedSites) ? stored.restylePausedSites : []
  const pausedSet = new Set()
  for (const entry of rawPaused) {
    const normalized = normalizeHost(typeof entry === 'string' ? entry : '')
    if (normalized) pausedSet.add(normalized)
  }
  return {
    enabled: stored?.restyleEnabled === true,
    preset,
    customCss: typeof stored?.restyleCustomCss === 'string' ? stored.restyleCustomCss : '',
    pausedSites: Array.from(pausedSet).sort(),
  }
}

/**
 * Whether `host` is in `pausedSites`.
 * @param {string | null | undefined} host
 * @param {readonly string[] | null | undefined} pausedSites
 * @returns {boolean}
 */
export function isHostPaused(host, pausedSites) {
  const normalized = normalizeHost(host)
  if (!normalized || !Array.isArray(pausedSites)) return false
  return pausedSites.some((site) => normalizeHost(site) === normalized)
}

/**
 * Returns a sorted deduplicated list with `host` added or removed.
 * @param {readonly string[] | null | undefined} pausedSites
 * @param {string | null | undefined} host
 * @param {boolean} pause
 * @returns {string[]}
 */
export function togglePausedSite(pausedSites, host, pause) {
  const set = new Set()
  if (Array.isArray(pausedSites)) {
    for (const entry of pausedSites) {
      const normalized = normalizeHost(entry)
      if (normalized) set.add(normalized)
    }
  }
  const target = normalizeHost(host)
  if (target) {
    if (pause) set.add(target)
    else set.delete(target)
  }
  return Array.from(set).sort()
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
 * Builds built-in preset CSS targeting stable `data-tsundoku-status` / `data-tsundoku-kind` attributes.
 * @param {string | null | undefined} preset
 * @returns {string}
 */
export function buildPresetCss(preset) {
  const chosen = RESTYLE_PRESETS.includes(/** @type {RestylePreset} */ (preset))
    ? /** @type {RestylePreset} */ (preset)
    : DEFAULT_RESTYLE_PRESET

  const base = `
[data-tsundoku-pos="1"] {
  position: relative !important;
}
[data-tsundoku-inline-media="1"] {
  display: inline-block !important;
}
a[data-tsundoku-kind="media"][data-tsundoku-status]::after,
area[data-tsundoku-kind="media"][data-tsundoku-status]::after {
  position: absolute !important;
  top: 6px !important;
  right: 6px !important;
  z-index: 2147483000 !important;
  display: inline-flex !important;
  align-items: center !important;
  justify-content: center !important;
  min-width: 18px !important;
  height: 18px !important;
  padding: 0 5px !important;
  border-radius: 9999px !important;
  font-family: 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif !important;
  font-size: 11px !important;
  font-weight: 700 !important;
  line-height: 1 !important;
  color: #ffffff !important;
  box-shadow: 0 1px 4px rgba(0, 0, 0, 0.42) !important;
  pointer-events: none !important;
  opacity: 1 !important;
}
a[data-tsundoku-kind="media"][data-tsundoku-status="downloaded"]::after,
area[data-tsundoku-kind="media"][data-tsundoku-status="downloaded"]::after {
  content: '\\2713' !important;
  background: #15803d !important;
}
a[data-tsundoku-kind="media"][data-tsundoku-status="queued"]::after,
area[data-tsundoku-kind="media"][data-tsundoku-status="queued"]::after {
  content: '\\22EF' !important;
  background: #165e83 !important;
}
a[data-tsundoku-kind="link"][data-tsundoku-status]::after {
  display: inline-flex !important;
  align-items: center !important;
  justify-content: center !important;
  min-width: 14px !important;
  height: 14px !important;
  padding: 0 4px !important;
  margin-left: 5px !important;
  border-radius: 9999px !important;
  font-family: 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif !important;
  font-size: 10px !important;
  font-weight: 700 !important;
  line-height: 1 !important;
  vertical-align: middle !important;
  color: #ffffff !important;
  pointer-events: none !important;
}
a[data-tsundoku-kind="link"][data-tsundoku-status="downloaded"]::after {
  content: '\\2713' !important;
  background: #15803d !important;
}
a[data-tsundoku-kind="link"][data-tsundoku-status="queued"]::after {
  content: '\\22EF' !important;
  background: #165e83 !important;
}
`

  if (chosen === 'outline-badge') {
    return `${base}
a[data-tsundoku-kind="media"][data-tsundoku-status="downloaded"] :is(img, video),
img[data-tsundoku-status="downloaded"] {
  outline: 2.5px solid #15803d !important;
  outline-offset: -2.5px !important;
}
a[data-tsundoku-kind="media"][data-tsundoku-status="queued"] :is(img, video),
img[data-tsundoku-status="queued"] {
  outline: 2.5px solid #165e83 !important;
  outline-offset: -2.5px !important;
}
a[data-tsundoku-kind="link"][data-tsundoku-status="downloaded"] {
  background: color-mix(in srgb, #15803d 13%, transparent) !important;
  border-radius: 3px !important;
}
a[data-tsundoku-kind="link"][data-tsundoku-status="queued"] {
  background: color-mix(in srgb, #165e83 13%, transparent) !important;
  border-radius: 3px !important;
}
`
  }

  if (chosen === 'badge-only') {
    return `${base}
img[data-tsundoku-status="downloaded"] {
  outline: 2px solid #15803d !important;
  outline-offset: -2px !important;
}
img[data-tsundoku-status="queued"] {
  outline: 2px solid #165e83 !important;
  outline-offset: -2px !important;
}
`
  }

  // Default: 'dimmed-badge'
  return `${base}
a[data-tsundoku-kind="media"][data-tsundoku-status] :is(img, video),
img[data-tsundoku-status] {
  opacity: 0.48 !important;
  transition: opacity 150ms ease !important;
}
a[data-tsundoku-kind="media"][data-tsundoku-status]:is(:hover, :focus-visible) :is(img, video),
img[data-tsundoku-status]:is(:hover, :focus-visible) {
  opacity: 1 !important;
}
img[data-tsundoku-status="downloaded"] {
  outline: 2px solid #15803d !important;
  outline-offset: -2px !important;
}
img[data-tsundoku-status="queued"] {
  outline: 2px solid #165e83 !important;
  outline-offset: -2px !important;
}
a[data-tsundoku-kind="link"][data-tsundoku-status] {
  opacity: 0.65 !important;
  transition: opacity 150ms ease !important;
}
a[data-tsundoku-kind="link"][data-tsundoku-status]:is(:hover, :focus-visible) {
  opacity: 1 !important;
}
`
}
