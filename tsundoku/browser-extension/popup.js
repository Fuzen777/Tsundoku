// The popup: live theme/accent sync, shared 4-tab shell (Overview, Downloads, Images, Streams), connection status pill,
// capture controls, live Downloads + Torrents monitor, on-demand bulk image scanner with package grouping,
// Detected Videos, Page Restyling, and latest verdicts.

import { isOlderVersion, recordSentence } from './confirmations.js'
import {
  DEFAULT_DOWNLOAD_FILTER,
  DOWNLOAD_FILTERS,
  availableRowActions,
  downloadStateLabel,
  filterDownloads,
  formatSizeProgress,
} from './downloads.js'
import {
  DEFAULT_MIN_DIMENSION,
  IMAGE_FORMATS,
  MIN_DIMENSION_PRESETS,
  clearVisibleSelection,
  dedupeScannedImages,
  filterScannedImages,
  formatDimensions,
  invertVisibleSelection,
  selectAllVisible,
  toggleImageSelection,
} from './images.js'
import {
  RESTYLE_STORAGE_KEYS,
  describeWorkCount,
  hidesDownloaded,
  isSiteListed,
  normalizeHost,
  normalizeRestyleSettings,
  storedHiding,
  toggleListedSite,
} from './restyle.js'
import { STREAM_STORAGE_KEYS, formatStreamBadge, normalizeStreamSettings } from './streams.js'
import {
  APPEARANCE_STORAGE_KEY,
  THEME_OVERRIDE_STORAGE_KEY,
  appearanceFromSearch,
  applyAppearanceToRoot,
  normalizeAppearance,
  normalizeThemeOverride,
  themeOverrideFromSearch,
} from './theme.js'
import {
  FLOATING_VIDEO_STORAGE_KEYS,
  isFloatingVideoHidden,
  normalizeFloatingVideoSettings,
  toggleHiddenSite,
} from './videoButton.js'

const extBrowser = typeof globalThis.browser !== 'undefined' ? globalThis.browser : null
const SHOWN = 12

