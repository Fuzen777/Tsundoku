// Pure settings, geometry, persistence, and site-aware resolution helpers for the floating video download button.

import { normalizeHost } from './restyle.js'
import {
  classifyStreamResponse,
  isSuppressedPageHost,
  normalizeStreamKey,
  pickBestStreamForContext,
} from './streams.js'

export const FLOATING_VIDEO_STORAGE_KEYS = [
  'floatingVideoButton',
  'floatingVideoHiddenSites',
  'floatingVideoPositions',
]

export const MIN_VIDEO_WIDTH = 120
export const MIN_VIDEO_HEIGHT = 80
export const IDLE_HIDE_MS = 3000
export const DRAG_THRESHOLD_PX = 5
export const MAX_STORED_POSITIONS = 200

export const DEFAULT_PLACEMENT = Object.freeze({
  anchorX: 'right',
  anchorY: 'top',
  offsetX: 12,
  offsetY: 12,
})

const EDGE_PADDING = 4

function validHttpUrl(value) {
  if (typeof value !== 'string') return null
  const trimmed = value.trim()
  if (!trimmed) return null
  try {
    const parsed = new URL(trimmed)
    return parsed.protocol === 'http:' || parsed.protocol === 'https:' ? parsed.href : null
  } catch {
    return null
  }
}

function normalizeOffset(value, fallback) {
  const num = Number(value)
  if (!Number.isFinite(num)) return fallback
  return Math.max(0, Math.round(num))
}

/**
 * Normalizes a persisted corner placement for a domain.
 * @param {unknown} raw
 * @returns {{ anchorX: 'left' | 'right', anchorY: 'top' | 'bottom', offsetX: number, offsetY: number }}
 */
export function normalizePlacement(raw) {
  const input = raw && typeof raw === 'object' ? raw : {}
  const anchorX = input.anchorX === 'left' || input.anchorX === 'right' ? input.anchorX : DEFAULT_PLACEMENT.anchorX
  const anchorY = input.anchorY === 'top' || input.anchorY === 'bottom' ? input.anchorY : DEFAULT_PLACEMENT.anchorY
  return {
    anchorX,
    anchorY,
    offsetX: normalizeOffset(input.offsetX, DEFAULT_PLACEMENT.offsetX),
    offsetY: normalizeOffset(input.offsetY, DEFAULT_PLACEMENT.offsetY),
  }
}

/**
 * Normalizes persisted floating video button settings from `browser.storage.local`.
 * @param {Record<string, unknown> | null | undefined} stored
 * @returns {{ enabled: boolean, hiddenSites: string[], positions: Record<string, { anchorX: 'left' | 'right', anchorY: 'top' | 'bottom', offsetX: number, offsetY: number }> }}
 */
export function normalizeFloatingVideoSettings(stored) {
  const rawHidden = Array.isArray(stored?.floatingVideoHiddenSites) ? stored.floatingVideoHiddenSites : []
  const hiddenSet = new Set()
  for (const entry of rawHidden) {
    const host = normalizeHost(typeof entry === 'string' ? entry : '')
    if (host) hiddenSet.add(host)
  }

  const positions = {}
  const rawPositions = stored?.floatingVideoPositions
  if (rawPositions && typeof rawPositions === 'object' && !Array.isArray(rawPositions)) {
    const entries = Object.entries(rawPositions)
    const slice = entries.length > MAX_STORED_POSITIONS ? entries.slice(-MAX_STORED_POSITIONS) : entries
    for (const [key, value] of slice) {
      const host = normalizeHost(key)
      if (!host || !value || typeof value !== 'object') continue
      positions[host] = normalizePlacement(value)
    }
  }

  return {
    enabled: stored?.floatingVideoButton !== false,
    hiddenSites: Array.from(hiddenSet).sort(),
    positions,
  }
}

/**
 * Whether the floating video button is hidden on `host`.
 * @param {string | null | undefined} host
 * @param {readonly string[] | null | undefined} hiddenSites
 * @returns {boolean}
 */
export function isFloatingVideoHidden(host, hiddenSites) {
  const normalized = normalizeHost(host)
  if (!normalized || !Array.isArray(hiddenSites)) return false
  return hiddenSites.some((entry) => normalizeHost(entry) === normalized)
}

/**
 * Returns a sorted deduplicated list with `host` added or removed.
 * @param {readonly string[] | null | undefined} hiddenSites
 * @param {string | null | undefined} host
 * @param {boolean} hide
 * @returns {string[]}
 */
export function toggleHiddenSite(hiddenSites, host, hide) {
  const set = new Set()
  if (Array.isArray(hiddenSites)) {
    for (const entry of hiddenSites) {
      const normalized = normalizeHost(entry)
      if (normalized) set.add(normalized)
    }
  }
  const target = normalizeHost(host)
  if (target) {
    if (hide) set.add(target)
    else set.delete(target)
  }
  return Array.from(set).sort()
}

/**
 * Returns the saved placement for `host`, or the default top-right corner placement.
 * @param {Record<string, unknown> | null | undefined} positions
 * @param {string | null | undefined} host
 */
