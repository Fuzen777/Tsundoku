// Pure extraction, deduplication, filtering, and selection helpers for the bulk page image scanner.

export const IMAGE_FORMATS = ['all', 'jpg', 'png', 'webp', 'gif', 'avif']
export const MIN_DIMENSION_PRESETS = [0, 150, 500, 1000]
export const DEFAULT_MIN_DIMENSION = 150
export const MAX_SCANNED_IMAGES = 500

const FORMAT_ALIASES = new Map([
  ['jpg', 'jpg'],
  ['jpeg', 'jpg'],
  ['jfif', 'jpg'],
  ['pjpeg', 'jpg'],
  ['png', 'png'],
  ['webp', 'webp'],
  ['gif', 'gif'],
  ['avif', 'avif'],
  ['bmp', 'bmp'],
  ['svg', 'svg'],
  ['ico', 'ico'],
])

const QUERY_FORMAT_KEYS = ['format', 'fm', 'f', 'ext']

/**
 * Normalizes an HTTP(S) image URL by stripping `#hash`, or returns `''` for non-HTTP(S) / invalid URLs.
 * @param {string | null | undefined} rawUrl
 * @param {string | null | undefined} [baseUrl]
 * @returns {string}
 */
export function normalizeImageKey(rawUrl, baseUrl) {
  if (typeof rawUrl !== 'string') return ''
  const trimmed = rawUrl.trim()
  if (!trimmed || /^(?:data|blob|javascript|about):/i.test(trimmed)) return ''
  try {
    const parsed = new URL(trimmed, baseUrl || undefined)
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return ''
    parsed.hash = ''
    return parsed.href
  } catch {
    return ''
  }
}

/**
 * Extracts the host name (without `www.`) from a URL.
 * @param {string | null | undefined} url
 * @returns {string}
 */
export function imageHost(url) {
  try {
    return new URL(String(url ?? '')).hostname.replace(/^www\./i, '').toLowerCase()
  } catch {
    return ''
  }
}

/**
 * Infers a normalized image format (`'jpg'`, `'png'`, `'webp'`, `'gif'`, `'avif'`, or `'other'`).
 * @param {string | null | undefined} url
 * @param {string | null | undefined} [mimeOrHint]
 * @returns {string}
 */
export function inferImageFormat(url, mimeOrHint) {
  if (typeof mimeOrHint === 'string' && mimeOrHint.trim()) {
    const cleaned = mimeOrHint.trim().toLowerCase().split(';')[0]
    const sub = cleaned.includes('/') ? cleaned.split('/')[1] : cleaned
    const mapped = FORMAT_ALIASES.get(sub.replace(/\+xml$/, ''))
    if (mapped && IMAGE_FORMATS.includes(mapped)) return mapped
  }
  if (typeof url === 'string' && url.trim()) {
    try {
      const parsed = new URL(url.trim())
      const extMatch = /\.([a-z0-9]{2,5})$/i.exec(parsed.pathname)
      if (extMatch) {
        const mapped = FORMAT_ALIASES.get(extMatch[1].toLowerCase())
        if (mapped && IMAGE_FORMATS.includes(mapped)) return mapped
      }
      for (const key of QUERY_FORMAT_KEYS) {
        const param = parsed.searchParams.get(key)
        if (!param) continue
        const mapped = FORMAT_ALIASES.get(param.trim().toLowerCase())
        if (mapped && IMAGE_FORMATS.includes(mapped)) return mapped
      }
    } catch {
      /* ignore */
    }
  }
  return 'other'
}

/**
 * Whether a URL appears to link directly to an image file.
 * @param {string | null | undefined} url
 * @param {string | null | undefined} [baseUrl]
 * @returns {boolean}
 */
export function isDirectImageUrl(url, baseUrl) {
  const normalized = normalizeImageKey(url, baseUrl)
  if (!normalized) return false
  try {
    const parsed = new URL(normalized)
    if (/\.(?:jpe?g|jfif|png|webp|gif|avif|bmp)$/i.test(parsed.pathname)) return true
    for (const key of QUERY_FORMAT_KEYS) {
      const value = parsed.searchParams.get(key)
      if (value && FORMAT_ALIASES.has(value.trim().toLowerCase())) {
        const mapped = FORMAT_ALIASES.get(value.trim().toLowerCase())
        if (mapped !== 'svg' && mapped !== 'ico') return true
      }
    }
  } catch {
    return false
  }
  return false
}

/**
 * Picks the highest-resolution candidate URL from a `srcset` attribute string.
 * Prefers `w` width descriptors over `x` density descriptors when both are present.
 * @param {string | null | undefined} srcset
 * @param {string | null | undefined} [baseUrl]
 * @returns {string}
 */
export function parseBestSrcsetUrl(srcset, baseUrl) {
  if (typeof srcset !== 'string' || !srcset.trim()) return ''
  // Split candidates on commas that precede whitespace + URL (avoid breaking commas inside URL paths).
  const entries = srcset.split(/,(?=\s*(?:[^\s,]+\s*(?:[0-9.]+[wx])?(?:,|$)))/i)
  let bestWidthUrl = ''
  let bestWidth = -1
  let bestDensityUrl = ''
  let bestDensity = -1
  let fallbackUrl = ''

  for (const rawEntry of entries) {
    const trimmed = rawEntry.trim()
    if (!trimmed) continue
    const parts = trimmed.split(/\s+/)
    const candidateUrl = normalizeImageKey(parts[0], baseUrl)
    if (!candidateUrl) continue
    if (!fallbackUrl) fallbackUrl = candidateUrl

    const descriptor = parts[1] ?? ''
    const widthMatch = /^(\d+)w$/i.exec(descriptor)
    if (widthMatch) {
      const width = Number.parseInt(widthMatch[1], 10)
      if (width > bestWidth) {
        bestWidth = width
        bestWidthUrl = candidateUrl
      }
      continue
    }
    const densityMatch = /^(\d+(?:\.\d+)?)x$/i.exec(descriptor)
    if (densityMatch) {
      const density = Number.parseFloat(densityMatch[1])
      if (density > bestDensity) {
        bestDensity = density
        bestDensityUrl = candidateUrl
      }
      continue
    }
    if (bestDensity < 1) {
      bestDensity = 1
      bestDensityUrl = candidateUrl
    }
  }

  return bestWidthUrl || bestDensityUrl || fallbackUrl
}

