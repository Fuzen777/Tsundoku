// Pure helpers and connected-only toolbar icon progress renderer for the extension popup's Downloads tab.

export const DOWNLOAD_FILTERS = ['all', 'active', 'finished']
export const DEFAULT_DOWNLOAD_FILTER = 'all'

const STATE_LABELS = {
  downloading: 'Downloading',
  waiting: 'Waiting',
  paused: 'Paused',
  seeding: 'Seeding',
  finished: 'Finished',
  failed: 'Failed',
}

export function isDownloadActive(item) {
  return item?.state === 'downloading' || item?.state === 'waiting' || item?.state === 'paused'
}

export function isDownloadFinished(item) {
  return item?.state === 'finished' || item?.state === 'seeding'
}

export function downloadStateLabel(state) {
  return STATE_LABELS[state] ?? 'Waiting'
}

/**
 * Filters Downloads tab items by status chip (`all`, `active`, `finished`) and search query (title/site/error).
 * @param {readonly Record<string, any>[] | null | undefined} items
 * @param {{ filter?: string, query?: string }} [options]
 */
export function filterDownloads(items, { filter = DEFAULT_DOWNLOAD_FILTER, query = '' } = {}) {
  if (!Array.isArray(items)) return []
  const wanted = DOWNLOAD_FILTERS.includes(filter) ? filter : DEFAULT_DOWNLOAD_FILTER
  const needle = String(query ?? '').trim().toLowerCase()

  return items.filter((item) => {
    if (!item || typeof item !== 'object') return false
    if (wanted === 'active' && !isDownloadActive(item)) return false
    if (wanted === 'finished' && !isDownloadFinished(item)) return false
    if (needle) {
      const haystack = `${item.title ?? ''} ${item.site ?? ''} ${item.error ?? ''}`.toLowerCase()
      if (!haystack.includes(needle)) return false
    }
    return true
  })
}

export function formatBytesCompact(bytes) {
  const value = Number(bytes)
  if (!Number.isFinite(value) || value < 0) return ''
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let num = value
  let unit = 0
  while (num >= 1024 && unit < units.length - 1) {
    num /= 1024
    unit += 1
  }
  return `${unit === 0 ? Math.round(num) : num.toFixed(1)} ${units[unit]}`
}

export function formatSpeed(bytesPerSecond) {
  const value = Number(bytesPerSecond)
  if (!Number.isFinite(value) || value <= 0) return ''
  return `${formatBytesCompact(value)}/s`
}

export function formatSizeProgress(item) {
  const parts = []
  const done = Number(item?.downloadedBytes)
  const total = Number(item?.totalBytes)
  const hasDone = Number.isFinite(done) && done >= 0 && item?.downloadedBytes !== null && item?.downloadedBytes !== undefined
  const hasTotal = Number.isFinite(total) && total > 0
  if (hasDone && hasTotal) {
    parts.push(`${formatBytesCompact(done)} / ${formatBytesCompact(total)}`)
  } else if (hasTotal) {
    parts.push(formatBytesCompact(total))
  } else if (hasDone && done > 0) {
    parts.push(formatBytesCompact(done))
  }
  const pct = Number(item?.percent)
  if (Number.isFinite(pct) && item?.percent !== null && item?.percent !== undefined) {
    parts.push(`${Math.round(Math.min(100, Math.max(0, pct)))}%`)
  }
  const speed = formatSpeed(item?.speed)
  if (speed) parts.push(speed)
  return parts.join(' · ')
}

/**
 * Returns the action keys available for a Downloads tab row based on its current state.
 * @param {Record<string, any>} item
 * @returns {string[]}
 */
