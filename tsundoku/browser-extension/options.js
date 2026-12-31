// Page Restyling Options: live theme/accent sync, image and link styles + live overlay preview, Custom CSS editor, and Paused Sites chips.

import {
  DEFAULT_RESTYLE_STYLE,
  RESTYLE_STORAGE_KEYS,
  buildStyleCss,
  normalizeHost,
  normalizeRestyleSettings,
  storedRestyleStyle,
  togglePausedSite,
} from './restyle.js'
import { STREAM_STORAGE_KEYS, normalizeStreamSettings } from './streams.js'
import {
  FLOATING_VIDEO_STORAGE_KEYS,
  normalizeFloatingVideoSettings,
  toggleHiddenSite,
} from './videoButton.js'
import {
  APPEARANCE_STORAGE_KEY,
  THEME_OVERRIDE_STORAGE_KEY,
  appearanceFromSearch,
  applyAppearanceToRoot,
  normalizeAppearance,
  normalizeThemeOverride,
  themeOverrideFromSearch,
} from './theme.js'

const extBrowser = typeof globalThis.browser !== 'undefined' ? globalThis.browser : null

const previewStyle = document.createElement('style')
const previewRoomStyle = document.createElement('style')
const previewCustomStyle = document.createElement('style')
document.head.append(previewStyle, previewRoomStyle, previewCustomStyle)

const previewOverlay =
  globalThis.TsundokuRestyleOverlay?.createOverlayManager?.({
    doc: document,
    win: window,
    applyRoomCss: (css) => {
      previewRoomStyle.textContent = css
    },
  }) ?? null

/** Builds an SVG preview image data URL in pure strings without touching DOM markup parsers. */
function makePreviewSvgUrl(accent, label) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 148 84"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#2c3e50"/><stop offset="100%" stop-color="${accent}"/></linearGradient></defs><rect width="148" height="84" fill="url(#g)"/><text x="12" y="48" fill="#ffffff" font-family="Segoe UI, sans-serif" font-size="13" font-weight="600">${label}</text></svg>`
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`
}

const downloadedImg = document.getElementById('preview-downloaded-img')
const queuedImg = document.getElementById('preview-queued-img')
const downloadedThumb = document.querySelector('.preview-thumb[data-tsundoku-status="downloaded"]')
const queuedThumb = document.querySelector('.preview-thumb[data-tsundoku-status="queued"]')
if (downloadedImg) downloadedImg.src = makePreviewSvgUrl('#15803d', 'Downloaded')
if (queuedImg) queuedImg.src = makePreviewSvgUrl('#165e83', 'Pending')
if (downloadedImg && downloadedThumb) {
  previewOverlay?.setTarget(downloadedImg, downloadedThumb, 'downloaded')
  downloadedImg.addEventListener('load', () => previewOverlay?.syncNow())
}
if (queuedImg && queuedThumb) {
  previewOverlay?.setTarget(queuedImg, queuedThumb, 'queued')
  queuedImg.addEventListener('load', () => previewOverlay?.syncNow())
}

for (const link of document.querySelectorAll('.preview-links-row a[data-tsundoku-status]')) {
  previewOverlay?.setLink(link, link.dataset.tsundokuStatus)
}

let currentPausedSites = []
let currentStyle = DEFAULT_RESTYLE_STYLE
let currentHiddenVideoSites = []
let statusTimer = null
let positionsStatusTimer = null
let localFallbackStored = {}

const searchAppearance = appearanceFromSearch(globalThis.location?.search ?? '')
const searchThemeOverride = themeOverrideFromSearch(globalThis.location?.search ?? '')
if (searchAppearance || searchThemeOverride) {
  applyAppearanceToRoot(
    document.documentElement,
    searchAppearance ?? normalizeAppearance(null),
    searchThemeOverride ?? undefined,
  )
}

function showCssStatus(text) {
  const status = document.getElementById('css-status')
  if (!status) return
  status.textContent = text
  status.hidden = false
  if (statusTimer) clearTimeout(statusTimer)
  statusTimer = setTimeout(() => {
    status.hidden = true
  }, 2400)
}

