// Pure video stream detection, manifest inspection, deduplication, and formatting helpers.

export const STREAM_STORAGE_KEYS = ['detectStreams']
export const MIN_PROGRESSIVE_BYTES = 512 * 1024
export const MAX_STREAMS_PER_TAB = 30
export const MAX_MANIFEST_INSPECT_BYTES = 256 * 1024

export const SUPPRESSED_STREAM_HOSTS = [
  'youtube.com',
  'youtu.be',
  'twitch.tv',
  'x.com',
  'twitter.com',
  'instagram.com',
  'pixiv.net',
  'tiktok.com',
  'vimeo.com',
  'dailymotion.com',
  'bilibili.com',
  'nicovideo.jp',
  'soundcloud.com',
  'bandcamp.com',
  'bsky.app',
  'reddit.com',
  'facebook.com',
  'fb.watch',
  'tumblr.com',
  'patreon.com',
  'fanbox.cc',
  'pornhub.com',
  'kick.com',
  'rumble.com',
  'odysee.com',
  'streamable.com',
]

const SKIPPED_EXTENSIONS = new Set([
  'ts',
  'm4s',
  'm4f',
  'cmfv',
  'cmfa',
  'cmft',
  'f4f',
  'vtt',
  'srt',
  'ttml',
  'jpg',
  'jpeg',
  'png',
  'webp',
  'gif',
  'avif',
  'svg',
  'js',
  'mjs',
  'css',
  'html',
  'htm',
  'json',
  'woff',
  'woff2',
  'ico',
])

const HLS_MIMES = new Set([
  'application/vnd.apple.mpegurl',
  'application/x-mpegurl',
  'audio/mpegurl',
  'audio/x-mpegurl',
])

const DASH_MIMES = new Set(['application/dash+xml'])

const PROGRESSIVE_MIMES = new Map([
  ['video/mp4', 'mp4'],
  ['video/webm', 'webm'],
  ['video/x-matroska', 'mkv'],
  ['video/quicktime', 'mov'],
  ['video/ogg', 'ogv'],
])

const PROGRESSIVE_EXT_CONTAINERS = new Map([
  ['mp4', 'mp4'],
  ['m4v', 'mp4'],
  ['webm', 'webm'],
  ['mkv', 'mkv'],
  ['mov', 'mov'],
  ['ogv', 'ogv'],
])

const STREAM_FORWARDED_HEADERS = new Set(['referer', 'origin', 'user-agent', 'authorization', 'cookie'])

const WIDEVINE_UUID = 'edef8ba9-79d6-4ace-a3c8-27dcd51d21ed'
const PLAYREADY_UUID = '9a04f079-9840-4286-ab92-e65be0885f95'
const FAIRPLAY_UUID = '94ce86fb-07ff-4f43-adb8-93d2fa968ca2'

export function normalizeStreamSettings(stored) {
  return {
    detectStreams: stored?.detectStreams !== false,
  }
}

function hostMatchesDomain(host, domain) {
  return host === domain || host.endsWith(`.${domain}`)
}

export function extractHost(urlOrHost) {
  if (!urlOrHost || typeof urlOrHost !== 'string') return ''
  const trimmed = urlOrHost.trim().toLowerCase()
  if (!trimmed) return ''
  try {
    return new URL(trimmed).hostname.replace(/^www\./, '')
  } catch {
    return trimmed.replace(/^www\./, '').split('/')[0].split(':')[0]
  }
}

export function isSuppressedPageHost(urlOrHost) {
  const host = extractHost(urlOrHost)
  if (!host) return false
  return SUPPRESSED_STREAM_HOSTS.some((domain) => hostMatchesDomain(host, domain))
}

function responseHeader(headers, name) {
  const wanted = name.toLowerCase()
  return headers?.find((entry) => entry?.name?.toLowerCase() === wanted)?.value ?? null
}

/** Parses total byte length from an HTTP `Content-Range` header (`bytes 0-1048575/52428800`), or null. */
export function parseContentRangeTotal(value) {
  if (!value || typeof value !== 'string') return null
  const match = /bytes\s+(?:\d+-\d+|\*)\/(\d+)\s*$/i.exec(value.trim())
  if (!match) return null
  const total = Number(match[1])
  return Number.isFinite(total) && total > 0 ? total : null
}

