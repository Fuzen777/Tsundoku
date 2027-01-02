// Page Restyling Options: live theme/accent sync, image and link styles + live overlay preview, Custom CSS editor, and Paused Sites chips.

import {
  DEFAULT_RESTYLE_STYLE,
  RESTYLE_STORAGE_KEYS,
  buildStyleCss,
  normalizeHost,
  normalizeRestyleSettings,
  storedHiding,
  storedRestyleStyle,
  toggleListedSite,
} from './restyle.js'
import {
  FILE_HOSTS,
  HOST_PAGES_ON_STORAGE_KEY,
  HOST_PAGES_STORAGE_KEY,
  HOST_STARTS_STORAGE_KEY,
  areHostPagesOn,
  hostPagesSummary,
  normalizeHostPages,
  normalizeHostStarts,
  turnedHostPages,
} from './hostPages.js'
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

/** One of each state, each a picture and a link. */
const PREVIEW_COLORS = {
  downloaded: '#15803d',
  partly: '#b45309',
  pending: '#165e83',
  downloading: '#165e83',
  'needs-you': '#b45309',
}
for (const el of document.querySelectorAll('.preview-card [data-state]')) {
  const { state, tsundokuStatus: status } = el.dataset
  const mark = { status, state, progress: state === 'downloading' ? 0.65 : null, taken: 3, total: 12 }
  const image = el.querySelector('img')
  if (!image) {
    previewOverlay?.setLink(el, mark)
    continue
  }
  image.addEventListener('load', () => previewOverlay?.syncNow())
  image.src = makePreviewSvgUrl(PREVIEW_COLORS[state], image.alt)
  previewOverlay?.setTarget(image, el, mark)
}

let currentPausedSites = []
let currentHostPages = {}
let currentHostStarts = {}
let currentHiding = { hideMode: 'whitelist', hideSites: [], hideExceptSites: [] }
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

  currentHostPages = normalizeHostPages(stored?.[HOST_PAGES_STORAGE_KEY])
  const hostPagesOn = areHostPagesOn(stored)
  document.getElementById('host-pages-on').checked = hostPagesOn
  document.getElementById('host-pages-hosts').hidden = !hostPagesOn
  document.getElementById('host-pages-summary').textContent = hostPagesSummary(currentHostPages)
  currentHostStarts = normalizeHostStarts(stored?.[HOST_STARTS_STORAGE_KEY])
  renderHostPages()

  const settings = normalizeRestyleSettings(stored)
  currentPausedSites = settings.pausedSites

  const detectBox = document.getElementById('detect-streams')
  if (detectBox) detectBox.checked = normalizeStreamSettings(stored).detectStreams

  const floating = normalizeFloatingVideoSettings(stored)
  currentHiddenVideoSites = floating.hiddenSites
  const floatingBox = document.getElementById('floating-video-button')
  if (floatingBox) floatingBox.checked = floating.enabled
  renderSites('hidden-video-sites-list', floating.hiddenSites, 'No hidden sites.', 'Show', (host) =>
    writeStorage({ floatingVideoHiddenSites: toggleHiddenSite(currentHiddenVideoSites, host, false) }),
  )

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

  renderSites('paused-sites-list', settings.pausedSites, 'No paused sites.', 'Resume', (host) =>
    writeStorage({ restylePausedSites: toggleListedSite(currentPausedSites, host, false) }),
  )
  currentHiding = settings
  const isBlacklist = settings.hideMode === 'blacklist'
  const hideModeForm = document.getElementById('hide-mode-form')
  if (hideModeForm) hideModeForm.elements.restyleHideMode.value = settings.hideMode
  document.getElementById('hide-whitelist-count').textContent = String(settings.hideSites.length)
  document.getElementById('hide-blacklist-count').textContent = String(settings.hideExceptSites.length)
  document.getElementById('hide-mode-hint').textContent = isBlacklist
    ? 'Downloaded works are hidden on every site except these.'
    : 'Downloaded works are hidden only on these sites.'
  document.getElementById('add-hide-site').textContent = isBlacklist ? 'Show on Site' : 'Hide on Site'
  renderSites(
    'hide-sites-list',
    isBlacklist ? settings.hideExceptSites : settings.hideSites,
    isBlacklist ? 'Hidden on every site.' : 'Nothing is hidden anywhere.',
    isBlacklist ? 'Hide' : 'Show',
    (host) => writeStorage(storedHiding(currentHiding, host, isBlacklist)),
  )
}