function showPositionsStatus(text) {
  const status = document.getElementById('positions-status')
  if (!status) return
  status.textContent = text
  status.hidden = false
  if (positionsStatusTimer) clearTimeout(positionsStatusTimer)
  positionsStatusTimer = setTimeout(() => {
    status.hidden = true
  }, 2400)
}

function writeStorage(values) {
  if (extBrowser?.storage?.local) {
    return extBrowser.storage.local.set(values)
  }
  localFallbackStored = { ...localFallbackStored, ...values }
  render(localFallbackStored)
  return Promise.resolve()
}

function render(stored) {
  const appearance = stored?.[APPEARANCE_STORAGE_KEY]
    ? normalizeAppearance(stored[APPEARANCE_STORAGE_KEY])
    : (searchAppearance ?? normalizeAppearance(null))
  const themeOverride =
    stored && THEME_OVERRIDE_STORAGE_KEY in stored
      ? normalizeThemeOverride(stored[THEME_OVERRIDE_STORAGE_KEY])
      : normalizeThemeOverride(searchThemeOverride)
  applyAppearanceToRoot(document.documentElement, appearance, themeOverride)

  for (const input of document.querySelectorAll('input[name="themeOverride"]')) {
    input.checked = input.value === themeOverride
  }

  const settings = normalizeRestyleSettings(stored)
  currentPausedSites = settings.pausedSites

  const detectBox = document.getElementById('detect-streams')
  if (detectBox) detectBox.checked = normalizeStreamSettings(stored).detectStreams

  const floating = normalizeFloatingVideoSettings(stored)
  currentHiddenVideoSites = floating.hiddenSites
  const floatingBox = document.getElementById('floating-video-button')
  if (floatingBox) floatingBox.checked = floating.enabled
  renderHiddenVideoSites(floating.hiddenSites)

  const enabledBox = document.getElementById('restyle-enabled')
  if (enabledBox) enabledBox.checked = settings.enabled

  currentStyle = settings.style
  const styleForm = document.getElementById('style-form')
  if (styleForm) {
    styleForm.elements.restyleImages.value = settings.style.images
    styleForm.elements.restyleLinks.value = settings.style.links
    styleForm.elements.restyleImagesBadge.checked = settings.style.imagesBadge
    styleForm.elements.restyleLinksBadge.checked = settings.style.linksBadge
  }

  const customCssBox = document.getElementById('custom-css')
  if (customCssBox && customCssBox.value !== settings.customCss && document.activeElement !== customCssBox) {
    customCssBox.value = settings.customCss
  }

  previewStyle.textContent = buildStyleCss(settings.style)
  previewCustomStyle.textContent = settings.customCss
  previewOverlay?.setStyle(settings.style)
  previewOverlay?.syncNow()

  const list = document.getElementById('paused-sites-list')
  if (!list) return
  list.replaceChildren()
  if (settings.pausedSites.length === 0) {
    const empty = document.createElement('li')
    empty.className = 'site-chip-empty'
    empty.textContent = 'No paused sites.'
    list.append(empty)
    return
  }

  for (const host of settings.pausedSites) {
    const item = document.createElement('li')
    item.className = 'site-chip-row'
    const name = document.createElement('span')
    name.textContent = host
    const resume = document.createElement('button')
    resume.type = 'button'
    resume.className = 'ts-btn ts-btn-ghost ts-btn-sm'
    resume.textContent = 'Resume'
    resume.addEventListener('click', () => {
      const next = togglePausedSite(currentPausedSites, host, false)
      void writeStorage({ restylePausedSites: next })
    })
    item.append(name, resume)
    list.append(item)
  }
}

function renderHiddenVideoSites(hiddenSites) {
  const list = document.getElementById('hidden-video-sites-list')
  if (!list) return
  list.replaceChildren()
  if (hiddenSites.length === 0) {
    const empty = document.createElement('li')
    empty.className = 'site-chip-empty'
    empty.textContent = 'No hidden sites.'
    list.append(empty)
    return
  }

  for (const host of hiddenSites) {
    const item = document.createElement('li')
    item.className = 'site-chip-row'
    const name = document.createElement('span')
    name.textContent = host
    const showBtn = document.createElement('button')
    showBtn.type = 'button'
    showBtn.className = 'ts-btn ts-btn-ghost ts-btn-sm'
    showBtn.textContent = 'Show'
    showBtn.addEventListener('click', () => {
      const next = toggleHiddenSite(currentHiddenVideoSites, host, false)
      void writeStorage({ floatingVideoHiddenSites: next })
    })
    item.append(name, showBtn)
    list.append(item)
  }
}