function isNoiseOrSegmentUrl(parsed) {
  const host = parsed.hostname.toLowerCase()
  if (
    host.includes('doubleclick.net') ||
    host.includes('googlesyndication.com') ||
    host.includes('imasdk.googleapis.com') ||
    host.includes('googleadservices.com') ||
    host.startsWith('adservice.')
  ) {
    return true
  }
  const path = parsed.pathname.toLowerCase()
  const base = path.split('/').filter(Boolean).at(-1) ?? ''
  const dot = base.lastIndexOf('.')
  if (dot >= 0) {
    const ext = base.slice(dot + 1)
    if (SKIPPED_EXTENSIONS.has(ext)) return true
  }
  if (/^(?:init|seg|chunk|fragment)[_-]?\d*\.(?:mp4|m4s|m4a|m4v)$/i.test(base)) return true
  if (/(?:^|\/)(?:vast|vmap|pagead|analytics|telemetry|storyboard|hover[-_]?preview)(?:\/|$|\.)/i.test(path)) {
    return true
  }
  return false
}

function fileNameFromUrl(parsed, container) {
  const segment = parsed.pathname.split('/').filter(Boolean).at(-1) ?? ''
  if (segment) {
    try {
      const decoded = decodeURIComponent(segment)
      if (decoded) return decoded
    } catch {
      return segment
    }
  }
  return container ? `video.${container}` : 'stream'
}

/**
 * Classifies an HTTP response into `{ kind, mime, size, container, name }`, or returns null if the response is not a
 * downloadable video stream/file.
 * @param {{
 *   url: string,
 *   statusCode: number,
 *   method?: string,
 *   responseHeaders?: Array<{ name: string, value: string }>,
 * }} input
 */
export function classifyStreamResponse({ url, statusCode, method = 'GET', responseHeaders = [] }) {
  if (String(method).toUpperCase() !== 'GET') return null
  if (statusCode !== 200 && statusCode !== 206) return null
  let parsed
  try {
    parsed = new URL(url)
  } catch {
    return null
  }
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return null
  if (isNoiseOrSegmentUrl(parsed)) return null

  const mime = (responseHeader(responseHeaders, 'content-type') ?? '').split(';')[0].trim().toLowerCase()
  const path = parsed.pathname.toLowerCase()
  const extMatch = /\.([a-z0-9]{2,5})$/i.exec(path)
  const ext = extMatch ? extMatch[1] : ''

  const encoded = responseHeader(responseHeaders, 'content-encoding') !== null
  const rangeTotal = parseContentRangeTotal(responseHeader(responseHeaders, 'content-range'))
  const rawLength = (responseHeader(responseHeaders, 'content-length') ?? '').trim()
  const contentLength = /^\d+$/.test(rawLength) && !encoded ? Number(rawLength) : null
  const size = rangeTotal ?? (statusCode === 200 ? contentLength : null)

  if (HLS_MIMES.has(mime) || ext === 'm3u8') {
    return { kind: 'hls', mime: mime || 'application/vnd.apple.mpegurl', size: null, container: 'hls', name: fileNameFromUrl(parsed, 'm3u8') }
  }
  if (DASH_MIMES.has(mime) || ext === 'mpd') {
    return { kind: 'dash', mime: mime || 'application/dash+xml', size: null, container: 'dash', name: fileNameFromUrl(parsed, 'mpd') }
  }

  let container = PROGRESSIVE_MIMES.get(mime) ?? null
  if (!container && (!mime || mime === 'application/octet-stream' || mime === 'binary/octet-stream')) {
    container = PROGRESSIVE_EXT_CONTAINERS.get(ext) ?? null
  }
  if (!container) return null
  if (size !== null && size < MIN_PROGRESSIVE_BYTES) return null

  return {
    kind: 'progressive',
    mime: mime || `video/${container}`,
    size,
    container,
    name: fileNameFromUrl(parsed, container),
  }
}

function resolveRelativeUrl(candidate, baseUrl) {
  try {
    return new URL(candidate, baseUrl).href
  } catch {
    return null
  }
}

function detectHlsDrmSystem(attrs) {
  const method = /METHOD\s*=\s*([A-Z0-9-]+)/i.exec(attrs)?.[1]?.toUpperCase() ?? ''
  const keyFormat = /KEYFORMAT\s*=\s*"([^"]+)"/i.exec(attrs)?.[1] ?? ''
  const uri = /URI\s*=\s*"([^"]+)"/i.exec(attrs)?.[1] ?? ''
  const lowerFormat = keyFormat.toLowerCase()
  const lowerUri = uri.toLowerCase()

  if (lowerFormat.includes(WIDEVINE_UUID) || lowerFormat.includes('widevine')) return 'Widevine'
  if (lowerFormat.includes('streamingkeydelivery') || lowerFormat.includes('fairplay') || lowerUri.startsWith('skd://')) {
    return 'FairPlay'
  }
  if (lowerFormat.includes(PLAYREADY_UUID) || lowerFormat.includes('playready')) return 'PlayReady'
  if (method.startsWith('SAMPLE-AES')) return 'DRM (SAMPLE-AES)'
  return null
}