const HOST_PAGE_CHOICES = [
  ['off', 'Off'],
  ['copy', 'Copy Link'],
  ['send', 'Send to Tsundoku'],
]

/** The switch under a host whose download can start by itself, shown while its links are sent. */
function makeHostStartRow(id, name) {
  const row = document.createElement('label')
  row.className = 'ts-switch-row host-start-row'
  const text = document.createElement('span')
  text.className = 'ts-switch-text'
  const title = document.createElement('span')
  title.className = 'ts-switch-title'
  title.textContent = 'Start the Download Too'
  const explanation = document.createElement('span')
  explanation.className = 'ts-switch-desc'
  explanation.textContent = `Once you've passed ${name}'s check. Needs Take Browser Downloads in Tsundoku.`
  text.append(title, explanation)
  const box = document.createElement('span')
  box.className = 'ts-switch'
  const input = document.createElement('input')
  input.type = 'checkbox'
  input.dataset.start = id
  const track = document.createElement('span')
  track.className = 'ts-switch-track'
  track.setAttribute('aria-hidden', 'true')
  box.append(input, track)
  row.append(text, box)
  return row
}

/** One row per file host, each with its choice. */
function makeHostPageRows() {
  const form = document.getElementById('host-pages-form')
  for (const { id, name, canStart } of FILE_HOSTS) {
    const row = document.createElement('div')
    row.className = 'host-page-row'
    const title = document.createElement('span')
    title.textContent = name
    const choices = document.createElement('div')
    choices.className = 'ts-segmented'
    choices.setAttribute('role', 'radiogroup')
    choices.setAttribute('aria-label', name)
    for (const [value, label] of HOST_PAGE_CHOICES) {
      const choice = document.createElement('label')
      const input = document.createElement('input')
      input.type = 'radio'
      input.name = id
      input.value = value
      const text = document.createElement('span')
      text.textContent = label
      choice.append(input, text)
      choices.append(choice)
    }
    row.append(title, choices)
    form?.append(row)
    if (canStart) form?.append(makeHostStartRow(id, name))
  }
}
makeHostPageRows()

function renderHostPages() {
  for (const input of document.querySelectorAll('#host-pages-form input[data-start]')) {
    input.checked = currentHostStarts[input.dataset.start] === true
    input.closest('.host-start-row').hidden = currentHostPages[input.dataset.start] !== 'send'
  }
  for (const input of document.querySelectorAll('#host-pages-form input[type="radio"]')) {
    input.checked = input.value === (currentHostPages[input.name] ?? 'off')
  }
}

/** Lists sites, each with a button that takes it off the list. */
function renderSites(listId, sites, whenEmpty, action, onRemove) {
  const list = document.getElementById(listId)
  if (!list) return
  list.replaceChildren()
  if (sites.length === 0) {
    const empty = document.createElement('li')
    empty.className = 'site-chip-empty'
    empty.textContent = whenEmpty
    list.append(empty)
    return
  }
  for (const host of sites) {
    const item = document.createElement('li')
    item.className = 'site-chip-row'
    const name = document.createElement('span')
    name.textContent = host
    const remove = document.createElement('button')
    remove.type = 'button'
    remove.className = 'ts-btn ts-btn-ghost ts-btn-sm'
    remove.textContent = action
    remove.addEventListener('click', () => void onRemove(host))
    item.append(name, remove)
    list.append(item)
  }
}