function makeSampleThumbUrl(colorA, colorB, label) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 120"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="${colorA}"/><stop offset="100%" stop-color="${colorB}"/></linearGradient></defs><rect width="160" height="120" fill="url(#g)"/><text x="80" y="65" text-anchor="middle" fill="#ffffff" font-family="Segoe UI, sans-serif" font-size="14" font-weight="600">${label}</text></svg>`
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`
}

const PREVIEW_SAMPLE_IMAGES = [
  {
    url: 'https://images.example.com/photos/sunset-ridge.jpg',
    previewUrl: makeSampleThumbUrl('#7c2d12', '#d97706', 'JPG 1920'),
    name: 'sunset-ridge.jpg',
    alt: 'Sunset Ridge',
    host: 'images.example.com',
    format: 'jpg',
    width: 1920,
    height: 1080,
  },
  {
    url: 'https://images.example.com/art/diagram-v2.png',
    previewUrl: makeSampleThumbUrl('#1e3a8a', '#0284c7', 'PNG 1200'),
    name: 'diagram-v2.png',
    alt: 'Architecture Diagram',
    host: 'images.example.com',
    format: 'png',
    width: 1200,
    height: 900,
  },
  {
    url: 'https://cdn.example.org/assets/coastal-mist.webp',
    previewUrl: makeSampleThumbUrl('#065f46', '#10b981', 'WebP 800'),
    name: 'coastal-mist.webp',
    alt: 'Coastal Mist',
    host: 'cdn.example.org',
    format: 'webp',
    width: 800,
    height: 600,
  },
  {
    url: 'https://cdn.example.org/loops/wave.gif',
    previewUrl: makeSampleThumbUrl('#581c87', '#9333ea', 'GIF 480'),
    name: 'wave.gif',
    alt: 'Wave Animation',
    host: 'cdn.example.org',
    format: 'gif',
    width: 480,
    height: 360,
  },
  {
    url: 'https://images.example.com/wallpapers/aurora.avif',
    previewUrl: makeSampleThumbUrl('#0f172a', '#0f766e', 'AVIF 2560'),
    name: 'aurora.avif',
    alt: 'Aurora Wallpaper',
    host: 'images.example.com',
    format: 'avif',
    width: 2560,
    height: 1440,
  },
  {
    url: 'https://images.example.com/ui/tiny-badge.png',
    previewUrl: makeSampleThumbUrl('#3f3f46', '#71717a', '48px'),
    name: 'tiny-badge.png',
    alt: 'Tiny UI Icon',
    host: 'images.example.com',
    format: 'png',
    width: 48,
    height: 48,
  },
]

let currentHost = ''
let currentPageTitle = ''
let currentPageUrl = ''
let currentPausedSites = []
let currentHiding = { hideMode: 'whitelist', hideSites: [], hideExceptSites: [] }
let currentRestyleEnabled = false
/** How many works the page links to, and how many are downloaded, or `null` while it isn't restyled. */
let currentWorkCount = null
let currentHiddenVideoSites = []
let currentTabId = -1
let currentAppConnected = false

let imagesScanned = false
let imagesScanning = false
let imagesScanError = ''
let scannedImages = []
let selectedImageUrls = new Set()
let imageFilters = {
  query: '',
  format: 'all',
  minDimension: DEFAULT_MIN_DIMENSION,
}
let packageNameEdited = false

let downloadsSnapshot = null
let downloadsFilter = DEFAULT_DOWNLOAD_FILTER
let downloadsQuery = ''
let armedCancelKey = null
let armedCancelTimer = null
let downloadsFeedbackTimer = null

const PREVIEW_DOWNLOADS_SNAPSHOT = {
  items: [
    {
      id: 101,
      kind: 'download',
      title: 'Mountain Timelapse (1080p).mkv',
      site: 'YouTube',
      state: 'downloading',
      percent: 64,
      downloadedBytes: 128 * 1024 * 1024,
      totalBytes: 200 * 1024 * 1024,
      speed: 8.4 * 1024 * 1024,
      error: null,
      addedAt: Math.floor(Date.now() / 1000) - 90,
      canShowInFolder: false,
    },
    {
      id: 202,
      kind: 'torrent',
      title: 'Blender Open Movie Archive.iso',
      site: 'tracker.example.org',
      state: 'paused',
      percent: 42,
      downloadedBytes: 420 * 1024 * 1024,
      totalBytes: 1000 * 1024 * 1024,
      speed: null,
      error: null,
      addedAt: Math.floor(Date.now() / 1000) - 240,
      canShowInFolder: false,
    },
    {
      id: 103,
      kind: 'download',
      title: 'Design System Assets.zip',
      site: 'Direct',
      state: 'finished',
      percent: 100,
      downloadedBytes: 54 * 1024 * 1024,
      totalBytes: 54 * 1024 * 1024,
      speed: null,
      error: null,
      addedAt: Math.floor(Date.now() / 1000) - 600,
      canShowInFolder: true,
    },
    {
      id: 104,
      kind: 'download',
      title: 'Expired CDN Clip.mp4',
      site: 'cdn.example.net',
      state: 'failed',
      percent: 18,
      downloadedBytes: 9 * 1024 * 1024,
      totalBytes: 50 * 1024 * 1024,
      speed: null,
      error: 'Link expired (HTTP 410).',
      addedAt: Math.floor(Date.now() / 1000) - 420,
      canShowInFolder: false,
    },
  ],
  activeCount: 2,
  pausedEverything: false,
  overallPercent: 64,
  hasFailed: true,
}

const standalonePreviewState = {
  enabled: true,
  take: true,
  hold: true,
  confirmInPage: true,
  detectStreams: true,
  floatingVideoButton: true,
  floatingVideoHiddenSites: [],
  tabId: 1,
  canSendPage: true,
  currentHost: 'example.com',
  pageTitle: 'Example Gallery Page',
  pageUrl: 'https://example.com/gallery',
  streamsSuppressed: false,
  streamsSuppressedCount: 0,
  streams: [
    {
      id: 'preview-1',
      kind: 'hls',
      container: 'm3u8',
      name: '1080p HLS Master Playlist',
      resolution: '1920x1080',
      size: null,
      drm: false,
    },
  ],
  restyleEnabled: true,
  restylePausedSites: [],
  restyleHideMode: 'whitelist',
  restyleHideSites: [],
  restyleHideExceptSites: [],
  workCount: { downloaded: 18, total: 42 },
  appearance: appearanceFromSearch(globalThis.location?.search ?? '') ?? normalizeAppearance(null),
  themeOverride: themeOverrideFromSearch(globalThis.location?.search ?? '') ?? normalizeThemeOverride(null),
  app: { version: '0.3.1', extension: '0.5.17', take: true },
  appError: null,
  downloadsSnapshot: PREVIEW_DOWNLOADS_SNAPSHOT,
  version: '0.5.17',
  records: [
    { at: Date.now() - 120000, kind: 'taken', name: 'Sample_Archive.zip' },
    { at: Date.now() - 60000, kind: 'sent', name: 'Mountain Timelapse (1080p)', outcome: 'pending' },
    { at: Date.now() - 15000, kind: 'duplicate', name: 'Repeat_Guide.pdf' },
  ],
}

let currentSyncedAppearance = standalonePreviewState.appearance
let currentThemeOverride = standalonePreviewState.themeOverride

applyAppearanceToRoot(document.documentElement, currentSyncedAppearance, currentThemeOverride)

function outcomeText(reply) {
  if (!reply?.ok) return reply?.error || "Couldn't send page."
  if (reply.outcome === 'torrents') return 'Sent to Torrents.'
  if (reply.outcome === 'pending') return 'Sent to Pending.'
  if (reply.outcome === 'alreadyHere') return 'Already in Tsundoku.'
  return 'Nothing to download found on this link.'
}

function verdictTone(record) {
  if (record?.kind === 'taken' || record?.kind === 'adopted' || record?.kind === 'sent') return 'success'
  if (record?.kind === 'duplicate') return 'warning'
  if (record?.kind === 'wouldTake' || record?.kind === 'magnet') return 'info'
  return 'neutral'
}

function updateModeHint(enabled) {
  const modesHint = document.getElementById('modes-hint')
  if (!modesHint) return
  modesHint.textContent = enabled
    ? 'Send downloads from this browser to Tsundoku.'
    : "Paused in this browser. Tsundoku isn't told about downloads."
}

function updateStatusPill(state) {
  const pill = document.getElementById('status-pill')
  const pillText = document.getElementById('status-pill-text')
  if (!pill || !pillText) return
  if (!state.enabled) {
    pill.setAttribute('data-tone', 'paused')
    pillText.textContent = 'Paused'
    return
  }
  if (state.app) {
    pill.setAttribute('data-tone', 'connected')
    pillText.textContent = 'Connected'
    return
  }
  pill.setAttribute('data-tone', 'offline')
  pillText.textContent = 'Disconnected'
}

function switchTab(nextTab) {
  for (const button of document.querySelectorAll('.popup-tab')) {
    const selected = button.dataset.tab === nextTab
    button.setAttribute('aria-selected', selected ? 'true' : 'false')
  }
  for (const panel of ['overview', 'downloads', 'images', 'streams']) {
    const el = document.getElementById(`panel-${panel}`)
    if (el) el.hidden = panel !== nextTab
  }
  if (nextTab === 'images' && !imagesScanned && !imagesScanning) {
    void scanImages()
  }
}

function updateDownloadsBadge() {
  const badge = document.getElementById('tab-downloads-badge')
  if (!badge) return
  const count = currentAppConnected ? Number(downloadsSnapshot?.activeCount) || 0 : 0
  if (count <= 0) {
    badge.hidden = true
    return
  }
  badge.hidden = false
  badge.textContent = String(count)
}

function updateImagesBadge() {
  const badge = document.getElementById('tab-images-badge')
  if (!badge) return
  if (!imagesScanned || scannedImages.length === 0) {
    badge.hidden = true
    return
  }
  badge.hidden = false
  badge.textContent = String(scannedImages.length)
}

function updateStreamsBadge(state) {
  const badge = document.getElementById('tab-streams-badge')
  if (!badge) return
  const count = state.streamsSuppressed
    ? Number(state.streamsSuppressedCount) || 0
    : Array.isArray(state.streams)
      ? state.streams.length
      : 0
  if (state.detectStreams === false || count <= 0) {
    badge.hidden = true
    return
  }
  badge.hidden = false
  badge.textContent = String(count)
}

function show(state) {
  if (state.appearance) {
    currentSyncedAppearance = normalizeAppearance(state.appearance)
  }
  if (state.themeOverride !== undefined) {
    currentThemeOverride = normalizeThemeOverride(state.themeOverride)
  }
  applyAppearanceToRoot(document.documentElement, currentSyncedAppearance, currentThemeOverride)

  const versionChip = document.getElementById('app-version')
  if (versionChip) {
    versionChip.textContent = state.version ? `Extension ${state.version}` : 'Extension'
  }
  currentAppConnected = Boolean(state.app)
  updateStatusPill(state)

  const app = document.getElementById('app')
  const modeHint = document.getElementById('mode-hint')
  const sendRow = document.getElementById('send-row')
  const sendButton = document.getElementById('send-page')
  if (state.app) {
    app.textContent = `Tsundoku ${state.app.version} answers.`
    app.className = 'status-text'
    modeHint.hidden = false
    if (state.take) {
      modeHint.textContent = 'Taking downloads (Settings → Browser).'
    } else if (state.hold) {
      modeHint.textContent = 'Taking by rules only.'
    } else {
      modeHint.textContent =
        'Looking only — turn on Take Browser Downloads in Settings → Browser to take downloads.'
    }
    const showSend = Boolean(state.canSendPage)
    if (sendRow) sendRow.hidden = !showSend
    sendButton.hidden = !showSend
    sendButton.disabled = false
  } else {
    const why = state.appError ? ` (${state.appError})` : ''
    app.textContent = `Tsundoku doesn't answer${why}. Open Tsundoku, then try again.`
    app.className = 'status-text problem'
    modeHint.hidden = true
    if (sendRow) sendRow.hidden = true
    sendButton.hidden = true
  }

  const update = document.getElementById('update')
  const updateDetail = document.getElementById('update-detail')
  const shipped = state.app?.extension
  const outdated = Boolean(shipped && isOlderVersion(state.version, shipped))
  if (update && updateDetail) {
    update.hidden = !outdated
    updateDetail.textContent = outdated
      ? `Installed ${state.version} → ${shipped}. Open Tsundoku's Settings → Browser & Capture to install the updated file.`
      : ''
  }

  const isEnabled = state.enabled !== false
  const value = isEnabled ? 'on' : 'off'
  for (const input of document.querySelectorAll('input[name="enabled"]')) input.checked = input.value === value
  updateModeHint(isEnabled)

  const confirmToggle = document.getElementById('confirm-in-page')
  if (confirmToggle) confirmToggle.checked = state.confirmInPage !== false
  const detectToggle = document.getElementById('detect-streams')
  if (detectToggle) detectToggle.checked = state.detectStreams !== false

  if (typeof state.tabId === 'number') currentTabId = state.tabId
  if (typeof state.currentHost === 'string') currentHost = normalizeHost(state.currentHost)
  if (typeof state.pageTitle === 'string') currentPageTitle = state.pageTitle
  if (typeof state.pageUrl === 'string') currentPageUrl = state.pageUrl
  const pkgInput = document.getElementById('images-package-name')
  if (pkgInput && !packageNameEdited && !pkgInput.value && currentPageTitle) {
    pkgInput.value = currentPageTitle
  }

  showStreams(state)
  updateStreamsBadge(state)
  if ('downloadsSnapshot' in state) {
    downloadsSnapshot = state.downloadsSnapshot ?? null
  }
  updateDownloadsBadge()
  renderDownloads()
  updateImagesSendButton()
  showFloatingVideoControls({
    enabled: state.floatingVideoButton !== false,
    hiddenSites: Array.isArray(state.floatingVideoHiddenSites)
      ? state.floatingVideoHiddenSites
      : currentHiddenVideoSites,
  })
  showRestyleControls({
    enabled: state.restyleEnabled === true,
    pausedSites: Array.isArray(state.restylePausedSites) ? state.restylePausedSites : currentPausedSites,
    ...(Array.isArray(state.restyleHideSites) ? hidingOf(normalizeRestyleSettings(state)) : currentHiding),
  })
  void refreshWorkCount()

  const latest = document.getElementById('latest')
  const latestCount = document.getElementById('latest-count')
  latest.replaceChildren()
  const recent = (Array.isArray(state.records) ? state.records : [])
    .map((entry) => ({ entry, line: recordSentence(entry) }))
    .filter((item) => Boolean(item.line))
    .slice(-SHOWN)
    .reverse()
  if (latestCount) {
    latestCount.textContent = recent.length > 0 ? String(recent.length) : ''
  }
  if (recent.length === 0) {
    const empty = document.createElement('li')
    empty.className = 'latest-empty'
    empty.textContent = 'Nothing yet.'
    latest.append(empty)
  } else {
    for (const { entry, line } of recent) {
      const item = document.createElement('li')
      item.className = 'latest-item'
      item.setAttribute('data-tone', verdictTone(entry))
      const dot = document.createElement('span')
      dot.className = 'latest-dot'
      dot.setAttribute('aria-hidden', 'true')
      const text = document.createElement('span')
      text.textContent = line
      item.append(dot, text)
      latest.append(item)
    }
  }
}