/** Inspects an HLS `.m3u8` playlist for master/variant links, highest resolution, and true DRM signals. */
export function inspectHlsManifest(text, manifestUrl) {
  if (!text || typeof text !== 'string') {
    return { isMaster: false, variants: [], maxHeight: null, resolution: null, drm: false, drmSystem: null }
  }
  const lines = text.split(/\r?\n/)
  let isMaster = false
  let expectVariantUri = false
  let maxHeight = null
  const variants = []
  let drmSystem = null

  for (const rawLine of lines) {
    const line = rawLine.trim()
    if (!line) continue
    if (line.startsWith('#EXT-X-STREAM-INF:')) {
      isMaster = true
      expectVariantUri = true
      const resMatch = /RESOLUTION\s*=\s*\d+x(\d+)/i.exec(line)
      if (resMatch) {
        const height = Number.parseInt(resMatch[1], 10)
        if (Number.isFinite(height) && height > 0) {
          maxHeight = maxHeight === null ? height : Math.max(maxHeight, height)
        }
      }
      continue
    }
    if (line.startsWith('#EXT-X-MEDIA:')) {
      const uriMatch = /URI\s*=\s*"([^"]+)"/i.exec(line)
      if (uriMatch) {
        const resolved = resolveRelativeUrl(uriMatch[1], manifestUrl)
        if (resolved && !variants.includes(resolved)) variants.push(resolved)
      }
      continue
    }
    if (line.startsWith('#EXT-X-KEY:') || line.startsWith('#EXT-X-SESSION-KEY:')) {
      drmSystem ??= detectHlsDrmSystem(line)
      continue
    }
    if (line.startsWith('#')) {
      expectVariantUri = false
      continue
    }
    if (expectVariantUri) {
      expectVariantUri = false
      const resolved = resolveRelativeUrl(line, manifestUrl)
      if (resolved && !variants.includes(resolved)) variants.push(resolved)
    }
  }

  return {
    isMaster,
    variants,
    maxHeight,
    resolution: maxHeight ? `${maxHeight}p` : null,
    drm: drmSystem !== null,
    drmSystem,
  }
}