/**
 * Derives a readable file name from an image URL and inferred format.
 * @param {string} url
 * @param {string} [format]
 * @returns {string}
 */
export function imageFileName(url, format = 'other') {
  const ext = IMAGE_FORMATS.includes(format) && format !== 'all' ? format : 'jpg'
  try {
    const parsed = new URL(url)
    const segment = parsed.pathname.split('/').filter(Boolean).at(-1) ?? ''
    if (segment) {
      const decoded = decodeURIComponent(segment).trim()
      if (decoded) {
        if (/\.(?:jpe?g|jfif|png|webp|gif|avif|bmp)$/i.test(decoded)) return decoded
        return `${decoded}.${ext}`
      }
    }
  } catch {
    /* ignore */
  }
  return `image.${ext}`
}

/**
 * Deduplicates scanned image items by normalized URL, merging best dimensions and metadata.
 * @param {readonly Record<string, any>[] | null | undefined} items
 * @param {number} [limit]
 * @returns {Array<{ url: string, previewUrl: string, name: string, alt: string, host: string, format: string, width: number, height: number }>}
 */
export function dedupeScannedImages(items, limit = MAX_SCANNED_IMAGES) {
  if (!Array.isArray(items) || items.length === 0) return []
  const byKey = new Map()
  for (const raw of items) {
    if (!raw || typeof raw !== 'object') continue
    const url = normalizeImageKey(raw.url)
    if (!url) continue
    const width = Math.max(0, Math.round(Number(raw.width) || 0))
    const height = Math.max(0, Math.round(Number(raw.height) || 0))
    const format = inferImageFormat(url, raw.format)
    const name = typeof raw.name === 'string' && raw.name.trim() ? raw.name.trim() : imageFileName(url, format)
    const alt = typeof raw.alt === 'string' ? raw.alt.trim() : ''
    const previewUrl = normalizeImageKey(raw.previewUrl) || url
    const host = imageHost(url)

    const existing = byKey.get(url)
    if (existing) {
      existing.width = Math.max(existing.width, width)
      existing.height = Math.max(existing.height, height)
      if (!existing.alt && alt) existing.alt = alt
      if (existing.format === 'other' && format !== 'other') existing.format = format
      if (existing.previewUrl === existing.url && previewUrl !== url) existing.previewUrl = previewUrl
    } else if (byKey.size < limit) {
      byKey.set(url, { url, previewUrl, name, alt, host, format, width, height })
    }
  }
  return Array.from(byKey.values())
}

/**
 * Filters scanned images by search query (name/url/host/alt), format, and minimum largest dimension.
 * @param {readonly Record<string, any>[] | null | undefined} items
 * @param {{ query?: string, format?: string, minDimension?: number }} [filters]
 */
export function filterScannedImages(items, { query = '', format = 'all', minDimension = DEFAULT_MIN_DIMENSION } = {}) {
  if (!Array.isArray(items)) return []
  const needle = String(query ?? '').trim().toLowerCase()
  const wantedFormat = IMAGE_FORMATS.includes(format) ? format : 'all'
  const minDim = Math.max(0, Number(minDimension) || 0)

  return items.filter((item) => {
    if (!item || typeof item.url !== 'string') return false
    if (wantedFormat !== 'all' && item.format !== wantedFormat) return false
    if (minDim > 0) {
      const largest = Math.max(Number(item.width) || 0, Number(item.height) || 0)
      if (largest < minDim) return false
    }
    if (needle) {
      const haystack = `${item.name ?? ''} ${item.url ?? ''} ${item.host ?? ''} ${item.alt ?? ''}`.toLowerCase()
      if (!haystack.includes(needle)) return false
    }
    return true
  })
}

export function formatDimensions(width, height) {
  const w = Math.round(Number(width) || 0)
  const h = Math.round(Number(height) || 0)
  if (w > 0 && h > 0) return `${w}×${h}`
  return ''
}

export function toggleImageSelection(selectedSet, url) {
  const next = new Set(selectedSet)
  if (next.has(url)) next.delete(url)
  else next.add(url)
  return next
}

export function selectAllVisible(selectedSet, visibleItems) {
  const next = new Set(selectedSet)
  for (const item of visibleItems ?? []) {
    if (item?.url) next.add(item.url)
  }
  return next
}

export function invertVisibleSelection(selectedSet, visibleItems) {
  const next = new Set(selectedSet)
  for (const item of visibleItems ?? []) {
    if (!item?.url) continue
    if (next.has(item.url)) next.delete(item.url)
    else next.add(item.url)
  }
  return next
}

export function clearVisibleSelection(selectedSet, visibleItems) {
  const next = new Set(selectedSet)
  for (const item of visibleItems ?? []) {
    if (item?.url) next.delete(item.url)
  }
  return next
}