function showStreams(state) {
  const empty = document.getElementById('streams-empty')
  const suppressedNote = document.getElementById('streams-suppressed')
  const revealRow = document.getElementById('reveal-row')
  const revealButton = document.getElementById('reveal-streams')
  const list = document.getElementById('streams-list')
  if (!suppressedNote || !revealButton || !list) return

  const streams = Array.isArray(state.streams) ? state.streams : []
  const suppressed = state.streamsSuppressed === true
  const suppressedCount = Number(state.streamsSuppressedCount) || 0

  if (state.detectStreams === false) {
    if (empty) {
      empty.hidden = false
      empty.textContent = 'Video stream detection is off.'
    }
    suppressedNote.hidden = true
    if (revealRow) revealRow.hidden = true
    revealButton.hidden = true
    list.replaceChildren()
    return
  }

  if (suppressed) {
    if (empty) empty.hidden = true
    suppressedNote.hidden = false
    suppressedNote.textContent = currentHost
      ? `Quiet on ${currentHost} — use Send This Page.`
      : 'Quiet on this site — use Send This Page.'
    if (revealRow) revealRow.hidden = suppressedCount === 0
    revealButton.hidden = suppressedCount === 0
    revealButton.disabled = false
    revealButton.textContent = suppressedCount > 0 ? `Show Raw Streams (${suppressedCount})` : 'Show Raw Streams'
    list.replaceChildren()
    return
  }

  suppressedNote.hidden = true
  if (revealRow) revealRow.hidden = true
  revealButton.hidden = true
  list.replaceChildren()

  if (streams.length === 0) {
    if (empty) {
      empty.hidden = false
      empty.textContent = 'No video streams detected on this page.'
    }
    return
  }
  if (empty) empty.hidden = true

  const result = document.getElementById('stream-result')
  for (const stream of streams) {
    const item = document.createElement('li')
    item.className = 'stream-row'

    const title = document.createElement('span')
    title.className = 'stream-title'
    title.textContent = stream.name || 'Video Stream'

    const meta = document.createElement('span')
    meta.className = stream.drm ? 'stream-meta stream-drm' : 'stream-meta'
    meta.textContent = formatStreamBadge(stream)

    const actions = document.createElement('div')
    actions.className = 'stream-actions'
    const button = document.createElement('button')
    button.type = 'button'
    button.className = 'ts-btn ts-btn-secondary ts-btn-sm'
    button.textContent = stream.drm ? 'DRM Unsupported' : 'Try This Video'
    button.disabled = Boolean(stream.drm) || !state.app
    if (!stream.drm) {
      button.addEventListener('click', async () => {
        if (!extBrowser?.runtime) {
          if (result) {
            result.hidden = false
            result.textContent = 'Sent to Pending.'
          }
          return
        }
        button.disabled = true
        const reply = await extBrowser.runtime
          .sendMessage({ type: 'sendStream', tabId: currentTabId, streamId: stream.id })
          .catch((error) => ({ ok: false, error: error?.message ?? 'Failed' }))
        if (result) {
          result.hidden = false
          result.textContent = outcomeText(reply)
        }
        button.disabled = false
        const refreshed = await extBrowser.runtime.sendMessage({ type: 'state' }).catch(() => null)
        if (refreshed) show(refreshed)
      })
    }
    actions.append(button)
    item.append(title, meta, actions)
    list.append(item)
  }
}