/** Inspects a DASH `.mpd` manifest for max representation height and `<ContentProtection>` DRM signals. */
export function inspectDashManifest(text) {
  if (!text || typeof text !== 'string') {
    return { maxHeight: null, resolution: null, drm: false, drmSystem: null }
  }
  let maxHeight = null
  for (const match of text.matchAll(/<Representation\b[^>]*\bheight\s*=\s*["'](\d+)["']/gi)) {
    const height = Number.parseInt(match[1], 10)
    if (Number.isFinite(height) && height > 0) {
      maxHeight = maxHeight === null ? height : Math.max(maxHeight, height)
    }
  }

  let drmSystem = null
  const lower = text.toLowerCase()
  if (lower.includes(WIDEVINE_UUID) || lower.includes('widevine')) {
    drmSystem = 'Widevine'
  } else if (lower.includes(PLAYREADY_UUID) || lower.includes('playready')) {
    drmSystem = 'PlayReady'
  } else if (lower.includes(FAIRPLAY_UUID) || lower.includes('fairplay')) {
    drmSystem = 'FairPlay'
  } else {
    for (const tag of text.matchAll(/<ContentProtection\b([^>]*)>/gi)) {
      const attrs = tag[1].toLowerCase()
      const scheme = /schemeiduri\s*=\s*["']([^"']+)["']/i.exec(attrs)?.[1] ?? ''
      if (scheme && !scheme.includes('mp4protection')) {
        drmSystem = 'DRM'
        break
      }
    }
    // Check cenc default_KID paired with cenc scheme.
    if (!drmSystem && /<ContentProtection\b[^>]*cenc:default_KID/i.test(text)) {
      drmSystem = 'CENC DRM'
    }
  }

  return {
    maxHeight,
    resolution: maxHeight ? `${maxHeight}p` : null,
    drm: drmSystem !== null,
    drmSystem,
  }
}

/** Retains only safe request headers needed by Tsundoku/yt-dlp, stripped of control characters. */
export function filterStreamHeaders(rawHeaders) {
  if (!Array.isArray(rawHeaders)) return []
  const byLower = new Map()
  for (const entry of rawHeaders) {
    if (!entry || typeof entry.name !== 'string' || typeof entry.value !== 'string') continue
    const lower = entry.name.trim().toLowerCase()
    if (!STREAM_FORWARDED_HEADERS.has(lower)) continue
    const value = entry.value.replace(/[\r\n]+/g, ' ').trim()
    if (!value) continue
    byLower.set(lower, { name: entry.name.trim(), value })
  }
  return Array.from(byLower.values())
}

/** Strips query & fragment from a stream URL only when comparing for canonical fallback; full query is kept for identity unless noted. */
export function normalizeStreamKey(url) {
  try {
    const parsed = new URL(url)
    parsed.hash = ''
    return parsed.href
  } catch {
    return String(url ?? '').trim()
  }
}

function streamRankScore(stream) {
  const kindRank =
    stream.kind === 'hls' ? (stream.isMaster ? 4 : 2) : stream.kind === 'dash' ? 3 : 1
  const height = Number.parseInt(String(stream.resolution ?? ''), 10) || 0
  return {
    nonDrm: stream.drm ? 0 : 1,
    kindRank,
    height,
    size: stream.size ?? 0,
    at: stream.at ?? 0,
  }
}

function compareStreamsBestFirst(a, b) {
  const sa = streamRankScore(a)
  const sb = streamRankScore(b)
  if (sb.nonDrm !== sa.nonDrm) return sb.nonDrm - sa.nonDrm
  if (sb.kindRank !== sa.kindRank) return sb.kindRank - sa.kindRank
  if (sb.height !== sa.height) return sb.height - sa.height
  if (sb.size !== sa.size) return sb.size - sa.size
  return sb.at - sa.at
}

/**
 * Inserts or updates a stream entry in a tab's stream list:
 * - Deduplicates identical URLs.
 * - Drops HLS variant playlists whose URL appears in an already-known master's `variants`.
 * - Removes previously captured variant entries when their master arrives later.
 * - Sorts best-first and caps list length at `MAX_STREAMS_PER_TAB`.
 */
export function upsertTabStream(existingStreams, candidate) {
  const key = normalizeStreamKey(candidate.url)
  const list = Array.isArray(existingStreams) ? [...existingStreams] : []

  // Skip candidate if it is already listed as a variant under a known non-DRM master playlist.
  if (
    candidate.kind === 'hls' &&
    !candidate.isMaster &&
    list.some(
      (existing) =>
        existing.kind === 'hls' &&
        existing.isMaster &&
        Array.isArray(existing.variants) &&
        existing.variants.some((variantUrl) => normalizeStreamKey(variantUrl) === key),
    )
  ) {
    return list
  }

  let next = list
  // If candidate is an HLS master, remove previously seen child variants belonging to it.
  if (candidate.kind === 'hls' && candidate.isMaster && Array.isArray(candidate.variants) && candidate.variants.length > 0) {
    const variantKeys = new Set(candidate.variants.map(normalizeStreamKey))
    next = next.filter((item) => {
      const itemKey = normalizeStreamKey(item.url)
      return itemKey === key || !variantKeys.has(itemKey)
    })
  }

  const idx = next.findIndex((item) => normalizeStreamKey(item.url) === key)
  if (idx >= 0) {
    const prev = next[idx]
    next[idx] = {
      ...prev,
      ...candidate,
      id: prev.id,
      headers: candidate.headers?.length ? candidate.headers : prev.headers,
      pageUrl: candidate.pageUrl || prev.pageUrl,
      pageTitle: candidate.pageTitle || prev.pageTitle,
      resolution: candidate.resolution || prev.resolution,
      size: candidate.size ?? prev.size,
      isMaster: Boolean(candidate.isMaster || prev.isMaster),
      variants: candidate.variants?.length ? candidate.variants : prev.variants,
      drm: Boolean(candidate.drm || prev.drm),
      drmSystem: candidate.drmSystem || prev.drmSystem,
    }
  } else {
    next.push(candidate)
  }

  next.sort(compareStreamsBestFirst)
  return next.slice(0, MAX_STREAMS_PER_TAB)
}

/** Picks the best stream for `<video>` right-click (`frameId` preferred, else any tab stream). */
export function pickBestStreamForContext(streams, frameId) {
  if (!Array.isArray(streams) || streams.length === 0) return null
  const inFrame = typeof frameId === 'number' && frameId >= 0 ? streams.filter((s) => s.frameId === frameId) : []
  const playableInFrame = inFrame.find((s) => !s.drm)
  if (playableInFrame) return { drmOnly: false, stream: playableInFrame }
  const playableAny = streams.find((s) => !s.drm)
  if (playableAny) return { drmOnly: false, stream: playableAny }
  const drmStream = inFrame[0] ?? streams[0]
  return { drmOnly: true, stream: drmStream }
}

export function formatBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes <= 0) return ''
  const units = ['B', 'KB', 'MB', 'GB']
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  return `${unit === 0 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`
}

export function formatStreamBadge(stream) {
  const kindLabel =
    stream.kind === 'hls'
      ? 'HLS'
      : stream.kind === 'dash'
        ? 'DASH'
        : String(stream.container || 'Video').toUpperCase()
  const parts = [kindLabel]
  if (stream.resolution) parts.push(stream.resolution)
  else if (stream.size) parts.push(formatBytes(stream.size))
  if (stream.drm) parts.push(stream.drmSystem ? `DRM (${stream.drmSystem})` : 'DRM')
  return parts.join(' · ')
}