export function getDomainPlacement(positions, host) {
  const normalized = normalizeHost(host)
  if (!normalized || !positions || typeof positions !== 'object') {
    return { ...DEFAULT_PLACEMENT }
  }
  const raw = positions[normalized]
  return raw && typeof raw === 'object' ? normalizePlacement(raw) : { ...DEFAULT_PLACEMENT }
}

/**
 * Saves a normalized placement for `host`, keeping at most `MAX_STORED_POSITIONS` entries (most-recent kept).
 * @param {Record<string, unknown> | null | undefined} positions
 * @param {string | null | undefined} host
 * @param {unknown} placement
 */
export function saveDomainPlacement(positions, host, placement) {
  const next = {}
  if (positions && typeof positions === 'object' && !Array.isArray(positions)) {
    for (const [key, value] of Object.entries(positions)) {
      const normalizedKey = normalizeHost(key)
      if (!normalizedKey || !value || typeof value !== 'object') continue
      next[normalizedKey] = normalizePlacement(value)
    }
  }
  const target = normalizeHost(host)
  if (target) {
    delete next[target]
    next[target] = normalizePlacement(placement)
  }
  const keys = Object.keys(next)
  if (keys.length > MAX_STORED_POSITIONS) {
    for (const staleKey of keys.slice(0, keys.length - MAX_STORED_POSITIONS)) {
      delete next[staleKey]
    }
  }
  return next
}

/**
 * Whether a `<video>` bounding rect is large enough to display the floating button.
 * @param {{ width: number, height: number } | null | undefined} rect
 * @param {number} [minWidth]
 * @param {number} [minHeight]
 * @returns {boolean}
 */
export function isEligibleVideoRect(rect, minWidth = MIN_VIDEO_WIDTH, minHeight = MIN_VIDEO_HEIGHT) {
  if (!rect) return false
  return Number(rect.width) >= minWidth && Number(rect.height) >= minHeight
}

/**
 * Computes clamped `{ left, top }` coordinates for the floating button inside both the video rect and viewport.
 * @param {{
 *   videoRect: { left: number, top: number, right: number, bottom: number, width: number, height: number },
 *   buttonWidth: number,
 *   buttonHeight: number,
 *   viewportWidth: number,
 *   viewportHeight: number,
 *   placement?: unknown,
 * }} input
 */
export function computeButtonPosition({
  videoRect,
  buttonWidth,
  buttonHeight,
  viewportWidth,
  viewportHeight,
  placement,
}) {
  const resolved = normalizePlacement(placement)
  const rectLeft = Number(videoRect?.left) || 0
  const rectTop = Number(videoRect?.top) || 0
  const rectWidth = Number(videoRect?.width) || 0
  const rectHeight = Number(videoRect?.height) || 0
  const rectRight = Number.isFinite(videoRect?.right) ? videoRect.right : rectLeft + rectWidth
  const rectBottom = Number.isFinite(videoRect?.bottom) ? videoRect.bottom : rectTop + rectHeight
  const bw = Math.max(0, Number(buttonWidth) || 0)
  const bh = Math.max(0, Number(buttonHeight) || 0)
  const vw = Math.max(0, Number(viewportWidth) || 0)
  const vh = Math.max(0, Number(viewportHeight) || 0)

  let left =
    resolved.anchorX === 'left'
      ? rectLeft + resolved.offsetX
      : rectRight - bw - resolved.offsetX
  let top =
    resolved.anchorY === 'top'
      ? rectTop + resolved.offsetY
      : rectBottom - bh - resolved.offsetY

  if (rectWidth > bw + EDGE_PADDING * 2) {
    left = Math.min(Math.max(left, rectLeft + EDGE_PADDING), rectRight - bw - EDGE_PADDING)
  }
  if (rectHeight > bh + EDGE_PADDING * 2) {
    top = Math.min(Math.max(top, rectTop + EDGE_PADDING), rectBottom - bh - EDGE_PADDING)
  }

  const maxViewportLeft = Math.max(EDGE_PADDING, vw - bw - EDGE_PADDING)
  const maxViewportTop = Math.max(EDGE_PADDING, vh - bh - EDGE_PADDING)
  left = Math.min(Math.max(left, EDGE_PADDING), maxViewportLeft)
  top = Math.min(Math.max(top, EDGE_PADDING), maxViewportTop)

  return {
    left: Math.round(left),
    top: Math.round(top),
  }
}

/**
 * Snaps a dropped pill position to the nearest corner of `videoRect` and computes non-negative offsets.
 * @param {{
 *   videoRect: { left: number, top: number, right?: number, bottom?: number, width: number, height: number },
 *   left: number,
 *   top: number,
 *   buttonWidth: number,
 *   buttonHeight: number,
 * }} input
 */