function visibleImages() {
  return filterScannedImages(scannedImages, imageFilters)
}

function updateImagesSendButton() {
  const sendBtn = document.getElementById('images-send')
  if (!sendBtn) return
  const count = selectedImageUrls.size
  sendBtn.textContent = `Send to Pending (${count})`
  sendBtn.disabled = count === 0 || !currentAppConnected
}

function renderFilterChips() {
  const formatWrap = document.getElementById('images-format-chips')
  if (formatWrap) {
    formatWrap.replaceChildren()
    for (const fmt of IMAGE_FORMATS) {
      const chip = document.createElement('button')
      chip.type = 'button'
      chip.className = 'filter-chip'
      chip.setAttribute('aria-pressed', imageFilters.format === fmt ? 'true' : 'false')
      chip.textContent = fmt === 'all' ? 'All' : fmt === 'webp' ? 'WebP' : fmt.toUpperCase()
      chip.addEventListener('click', () => {
        imageFilters.format = fmt
        renderFilterChips()
        renderImagesGrid()
      })
      formatWrap.append(chip)
    }
  }

  const sizeWrap = document.getElementById('images-size-chips')
  if (sizeWrap) {
    sizeWrap.replaceChildren()
    for (const preset of MIN_DIMENSION_PRESETS) {
      const chip = document.createElement('button')
      chip.type = 'button'
      chip.className = 'filter-chip'
      chip.setAttribute('aria-pressed', imageFilters.minDimension === preset ? 'true' : 'false')
      chip.textContent = preset === 0 ? 'All Sizes' : `>= ${preset}px`
      chip.addEventListener('click', () => {
        imageFilters.minDimension = preset
        renderFilterChips()
        renderImagesGrid()
      })
      sizeWrap.append(chip)
    }
  }
}

function renderImagesGrid() {
  const empty = document.getElementById('images-empty')
  const grid = document.getElementById('images-grid')
  const countEl = document.getElementById('images-count')
  if (!empty || !grid) return

  const shown = visibleImages()
  if (countEl) {
    countEl.textContent = `${shown.length} Shown · ${selectedImageUrls.size} Selected`
  }
  updateImagesSendButton()

  if (imagesScanning) {
    empty.hidden = false
    empty.textContent = 'Scanning images on this page…'
    grid.hidden = true
    grid.replaceChildren()
    return
  }

  if (imagesScanError) {
    empty.hidden = false
    empty.textContent = imagesScanError
    grid.hidden = true
    grid.replaceChildren()
    return
  }

  if (shown.length === 0) {
    empty.hidden = false
    empty.textContent =
      scannedImages.length === 0 ? 'No downloadable images found on this page.' : 'No images match the current filters.'
    grid.hidden = true
    grid.replaceChildren()
    return
  }

  empty.hidden = true
  grid.hidden = false
  grid.replaceChildren()

  for (const item of shown) {
    const selected = selectedImageUrls.has(item.url)
    const tile = document.createElement('button')
    tile.type = 'button'
    tile.className = 'image-tile'
    tile.setAttribute('data-selected', selected ? 'true' : 'false')
    tile.setAttribute('title', item.alt || item.name || item.url)

    const thumbBox = document.createElement('div')
    thumbBox.className = 'image-thumb-box'
    const img = document.createElement('img')
    img.src = item.previewUrl || item.url
    img.alt = item.alt || item.name || ''
    img.loading = 'lazy'
    img.decoding = 'async'
    const check = document.createElement('span')
    check.className = 'image-check'
    check.setAttribute('aria-hidden', 'true')
    check.textContent = selected ? '✓' : ''
    thumbBox.append(img, check)

    const meta = document.createElement('div')
    meta.className = 'image-meta'
    const dimText = document.createElement('span')
    dimText.textContent = formatDimensions(item.width, item.height) || '—'
    const extText = document.createElement('span')
    extText.className = 'image-meta-ext'
    extText.textContent = item.format && item.format !== 'other' ? item.format : 'img'
    meta.append(dimText, extText)

    tile.append(thumbBox, meta)
    tile.addEventListener('click', () => {
      selectedImageUrls = toggleImageSelection(selectedImageUrls, item.url)
      renderImagesGrid()
    })
    grid.append(tile)
  }
}

