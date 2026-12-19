// Pure helpers and connected-only toolbar icon progress renderer for the extension popup's Downloads tab.

export const DOWNLOAD_FILTERS = ['all', 'active', 'finished']
export const DEFAULT_DOWNLOAD_FILTER = 'all'

const ACCENT_HEX = {
  indigo: '#236e98',
  teal: '#167570',
  green: '#2f7536',
  amber: '#8f5c00',
  rose: '#a03652',
  purple: '#6243a8',
}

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

export function accentColorForAppearance(appearance) {
  if (appearance?.accent === 'custom' && typeof appearance?.customAccent === 'string') {
    const trimmed = appearance.customAccent.trim()
    if (/^#[0-9a-f]{6}$/i.test(trimmed)) return trimmed
  }
  return ACCENT_HEX[appearance?.accent] ?? ACCENT_HEX.indigo
}

/**
 * Renders a subtle 32x32 toolbar icon with a bottom progress track while Tsundoku is actively downloading.
 * Returns `null` when OffscreenCanvas / 2D context is unavailable (e.g. Node unit tests).
 * @param {{ percent?: number | null, failed?: boolean, accentColor?: string, size?: number }} input
 */
export function renderProgressIconImageData({ percent = null, failed = false, accentColor = '#236e98', size = 32 } = {}) {
  if (typeof globalThis.OffscreenCanvas !== 'function') return null
  let canvas
  let ctx
  try {
    canvas = new globalThis.OffscreenCanvas(size, size)
    ctx = canvas.getContext('2d')
  } catch {
    return null
  }
  if (!ctx) return null

  ctx.clearRect(0, 0, size, size)

  // Compact rounded square mark mirroring icon.svg.
  const pad = Math.round(size * 0.08)
  const boxSize = size - pad * 2
  const radius = Math.round(size * 0.19)
  ctx.beginPath()
  ctx.moveTo(pad + radius, pad)
  ctx.arcTo(pad + boxSize, pad, pad + boxSize, pad + boxSize, radius)
  ctx.arcTo(pad + boxSize, pad + boxSize, pad, pad + boxSize, radius)
  ctx.arcTo(pad, pad + boxSize, pad, pad, radius)
  ctx.arcTo(pad, pad, pad + boxSize, pad, radius)
  ctx.closePath()
  ctx.fillStyle = failed ? '#b3261e' : accentColor
  ctx.fill()

  // Down arrow silhouette.
  const mid = size / 2
  ctx.strokeStyle = '#ffffff'
  ctx.lineWidth = Math.max(2, size * 0.09)
  ctx.lineCap = 'round'
  ctx.lineJoin = 'round'
  ctx.beginPath()
  ctx.moveTo(mid, size * 0.24)
  ctx.lineTo(mid, size * 0.56)
  ctx.moveTo(size * 0.34, size * 0.43)
  ctx.lineTo(mid, size * 0.58)
  ctx.lineTo(size * 0.66, size * 0.43)
  ctx.stroke()

  // Bottom progress track and fill bar.
  const barX = size * 0.18
  const barY = size * 0.72
  const barW = size * 0.64
  const barH = Math.max(3, Math.round(size * 0.11))
  ctx.fillStyle = 'rgba(255, 255, 255, 0.32)'
  ctx.fillRect(barX, barY, barW, barH)

  const clamped =
    typeof percent === 'number' && Number.isFinite(percent) ? Math.max(0, Math.min(100, percent)) : null
  ctx.fillStyle = '#ffffff'
  if (clamped !== null) {
    const fillW = Math.max(barH, Math.round((barW * clamped) / 100))
    ctx.fillRect(barX, barY, fillW, barH)
  } else {
    ctx.fillRect(barX + barW * 0.22, barY, barW * 0.56, barH)
  }

  return ctx.getImageData(0, 0, size, size)
}
