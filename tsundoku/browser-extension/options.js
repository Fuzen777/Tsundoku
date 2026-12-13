// Page Restyling Options: preset selector + live preview, Custom CSS editor, and Paused Sites manager.

import {
  RESTYLE_STORAGE_KEYS,
  buildPresetCss,
  normalizeHost,
  normalizeRestyleSettings,
  togglePausedSite,
} from './restyle.js'
import { STREAM_STORAGE_KEYS, normalizeStreamSettings } from './streams.js'

const previewPresetStyle = document.createElement('style')
const previewCustomStyle = document.createElement('style')
document.head.append(previewPresetStyle, previewCustomStyle)

/** Builds an SVG preview image data URL in pure strings without touching DOM markup parsers. */
function makePreviewSvgUrl(accent, label) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 148 84"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#2c3e50"/><stop offset="100%" stop-color="${accent}"/></linearGradient></defs><rect width="148" height="84" fill="url(#g)"/><text x="12" y="48" fill="#ffffff" font-family="Segoe UI, sans-serif" font-size="13" font-weight="600">${label}</text></svg>`
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`
}

const downloadedImg = document.getElementById('preview-downloaded-img')
const queuedImg = document.getElementById('preview-queued-img')
if (downloadedImg) downloadedImg.src = makePreviewSvgUrl('#15803d', 'Downloaded')
if (queuedImg) queuedImg.src = makePreviewSvgUrl('#165e83', 'Queued')

let currentPausedSites = []
let statusTimer = null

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

function render(stored) {
  const settings = normalizeRestyleSettings(stored)
  currentPausedSites = settings.pausedSites

  const detectBox = document.getElementById('detect-streams')
  if (detectBox) detectBox.checked = normalizeStreamSettings(stored).detectStreams

  const enabledBox = document.getElementById('restyle-enabled')
  if (enabledBox) enabledBox.checked = settings.enabled

  for (const input of document.querySelectorAll('input[name="preset"]')) {
    input.checked = input.value === settings.preset
  }

  const customCssBox = document.getElementById('custom-css')
  if (customCssBox && customCssBox.value !== settings.customCss && document.activeElement !== customCssBox) {
    customCssBox.value = settings.customCss
  }

  previewPresetStyle.textContent = buildPresetCss(settings.preset)
  previewCustomStyle.textContent = settings.customCss

  const list = document.getElementById('paused-sites-list')
  if (!list) return
  list.replaceChildren()
  if (settings.pausedSites.length === 0) {
    const empty = document.createElement('li')
    const label = document.createElement('span')
    label.className = 'hint'
    label.textContent = 'No paused sites.'
    empty.append(label)
    list.append(empty)
    return
  }

  for (const host of settings.pausedSites) {
    const item = document.createElement('li')
    const name = document.createElement('span')
    name.textContent = host
    const resume = document.createElement('button')
    resume.type = 'button'
    resume.textContent = 'Resume'
    resume.addEventListener('click', () => {
      const next = togglePausedSite(currentPausedSites, host, false)
      void browser.storage.local.set({ restylePausedSites: next })
    })
    item.append(name, resume)
    list.append(item)
  }
}

async function load() {
  const stored = await browser.storage.local.get([...RESTYLE_STORAGE_KEYS, ...STREAM_STORAGE_KEYS])
  render(stored)
}

document.getElementById('detect-streams')?.addEventListener('change', (event) => {
  void browser.storage.local.set({ detectStreams: event.target.checked })
})

document.getElementById('restyle-enabled')?.addEventListener('change', (event) => {
  void browser.storage.local.set({ restyleEnabled: event.target.checked })
})

document.getElementById('preset-form')?.addEventListener('change', (event) => {
  if (event.target.name === 'preset') {
    void browser.storage.local.set({ restylePreset: event.target.value })
  }
})

document.getElementById('save-css')?.addEventListener('click', async () => {
  const css = document.getElementById('custom-css')?.value ?? ''
  await browser.storage.local.set({ restyleCustomCss: css })
  previewCustomStyle.textContent = css
  showCssStatus('Saved.')
})

document.getElementById('reset-css')?.addEventListener('click', async () => {
  const box = document.getElementById('custom-css')
  if (box) box.value = ''
  await browser.storage.local.set({ restyleCustomCss: '' })
  previewCustomStyle.textContent = ''
  showCssStatus('Cleared.')
})

function addSiteFromInput() {
  const input = document.getElementById('pause-site-input')
  const host = normalizeHost(input?.value ?? '')
  if (!host) return
  const next = togglePausedSite(currentPausedSites, host, true)
  if (input) input.value = ''
  void browser.storage.local.set({ restylePausedSites: next })
}

document.getElementById('add-paused-site')?.addEventListener('click', addSiteFromInput)
document.getElementById('pause-site-input')?.addEventListener('keydown', (event) => {
  if (event.key === 'Enter') {
    event.preventDefault()
    addSiteFromInput()
  }
})

browser.storage.onChanged.addListener((changes, area) => {
  if (area !== 'local') return
  if ([...RESTYLE_STORAGE_KEYS, ...STREAM_STORAGE_KEYS].some((key) => key in changes)) {
    void load()
  }
})

void load()