async function scanImages() {
  imagesScanning = true
  imagesScanError = ''
  renderImagesGrid()
  const result = document.getElementById('images-result')
  if (result) result.hidden = true

  if (!extBrowser?.runtime) {
    scannedImages = PREVIEW_SAMPLE_IMAGES.slice()
    imagesScanned = true
    imagesScanning = false
    updateImagesBadge()
    renderImagesGrid()
    return
  }

  const reply = await extBrowser.runtime
    .sendMessage({ type: 'scanTabImages', tabId: currentTabId })
    .catch((error) => ({ ok: false, error: error?.message ?? 'Could not scan images.', images: [] }))
  imagesScanning = false
  imagesScanned = true
  if (!reply?.ok) {
    imagesScanError = reply?.error || "This page can't be scanned for images."
    scannedImages = []
    selectedImageUrls = new Set()
    updateImagesBadge()
    renderImagesGrid()
    return
  }
  if (reply.pageUrl) currentPageUrl = reply.pageUrl
  if (reply.pageTitle) {
    currentPageTitle = reply.pageTitle
    const pkgInput = document.getElementById('images-package-name')
    if (pkgInput && !packageNameEdited) pkgInput.value = currentPageTitle
  }
  scannedImages = dedupeScannedImages(reply.images ?? [])
  const validUrls = new Set(scannedImages.map((img) => img.url))
  selectedImageUrls = new Set(Array.from(selectedImageUrls).filter((url) => validUrls.has(url)))
  updateImagesBadge()
  renderImagesGrid()
}

function showFloatingVideoControls({ enabled, hiddenSites }) {
  currentHiddenVideoSites = Array.isArray(hiddenSites) ? hiddenSites : []
  const isEnabled = enabled !== false
  const toggle = document.getElementById('floating-video-button')
  if (toggle) toggle.checked = isEnabled
  const siteRow = document.getElementById('floating-video-site-row')
  const hideToggle = document.getElementById('floating-video-hide-site')
  const hostLabel = document.getElementById('floating-video-site-host')
  if (siteRow && hideToggle && hostLabel) {
    if (currentHost && isEnabled) {
      siteRow.hidden = false
      hostLabel.textContent = currentHost
      hideToggle.checked = isFloatingVideoHidden(currentHost, currentHiddenVideoSites)
    } else {
      siteRow.hidden = true
      hostLabel.textContent = ''
      hideToggle.checked = false
    }
  }
}

/** How often the popup asks the page again, as it may still be loading or change. */
const COUNT_EVERY_MS = 1000
let workCountTimer = null

/** Asks the page how many of its works are downloaded, for as long as the popup is open. */
async function refreshWorkCount() {
  clearTimeout(workCountTimer)
  if (!extBrowser?.tabs?.sendMessage) {
    currentWorkCount = standalonePreviewState.workCount
  } else if (currentTabId >= 0) {
    currentWorkCount = await extBrowser.tabs
      .sendMessage(currentTabId, { type: 'countWorks' }, { frameId: 0 })
      .then((count) => (typeof count?.downloaded === 'number' ? count : null))
      .catch(() => null)
    clearTimeout(workCountTimer)
    workCountTimer = setTimeout(refreshWorkCount, COUNT_EVERY_MS)
  }
  showWorkCount()
}

/** Shown while the page is restyled, once it has works to count, or to take the site off the list in use. */
function showWorkCount() {
  const row = document.getElementById('restyle-hide-row')
  const title = document.getElementById('restyle-work-count')
  const toggle = document.getElementById('restyle-hide-site')
  if (!row || !title || !toggle) return
  const hides = hidesDownloaded(currentHiding, currentHost)
  const { hideMode, hideSites, hideExceptSites } = currentHiding
  const isListed = isSiteListed(currentHost, hideMode === 'blacklist' ? hideExceptSites : hideSites)
  const restyled = currentRestyleEnabled && Boolean(currentHost) && !isSiteListed(currentHost, currentPausedSites)
  const hasWorks = currentWorkCount?.downloaded > 0 || currentWorkCount?.total > 0
  row.hidden = !restyled || !currentWorkCount || !(hasWorks || isListed)
  title.textContent = describeWorkCount(currentWorkCount)
  toggle.checked = hides
}

function hidingOf({ hideMode, hideSites, hideExceptSites }) {
  return { hideMode, hideSites, hideExceptSites }
}

function showRestyleControls({ enabled, pausedSites, ...hiding }) {
  currentPausedSites = Array.isArray(pausedSites) ? pausedSites : []
  currentHiding = hidingOf(hiding)
  currentRestyleEnabled = enabled === true
  showWorkCount()
  const restyleToggle = document.getElementById('restyle-enabled')
  if (restyleToggle) restyleToggle.checked = enabled === true
  const siteRow = document.getElementById('restyle-site-row')
  const pauseToggle = document.getElementById('restyle-pause-site')
  const hostLabel = document.getElementById('restyle-site-host')
  if (siteRow && pauseToggle && hostLabel) {
    if (currentHost) {
      siteRow.hidden = false
      hostLabel.textContent = currentHost
      pauseToggle.checked = isSiteListed(currentHost, currentPausedSites)
    } else {
      siteRow.hidden = true
    }
  }
}

async function refreshSettingsFromStorage() {
  if (!extBrowser?.storage?.local) return
  const stored = await extBrowser.storage.local
    .get([
      ...RESTYLE_STORAGE_KEYS,
      ...STREAM_STORAGE_KEYS,
      ...FLOATING_VIDEO_STORAGE_KEYS,
      APPEARANCE_STORAGE_KEY,
      THEME_OVERRIDE_STORAGE_KEY,
    ])
    .catch(() => ({}))
  if (stored?.[APPEARANCE_STORAGE_KEY]) {
    currentSyncedAppearance = normalizeAppearance(stored[APPEARANCE_STORAGE_KEY])
  }
  if (THEME_OVERRIDE_STORAGE_KEY in stored) {
    currentThemeOverride = normalizeThemeOverride(stored[THEME_OVERRIDE_STORAGE_KEY])
  }
  applyAppearanceToRoot(document.documentElement, currentSyncedAppearance, currentThemeOverride)
  const normalized = normalizeRestyleSettings(stored)
  showRestyleControls(normalized)
  const floating = normalizeFloatingVideoSettings(stored)
  showFloatingVideoControls({ enabled: floating.enabled, hiddenSites: floating.hiddenSites })
  const streamSettings = normalizeStreamSettings(stored)
  const detectToggle = document.getElementById('detect-streams')
  if (detectToggle) detectToggle.checked = streamSettings.detectStreams
}

for (const button of document.querySelectorAll('.popup-tab')) {
  button.addEventListener('click', () => {
    const nextTab = button.dataset.tab
    if (nextTab) switchTab(nextTab)
  })
}

document.getElementById('images-search')?.addEventListener('input', (event) => {
  imageFilters.query = event.target.value ?? ''
  renderImagesGrid()
})