export function placementFromDrop({ videoRect, left, top, buttonWidth, buttonHeight }) {
  const rectLeft = Number(videoRect?.left) || 0
  const rectTop = Number(videoRect?.top) || 0
  const rectWidth = Number(videoRect?.width) || 0
  const rectHeight = Number(videoRect?.height) || 0
  const rectRight = Number.isFinite(videoRect?.right) ? videoRect.right : rectLeft + rectWidth
  const rectBottom = Number.isFinite(videoRect?.bottom) ? videoRect.bottom : rectTop + rectHeight
  const bw = Math.max(0, Number(buttonWidth) || 0)
  const bh = Math.max(0, Number(buttonHeight) || 0)
  const centerX = (Number(left) || 0) + bw / 2
  const centerY = (Number(top) || 0) + bh / 2
  const videoCenterX = rectLeft + rectWidth / 2
  const videoCenterY = rectTop + rectHeight / 2

  const anchorX = centerX <= videoCenterX ? 'left' : 'right'
  const anchorY = centerY <= videoCenterY ? 'top' : 'bottom'
  const offsetX = anchorX === 'left' ? (Number(left) || 0) - rectLeft : rectRight - ((Number(left) || 0) + bw)
  const offsetY = anchorY === 'top' ? (Number(top) || 0) - rectTop : rectBottom - ((Number(top) || 0) + bh)

  return normalizePlacement({ anchorX, anchorY, offsetX, offsetY })
}

function findStreamByUrl(streams, url) {
  const targetKey = normalizeStreamKey(url)
  if (!targetKey || !Array.isArray(streams)) return null
  return streams.find((stream) => normalizeStreamKey(stream?.url) === targetKey) ?? null
}

/**
 * Resolves the best download target for a hovered `<video>` element.
 * - Supported yt-dlp/gallery-dl sites always send the canonical video/page link.
 * - Other sites prefer passive MSE/fetch candidate attribution matched against captured streams,
 *   then direct non-`blob:` video sources, then the best stream for the frame/tab.
 * @param {{
 *   pageUrl?: string | null,
 *   frameUrl?: string | null,
 *   canonicalUrl?: string | null,
 *   videoSrc?: string | null,
 *   candidateUrls?: readonly string[] | null,
 *   streams?: readonly Record<string, any>[] | null,
 *   frameId?: number,
 * }} input
 */
export function resolveFloatingVideoTarget({
  pageUrl = null,
  frameUrl = null,
  canonicalUrl = null,
  videoSrc = null,
  candidateUrls = [],
  streams = [],
  frameId = -1,
} = {}) {
  const validCanonical = validHttpUrl(canonicalUrl)
  const validPage = validHttpUrl(pageUrl)
  const validFrame = validHttpUrl(frameUrl)

  if ((validPage && isSuppressedPageHost(validPage)) || (validCanonical && isSuppressedPageHost(validCanonical))) {
    const targetUrl = validCanonical || validPage
    return targetUrl ? { mode: 'page', url: targetUrl } : { mode: 'none' }
  }
  if (validFrame && isSuppressedPageHost(validFrame)) {
    const targetUrl = validCanonical || validFrame || validPage
    return targetUrl ? { mode: 'page', url: targetUrl } : { mode: 'none' }
  }

  const streamList = Array.isArray(streams) ? streams : []
  const candidates = Array.isArray(candidateUrls)
    ? candidateUrls.filter((entry) => typeof entry === 'string' && /^https?:/i.test(entry))
    : []

  let matchedDrm = null

  for (const candidateUrl of candidates) {
    const match = findStreamByUrl(streamList, candidateUrl)
    if (!match) continue
    if (!match.drm) return { mode: 'stream', stream: match }
    matchedDrm ??= match
  }

  const trimmedSrc = typeof videoSrc === 'string' ? videoSrc.trim() : ''
  if (trimmedSrc && !/^blob:/i.test(trimmedSrc)) {
    const validSrc = validHttpUrl(trimmedSrc)
    if (validSrc) {
      const match = findStreamByUrl(streamList, validSrc)
      if (match) {
        if (!match.drm) return { mode: 'stream', stream: match }
        matchedDrm ??= match
      } else {
        const direct = classifyStreamResponse({
          url: validSrc,
          statusCode: 200,
          method: 'GET',
          responseHeaders: [],
        })
        if (direct) {
          return { mode: 'direct', url: validSrc, kind: direct.kind, name: direct.name }
        }
      }
    }
  }

  const best = pickBestStreamForContext(streamList, frameId)
  if (best) {
    if (!best.drmOnly) {
      return { mode: 'stream', stream: best.stream }
    }
    return {
      mode: 'drm',
      stream: best.stream,
      drmSystem: best.stream?.drmSystem ?? null,
    }
  }

  for (const candidateUrl of candidates) {
    const validCandidate = validHttpUrl(candidateUrl)
    if (!validCandidate) continue
    const direct = classifyStreamResponse({
      url: validCandidate,
      statusCode: 200,
      method: 'GET',
      responseHeaders: [],
    })
    if (direct) {
      return { mode: 'direct', url: validCandidate, kind: direct.kind, name: direct.name }
    }
  }

  if (matchedDrm) {
    return {
      mode: 'drm',
      stream: matchedDrm,
      drmSystem: matchedDrm?.drmSystem ?? null,
    }
  }

  return { mode: 'none' }
}