/** Adds the site typed in a field, with its button or Enter. */
function addSitesFrom(inputId, buttonId, onAdd) {
  const input = document.getElementById(inputId)
  const add = () => {
    const host = normalizeHost(input?.value ?? '')
    if (!host) return
    input.value = ''
    void onAdd(host)
  }
  document.getElementById(buttonId)?.addEventListener('click', add)
  input?.addEventListener('keydown', (event) => {
    if (event.key !== 'Enter') return
    event.preventDefault()
    add()
  })
}

async function load() {
  const stored = extBrowser?.storage?.local
    ? await extBrowser.storage.local.get([
        ...RESTYLE_STORAGE_KEYS,
        ...STREAM_STORAGE_KEYS,
        ...FLOATING_VIDEO_STORAGE_KEYS,
        HOST_PAGES_ON_STORAGE_KEY,
        HOST_PAGES_STORAGE_KEY,
        HOST_STARTS_STORAGE_KEY,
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

addSitesFrom('hide-video-site-input', 'add-hidden-video-site', (host) =>
  writeStorage({ floatingVideoHiddenSites: toggleHiddenSite(currentHiddenVideoSites, host, true) }),
)

document.getElementById('host-pages-on')?.addEventListener('change', async (event) => {
  const { checked } = event.target
  const stored = extBrowser?.storage?.local
    ? await extBrowser.storage.local.get(HOST_PAGES_STORAGE_KEY)
    : localFallbackStored
  await writeStorage(turnedHostPages(checked, stored))
})

document.getElementById('host-pages-fold')?.addEventListener('click', (event) => {
  const isOpen = event.currentTarget.getAttribute('aria-expanded') !== 'true'
  event.currentTarget.setAttribute('aria-expanded', String(isOpen))
  document.getElementById('host-pages-list').inert = !isOpen
})

document.getElementById('host-pages-form')?.addEventListener('change', async (event) => {
  const { name, value, checked } = event.target
  const { start } = event.target.dataset
  if (start) {
    await writeStorage({ [HOST_STARTS_STORAGE_KEY]: normalizeHostStarts({ ...currentHostStarts, [start]: checked }) })
    return
  }
  const status = document.getElementById('host-pages-status')
  // Copying without a click needs a permission, which the browser only asks for from a click.
  const isAllowed =
    value !== 'copy' ||
    !extBrowser?.permissions ||
    (await extBrowser.permissions.request({ permissions: ['clipboardWrite'] }).catch(() => false))
  if (status) {
    status.hidden = isAllowed
    status.textContent = isAllowed ? '' : 'Copy Link needs your browser to let the extension write to the clipboard.'
  }
  if (isAllowed) await writeStorage({ [HOST_PAGES_STORAGE_KEY]: normalizeHostPages({ ...currentHostPages, [name]: value }) })
  else renderHostPages()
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

addSitesFrom('pause-site-input', 'add-paused-site', (host) =>
  writeStorage({ restylePausedSites: toggleListedSite(currentPausedSites, host, true) }),
)
addSitesFrom('hide-site-input', 'add-hide-site', (host) =>
  writeStorage(storedHiding(currentHiding, host, currentHiding.hideMode !== 'blacklist')),
)

document.getElementById('hide-mode-form')?.addEventListener('change', (event) => {
  void writeStorage({ restyleHideMode: event.target.value })
})

extBrowser?.storage?.onChanged?.addListener((changes, area) => {
  if (area !== 'local') return
  if (
    [
      ...RESTYLE_STORAGE_KEYS,
      ...STREAM_STORAGE_KEYS,
      ...FLOATING_VIDEO_STORAGE_KEYS,
      HOST_PAGES_ON_STORAGE_KEY,
      HOST_PAGES_STORAGE_KEY,
      HOST_STARTS_STORAGE_KEY,
      APPEARANCE_STORAGE_KEY,
      THEME_OVERRIDE_STORAGE_KEY,
    ].some((key) => key in changes)
  ) {
    void load()
  }
})

void load()