document.getElementById('images-rescan')?.addEventListener('click', () => {
  void scanImages()
})

document.getElementById('images-select-all')?.addEventListener('click', () => {
  selectedImageUrls = selectAllVisible(selectedImageUrls, visibleImages())
  renderImagesGrid()
})

document.getElementById('images-invert')?.addEventListener('click', () => {
  selectedImageUrls = invertVisibleSelection(selectedImageUrls, visibleImages())
  renderImagesGrid()
})

document.getElementById('images-clear')?.addEventListener('click', () => {
  selectedImageUrls = clearVisibleSelection(selectedImageUrls, visibleImages())
  renderImagesGrid()
})

document.getElementById('images-package-toggle')?.addEventListener('change', (event) => {
  const checked = event.target.checked
  const input = document.getElementById('images-package-name')
  if (input) {
    input.hidden = !checked
    if (checked && !packageNameEdited && !input.value && currentPageTitle) {
      input.value = currentPageTitle
    }
  }
})

document.getElementById('images-package-name')?.addEventListener('input', () => {
  packageNameEdited = true
})

document.getElementById('images-send')?.addEventListener('click', async () => {
  const button = document.getElementById('images-send')
  const result = document.getElementById('images-result')
  const selected = scannedImages.filter((item) => selectedImageUrls.has(item.url))
  if (selected.length === 0) return

  const pkgChecked = Boolean(document.getElementById('images-package-toggle')?.checked)
  const pkgName = pkgChecked ? document.getElementById('images-package-name')?.value?.trim() || '' : ''

  if (!extBrowser?.runtime) {
    if (result) {
      result.hidden = false
      result.textContent = pkgName
        ? `Sent ${selected.length} ${selected.length === 1 ? 'image' : 'images'} to "${pkgName}".`
        : `Sent ${selected.length} ${selected.length === 1 ? 'image' : 'images'} to Pending.`
    }
    return
  }

  button.disabled = true
  const reply = await extBrowser.runtime
    .sendMessage({
      type: 'sendImages',
      tabId: currentTabId,
      pageUrl: currentPageUrl,
      pageTitle: currentPageTitle,
      packageName: pkgName || null,
      images: selected,
    })
    .catch((error) => ({ ok: false, error: error?.message ?? 'Failed' }))

  if (result) {
    result.hidden = false
    if (!reply?.ok) {
      result.textContent = reply?.error || "Couldn't send images."
    } else if (reply.added > 0 && reply.alreadyHere > 0) {
      result.textContent = `Sent ${reply.added} to Pending (${reply.alreadyHere} already there).`
    } else if (reply.added > 0) {
      result.textContent = `Sent ${reply.added} ${reply.added === 1 ? 'image' : 'images'} to Pending.`
    } else if (reply.alreadyHere > 0) {
      result.textContent = 'Selected images are already in Pending.'
    } else {
      result.textContent = 'Nothing to send.'
    }
  }
  updateImagesSendButton()
  const refreshed = await extBrowser.runtime.sendMessage({ type: 'state' }).catch(() => null)
  if (refreshed) show(refreshed)
})

document.getElementById('modes')?.addEventListener('change', (event) => {
  if (event.target.name === 'enabled') {
    const enabled = event.target.value === 'on'
    if (extBrowser?.storage?.local) {
      void extBrowser.storage.local.set({ enabled })
      updateModeHint(enabled)
      const statusState = { enabled, app: document.getElementById('app')?.classList.contains('problem') ? null : true }
      updateStatusPill(statusState)
    } else {
      standalonePreviewState.enabled = enabled
      show(standalonePreviewState)
    }
  }
})

document.getElementById('confirm-in-page')?.addEventListener('change', (event) => {
  if (extBrowser?.storage?.local) {
    void extBrowser.storage.local.set({ confirmInPage: event.target.checked })
  } else {
    standalonePreviewState.confirmInPage = event.target.checked
  }
})

document.getElementById('detect-streams')?.addEventListener('change', (event) => {
  if (extBrowser?.storage?.local) {
    void extBrowser.storage.local.set({ detectStreams: event.target.checked })
  } else {
    standalonePreviewState.detectStreams = event.target.checked
    show(standalonePreviewState)
  }
})

document.getElementById('floating-video-button')?.addEventListener('change', (event) => {
  showFloatingVideoControls({ enabled: event.target.checked, hiddenSites: currentHiddenVideoSites })
  if (extBrowser?.storage?.local) {
    void extBrowser.storage.local.set({ floatingVideoButton: event.target.checked })
  } else {
    standalonePreviewState.floatingVideoButton = event.target.checked
    show(standalonePreviewState)
  }
})

document.getElementById('floating-video-hide-site')?.addEventListener('change', (event) => {
  if (!currentHost) return
  const next = toggleHiddenSite(currentHiddenVideoSites, currentHost, event.target.checked)
  currentHiddenVideoSites = next
  if (extBrowser?.storage?.local) {
    void extBrowser.storage.local.set({ floatingVideoHiddenSites: next })
  } else {
    standalonePreviewState.floatingVideoHiddenSites = next
    show(standalonePreviewState)
  }
})

document.getElementById('send-page')?.addEventListener('click', async () => {
  const button = document.getElementById('send-page')
  const result = document.getElementById('send-result')
  if (!extBrowser?.runtime) {
    if (result) {
      result.hidden = false
      result.textContent = 'Sent to Pending.'
    }
    return
  }
  button.disabled = true
  const reply = await extBrowser.runtime.sendMessage({ type: 'sendPage' }).catch((error) => ({
    ok: false,
    error: error?.message ?? 'Failed',
  }))
  result.hidden = false
  result.textContent = outcomeText(reply)
  button.disabled = false
  const refreshed = await extBrowser.runtime.sendMessage({ type: 'state' }).catch(() => null)
  if (refreshed) show(refreshed)
})

document.getElementById('reveal-streams')?.addEventListener('click', async () => {
  if (!extBrowser?.runtime) return
  const button = document.getElementById('reveal-streams')
  if (button) button.disabled = true
  await extBrowser.runtime.sendMessage({ type: 'revealTabStreams', tabId: currentTabId }).catch(() => null)
  const refreshed = await extBrowser.runtime.sendMessage({ type: 'state' }).catch(() => null)
  if (refreshed) show(refreshed)
})

document.getElementById('restyle-enabled')?.addEventListener('change', (event) => {
  if (extBrowser?.storage?.local) {
    void extBrowser.storage.local.set({ restyleEnabled: event.target.checked })
  } else {
    standalonePreviewState.restyleEnabled = event.target.checked
  }
})