export function availableRowActions(item) {
  const state = item?.state
  const actions = []
  if (state === 'downloading' || state === 'waiting' || state === 'seeding') {
    actions.push('pause')
  } else if (state === 'paused') {
    actions.push('resume')
  } else if (state === 'failed') {
    actions.push('retry')
  } else if (state === 'finished' && item?.kind === 'torrent') {
    actions.push('resume')
  }
  if (state !== 'finished' && state !== 'seeding') {
    actions.push('cancel')
  }
  if (item?.canShowInFolder && (state === 'finished' || state === 'seeding')) {
    actions.push('showInFolder')
  }
  actions.push('openInApp')
  return actions
}

/** The sizes browsers ask for, from 16 px at 100% to 32 px at 200%, so none is shrunk or enlarged. */
const TOOLBAR_ICON_SIZES = [16, 20, 24, 32, 40, 48]
/** The app icon's own colors, as in icon.svg, and the color of a failure on dark. */
const RING_COLOR = '#79b4da'
const RING_TRACK_COLOR = '#404040'
const RING_FAILED_COLOR = '#ff6467'

/**
 * Reads the extension's own icon, to draw on. Only a page can read an SVG (Firefox's background is one); Chromium's
 * background is a worker, and its icons are PNGs.
 * @param {string | Record<string, string>} defaultIcon the manifest's `action.default_icon`
 * @param {(path: string) => string} getUrl
 */
export async function loadToolbarIcon(defaultIcon, getUrl) {
  const largest = typeof defaultIcon === 'string' ? defaultIcon : Object.entries(defaultIcon).sort(([a], [b]) => b - a)[0][1]
  const url = getUrl(largest)
  if (typeof globalThis.Image === 'function') {
    const image = new globalThis.Image()
    image.src = url
    await image.decode()
    return image
  }
  return globalThis.createImageBitmap(await (await fetch(url)).blob())
}

/** The icon at one size, its edge a ring that fills clockwise from the top. */
function drawProgressIcon(icon, size, percent, failed) {
  const context = new globalThis.OffscreenCanvas(size, size).getContext('2d')
  context.imageSmoothingQuality = 'high'
  context.drawImage(icon, 0, 0, size, size)

  const width = Math.max(2, Math.round(size * 0.09))
  const start = width / 2
  const end = size - start
  const middle = size / 2
  const radius = size * 0.24
  context.beginPath()
  context.moveTo(middle, start)
  context.arcTo(end, start, end, end, radius)
  context.arcTo(end, end, start, end, radius)
  context.arcTo(start, end, start, start, radius)
  context.arcTo(start, start, end, start, radius)
  context.closePath()
  context.lineWidth = width
  context.strokeStyle = RING_TRACK_COLOR
  context.stroke()

  const length = 4 * (end - start) - 8 * radius + 2 * Math.PI * radius
  const known = typeof percent === 'number' && Number.isFinite(percent)
  // While no size is known, a short piece in the middle of the top.
  const filled = length * (known ? Math.max(0, Math.min(100, percent)) / 100 : 0.2)
  if (filled > 0) {
    context.strokeStyle = failed ? RING_FAILED_COLOR : RING_COLOR
    context.setLineDash([filled, length])
    context.lineDashOffset = known ? 0 : filled / 2
    context.stroke()
    if (!known) {
      // The dash starts before the path does, so its first half is at the path's end.
      context.lineDashOffset = filled / 2 - length
      context.stroke()
    }
  }
  return context.getImageData(0, 0, size, size)
}

/**
 * The toolbar icon while Tsundoku is downloading, by size, for `action.setIcon`. `null` when it can't be drawn.
 * @param {{ icon: CanvasImageSource, percent?: number | null, failed?: boolean }} input
 * @returns {Record<number, ImageData> | null}
 */
export function renderProgressIcons({ icon, percent = null, failed = false }) {
  if (typeof globalThis.OffscreenCanvas !== 'function') return null
  try {
    return Object.fromEntries(TOOLBAR_ICON_SIZES.map((size) => [size, drawProgressIcon(icon, size, percent, failed)]))
  } catch {
    return null
  }
}