async function load() {
  const stored = extBrowser?.storage?.local
    ? await extBrowser.storage.local.get([
        ...RESTYLE_STORAGE_KEYS,
        ...STREAM_STORAGE_KEYS,
        ...FLOATING_VIDEO_STORAGE_KEYS,
        APPEARANCE_STORAGE_KEY,
        THEME_OVERRIDE_STORAGE_KEY,
      ])
    : localFallbackStored
  render(stored)
}

document.getElementById('theme-override-form')?.addEventListener('change', (event) => {
  if (event.target.name === 'themeOverride') {
    void writeStorage({ [THEME_OVERRIDE_STORAGE_KEY]: normalizeThemeOverride(event.target.value) })
  }
})

document.getElementById('detect-streams')?.addEventListener('change', (event) => {
  void writeStorage({ detectStreams: event.target.checked })
})

document.getElementById('floating-video-button')?.addEventListener('change', (event) => {
  void writeStorage({ floatingVideoButton: event.target.checked })
})

document.getElementById('reset-video-positions')?.addEventListener('click', async () => {
  await writeStorage({ floatingVideoPositions: {} })
  showPositionsStatus('Positions reset.')
})

function addHiddenVideoSiteFromInput() {
  const input = document.getElementById('hide-video-site-input')
  const host = normalizeHost(input?.value ?? '')
  if (!host) return
  const next = toggleHiddenSite(currentHiddenVideoSites, host, true)
  if (input) input.value = ''
  void writeStorage({ floatingVideoHiddenSites: next })
}

document.getElementById('add-hidden-video-site')?.addEventListener('click', addHiddenVideoSiteFromInput)
document.getElementById('hide-video-site-input')?.addEventListener('keydown', (event) => {
  if (event.key === 'Enter') {
    event.preventDefault()
    addHiddenVideoSiteFromInput()
  }
})

document.getElementById('restyle-enabled')?.addEventListener('change', (event) => {
  void writeStorage({ restyleEnabled: event.target.checked })
})

document.getElementById('style-form')?.addEventListener('change', (event) => {
  const { name, type, checked, value } = event.target
  // All four at once: from then on, the older single style no longer counts.
  void writeStorage({ ...storedRestyleStyle(currentStyle), [name]: type === 'checkbox' ? checked : value })
})

document.getElementById('save-css')?.addEventListener('click', async () => {
  const css = document.getElementById('custom-css')?.value ?? ''
  await writeStorage({ restyleCustomCss: css })
  previewCustomStyle.textContent = css
  showCssStatus('Saved.')
})

document.getElementById('reset-css')?.addEventListener('click', async () => {
  const box = document.getElementById('custom-css')
  if (box) box.value = ''
  await writeStorage({ restyleCustomCss: '' })
  previewCustomStyle.textContent = ''
  showCssStatus('Cleared.')
})

function addSiteFromInput() {
  const input = document.getElementById('pause-site-input')
  const host = normalizeHost(input?.value ?? '')
  if (!host) return
  const next = togglePausedSite(currentPausedSites, host, true)
  if (input) input.value = ''
  void writeStorage({ restylePausedSites: next })
}

document.getElementById('add-paused-site')?.addEventListener('click', addSiteFromInput)
document.getElementById('pause-site-input')?.addEventListener('keydown', (event) => {
  if (event.key === 'Enter') {
    event.preventDefault()
    addSiteFromInput()
  }
})

extBrowser?.storage?.onChanged?.addListener((changes, area) => {
  if (area !== 'local') return
  if (
    [
      ...RESTYLE_STORAGE_KEYS,
      ...STREAM_STORAGE_KEYS,
      ...FLOATING_VIDEO_STORAGE_KEYS,
      APPEARANCE_STORAGE_KEY,
      THEME_OVERRIDE_STORAGE_KEY,
    ].some((key) => key in changes)
  ) {
    void load()
  }
})

void load()