document.getElementById('restyle-pause-site')?.addEventListener('change', (event) => {
  if (!currentHost) return
  const next = toggleListedSite(currentPausedSites, currentHost, event.target.checked)
  currentPausedSites = next
  if (extBrowser?.storage?.local) {
    void extBrowser.storage.local.set({ restylePausedSites: next })
  } else {
    standalonePreviewState.restylePausedSites = next
  }
})

document.getElementById('restyle-hide-site')?.addEventListener('change', (event) => {
  if (!currentHost) return
  const next = storedHiding(currentHiding, currentHost, event.target.checked)
  currentHiding = {
    ...currentHiding,
    hideSites: next.restyleHideSites ?? currentHiding.hideSites,
    hideExceptSites: next.restyleHideExceptSites ?? currentHiding.hideExceptSites,
  }
  if (extBrowser?.storage?.local) {
    void extBrowser.storage.local.set(next)
  } else {
    Object.assign(standalonePreviewState, next)
  }
})

document.getElementById('restyle-options')?.addEventListener('click', () => {
  if (extBrowser?.runtime?.openOptionsPage) {
    void extBrowser.runtime.openOptionsPage().catch(() => null)
  } else {
    globalThis.open?.('options.html', '_blank')
  }
})

extBrowser?.storage?.onChanged?.addListener((changes, area) => {
  if (area !== 'local') return
  if (changes[APPEARANCE_STORAGE_KEY]?.newValue) {
    currentSyncedAppearance = normalizeAppearance(changes[APPEARANCE_STORAGE_KEY].newValue)
  }
  if (THEME_OVERRIDE_STORAGE_KEY in changes) {
    currentThemeOverride = normalizeThemeOverride(changes[THEME_OVERRIDE_STORAGE_KEY].newValue)
  }
  if (changes[APPEARANCE_STORAGE_KEY]?.newValue || THEME_OVERRIDE_STORAGE_KEY in changes) {
    applyAppearanceToRoot(document.documentElement, currentSyncedAppearance, currentThemeOverride)
  }
  if (
    [
      ...RESTYLE_STORAGE_KEYS,
      ...STREAM_STORAGE_KEYS,
      ...FLOATING_VIDEO_STORAGE_KEYS,
      APPEARANCE_STORAGE_KEY,
      THEME_OVERRIDE_STORAGE_KEY,
    ].some((key) => key in changes)
  ) {
    void refreshSettingsFromStorage()
  }
})

function showDownloadsFeedback(text) {
  const el = document.getElementById('downloads-result')
  if (!el) return
  el.textContent = text
  el.hidden = !text
  if (downloadsFeedbackTimer) clearTimeout(downloadsFeedbackTimer)
  if (text) {
    downloadsFeedbackTimer = setTimeout(() => {
      el.hidden = true
    }, 2400)
  }
}

function recomputePreviewSnapshot() {
  if (!downloadsSnapshot) return
  const items = downloadsSnapshot.items ?? []
  const activeCount = items.filter(
    (item) => item.state === 'downloading' || item.state === 'waiting' || item.state === 'paused',
  ).length
  downloadsSnapshot = {
    ...downloadsSnapshot,
    activeCount,
    hasFailed: items.some((item) => item.state === 'failed'),
  }
}

function renderDownloadsFilterChips() {
  const wrap = document.getElementById('downloads-filter-chips')
  if (!wrap) return
  wrap.replaceChildren()
  const labels = { all: 'All', active: 'Active', finished: 'Finished' }
  for (const key of DOWNLOAD_FILTERS) {
    const chip = document.createElement('button')
    chip.type = 'button'
    chip.className = 'filter-chip'
    chip.setAttribute('aria-pressed', downloadsFilter === key ? 'true' : 'false')
    chip.textContent = labels[key]
    chip.addEventListener('click', () => {
      downloadsFilter = key
      renderDownloadsFilterChips()
      renderDownloads()
    })
    wrap.append(chip)
  }
}

function downloadStateTone(state) {
  if (state === 'downloading') return 'accent'
  if (state === 'finished' || state === 'seeding') return 'success'
  if (state === 'paused' || state === 'waiting') return 'warning'
  if (state === 'failed') return 'danger'
  return 'neutral'
}

async function sendDownloadControl(control) {
  if (!extBrowser?.runtime) {
    if (control.action === 'togglePauseAll' && downloadsSnapshot) {
      const nextPaused = !downloadsSnapshot.pausedEverything
      downloadsSnapshot.pausedEverything = nextPaused
      downloadsSnapshot.items = downloadsSnapshot.items.map((item) => {
        if (nextPaused && (item.state === 'downloading' || item.state === 'waiting')) {
          return { ...item, state: 'paused', speed: null }
        }
        if (!nextPaused && item.state === 'paused') {
          return { ...item, state: 'downloading', speed: item.kind === 'torrent' ? 2.1 * 1024 * 1024 : 8.4 * 1024 * 1024 }
        }
        return item
      })
      recomputePreviewSnapshot()
      updateDownloadsBadge()
      renderDownloads()
      showDownloadsFeedback(nextPaused ? 'Paused all downloads.' : 'Resumed all downloads.')
      return
    }
    if (control.action === 'openInApp') {
      showDownloadsFeedback(control.kind === 'torrent' ? 'Opened Torrents in Tsundoku.' : 'Opened Downloads in Tsundoku.')
      return
    }
    if (control.action === 'showInFolder') {
      showDownloadsFeedback('Opened file folder.')
      return
    }
    if (downloadsSnapshot && typeof control.id === 'number') {
      if (control.action === 'cancel') {
        downloadsSnapshot.items = downloadsSnapshot.items.filter(
          (item) => !(item.id === control.id && item.kind === control.kind),
        )
        showDownloadsFeedback('Cancelled item.')
      } else {
        downloadsSnapshot.items = downloadsSnapshot.items.map((item) => {
          if (item.id !== control.id || item.kind !== control.kind) return item
          if (control.action === 'pause') return { ...item, state: 'paused', speed: null }
          if (control.action === 'resume') return { ...item, state: 'downloading', speed: 4.5 * 1024 * 1024 }
          if (control.action === 'retry') return { ...item, state: 'waiting', error: null }
          return item
        })
      }
      recomputePreviewSnapshot()
      updateDownloadsBadge()
      renderDownloads()
    }
    return
  }

  const reply = await extBrowser.runtime
    .sendMessage({ type: 'controlDownload', control })
    .catch((error) => ({ ok: false, error: error?.message ?? 'Failed' }))
  if (!reply?.ok) {
    showDownloadsFeedback(reply?.error || "Couldn't complete action.")
    return
  }
  if (reply.snapshot) {
    downloadsSnapshot = reply.snapshot
    updateDownloadsBadge()
    renderDownloads()
  }
}

function renderDownloads() {
  const empty = document.getElementById('downloads-empty')
  const list = document.getElementById('downloads-list')
  const pauseAllBtn = document.getElementById('downloads-pause-all')
  if (!empty || !list) return

  const pausedAll = Boolean(downloadsSnapshot?.pausedEverything)
  if (pauseAllBtn) {
    pauseAllBtn.textContent = pausedAll ? 'Resume All' : 'Pause All'
    pauseAllBtn.disabled = !currentAppConnected
  }

  if (!currentAppConnected) {
    empty.hidden = false
    empty.textContent = "Open Tsundoku to see live downloads."
    list.hidden = true
    list.replaceChildren()
    return
  }

  const allItems = Array.isArray(downloadsSnapshot?.items) ? downloadsSnapshot.items : []
  const shown = filterDownloads(allItems, { filter: downloadsFilter, query: downloadsQuery })

  if (shown.length === 0) {
    empty.hidden = false
    empty.textContent = allItems.length === 0 ? 'No active or recent downloads.' : 'No downloads match the current filter.'
    list.hidden = true
    list.replaceChildren()
    return
  }

  empty.hidden = true
  list.hidden = false
  list.replaceChildren()

  const actionLabels = {
    pause: 'Pause',
    resume: 'Resume',
    retry: 'Retry',
    cancel: 'Cancel',
    showInFolder: 'Show in Folder',
    openInApp: 'Open in Tsundoku',
  }

  for (const item of shown) {
    const li = document.createElement('li')
    li.className = 'dl-row'

    const top = document.createElement('div')
    top.className = 'dl-row-top'
    const title = document.createElement('span')
    title.className = 'dl-title'
    title.textContent = item.title || 'Download'

    const badges = document.createElement('div')
    badges.className = 'dl-badges'
    if (item.kind === 'torrent') {
      const torrentTag = document.createElement('span')
      torrentTag.className = 'dl-tag'
      torrentTag.textContent = 'Torrent'
      badges.append(torrentTag)
    }
    const stateTag = document.createElement('span')
    stateTag.className = 'dl-tag'
    stateTag.setAttribute('data-tone', downloadStateTone(item.state))
    stateTag.textContent = downloadStateLabel(item.state)
    badges.append(stateTag)
    top.append(title, badges)

    const track = document.createElement('div')
    track.className = 'dl-bar-track'
    const fill = document.createElement('div')
    fill.className = 'dl-bar-fill'
    fill.setAttribute('data-tone', downloadStateTone(item.state))
    const hasPercent = typeof item.percent === 'number' && Number.isFinite(item.percent)
    if (item.state === 'downloading' && !hasPercent) {
      fill.setAttribute('data-indeterminate', 'true')
    } else {
      const pct = item.state === 'finished' || item.state === 'seeding' ? 100 : hasPercent ? item.percent : 0
      fill.style.width = `${Math.round(Math.min(100, Math.max(0, pct)))}%`
    }
    track.append(fill)

    const meta = document.createElement('div')
    meta.className = 'dl-meta'
    const progressText = formatSizeProgress(item)
    meta.textContent = progressText ? `${item.site || 'Direct'} · ${progressText}` : item.site || 'Direct'

    li.append(top, track, meta)

    if (item.error) {
      const err = document.createElement('div')
      err.className = 'dl-error'
      err.textContent = item.error
      li.append(err)
    }

    const actions = document.createElement('div')
    actions.className = 'dl-actions'
    const itemKey = `${item.kind}:${item.id}`
    for (const action of availableRowActions(item)) {
      const btn = document.createElement('button')
      btn.type = 'button'
      btn.className = 'dl-action-btn'
      const isArmed = action === 'cancel' && armedCancelKey === itemKey
      if (isArmed) {
        btn.setAttribute('data-danger', 'true')
        btn.textContent = 'Confirm'
      } else {
        btn.textContent = actionLabels[action] ?? action
      }
      btn.addEventListener('click', () => {
        if (action === 'cancel' && armedCancelKey !== itemKey) {
          armedCancelKey = itemKey
          if (armedCancelTimer) clearTimeout(armedCancelTimer)
          armedCancelTimer = setTimeout(() => {
            armedCancelKey = null
            renderDownloads()
          }, 3000)
          renderDownloads()
          return
        }
        if (action === 'cancel') {
          armedCancelKey = null
          if (armedCancelTimer) {
            clearTimeout(armedCancelTimer)
            armedCancelTimer = null
          }
        }
        void sendDownloadControl({ action, kind: item.kind, id: item.id })
      })
      actions.append(btn)
    }
    li.append(actions)
    list.append(li)
  }
}

document.getElementById('downloads-search')?.addEventListener('input', (event) => {
  downloadsQuery = event.target.value ?? ''
  renderDownloads()
})

document.getElementById('downloads-pause-all')?.addEventListener('click', () => {
  void sendDownloadControl({ action: 'togglePauseAll' })
})

renderDownloadsFilterChips()
renderFilterChips()
if (extBrowser?.runtime) {
  const popupPort = extBrowser.runtime.connect?.({ name: 'popup' }) ?? null
  popupPort?.onMessage?.addListener((message) => {
    if (message?.type === 'downloadsSnapshot' && message.snapshot) {
      downloadsSnapshot = message.snapshot
      currentAppConnected = true
      updateDownloadsBadge()
      renderDownloads()
    } else if (message?.type === 'disconnected') {
      currentAppConnected = false
      downloadsSnapshot = null
      updateDownloadsBadge()
      renderDownloads()
      updateStatusPill({ enabled: true, app: null })
    }
  })
  void refreshSettingsFromStorage()
  extBrowser.runtime.sendMessage({ type: 'state' }).then(show, (error) => {
    const app = document.getElementById('app')
    if (app) {
      app.className = 'status-text problem'
      app.textContent = `The extension's background page doesn't answer: ${error.message}`
    }
    updateStatusPill({ enabled: true, app: null })
  })
} else {
  show(standalonePreviewState)
}
