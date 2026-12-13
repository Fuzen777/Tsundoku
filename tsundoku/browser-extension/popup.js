// The popup: whether Tsundoku answers, On/Off for this browser, Take / Rules / Look status, Send This Page, Page Restyling, and latest verdicts.

import {
  RESTYLE_STORAGE_KEYS,
  isHostPaused,
  normalizeHost,
  normalizeRestyleSettings,
  togglePausedSite,
} from './restyle.js'
import { STREAM_STORAGE_KEYS, formatStreamBadge, normalizeStreamSettings } from './streams.js'

const SHOWN = 12
let currentHost = ''
let currentPausedSites = []
let currentTabId = -1

/** Whether version `left` is older than `right` ("0.1.0" and "0.2.0"). */
function older(left, right) {
  const parts = (version) => String(version).split('.').map((part) => Number.parseInt(part, 10) || 0)
  const [a, b] = [parts(left), parts(right)]
  for (let index = 0; index < Math.max(a.length, b.length); index += 1) {
    if ((a[index] ?? 0) !== (b[index] ?? 0)) return (a[index] ?? 0) < (b[index] ?? 0)
  }
  return false
}

/** One line for a record, or null for one the popup leaves out. */
function sentence(entry) {
  const name = entry.name ?? 'A download'
  if (entry.kind === 'decision') {
    if (!entry.answered) return `${name}: left to the browser (${entry.reason})`
    if (entry.taken && entry.duplicate) return `${name}: downloaded before (sent to Pending)`
    if (entry.taken) return `${name}: taken by Tsundoku (answered in ${entry.ms} ms)`
    if (entry.match && entry.late) return `${name}: Tsundoku could take it, but answered too late (${entry.ms} ms)`
    if (entry.match) return `${name}: Tsundoku would take it (answered in ${entry.ms} ms)`
    return `${name}: left to the browser (${entry.reason})`
  }
  if (entry.kind === 'notOffered') return `${name}: left to the browser (a ${entry.method} request)`
  if (entry.kind === 'bypassed') return `${name}: left to the browser (Alt+click)`
  if (entry.kind === 'sent') {
    const target = entry.outcome === 'torrents' ? 'Torrents' : 'Pending'
    return `${name}: sent to ${target}`
  }
  return null
}

function outcomeText(reply) {
  if (!reply?.ok) return reply?.error || "Couldn't send page."
  if (reply.outcome === 'torrents') return 'Sent to Torrents.'
  if (reply.outcome === 'pending') return 'Sent to Pending.'
  if (reply.outcome === 'alreadyHere') return 'Already in Tsundoku.'
  return 'Nothing to download found on this link.'
}

function show(state) {
  const app = document.getElementById('app')
  const modeHint = document.getElementById('mode-hint')
  const sendButton = document.getElementById('send-page')
  if (state.app) {
    app.textContent = `Tsundoku ${state.app.version} answers.`
    app.className = ''
    modeHint.hidden = false
    if (state.take) {
      modeHint.textContent = 'Taking downloads (Settings → Browser).'
    } else if (state.hold) {
      modeHint.textContent = 'Taking by rules only.'
    } else {
      modeHint.textContent =
        'Looking only — turn on Take Browser Downloads in Settings → Browser to take downloads.'
    }
    sendButton.hidden = !state.canSendPage
    sendButton.disabled = false
  } else {
    const why = state.appError ? ` (${state.appError})` : ''
    app.textContent = `Tsundoku doesn't answer${why}. Open Tsundoku, then this again.`
    app.className = 'problem'
    modeHint.hidden = true
    sendButton.hidden = true
  }
  const update = document.getElementById('update')
  const shipped = state.app?.extension
  update.hidden = !(shipped && older(state.version, shipped))
  update.textContent = `Tsundoku ships a newer version of this extension (${shipped}): install it from Tsundoku's Settings → Browser.`

  const value = state.enabled ? 'on' : 'off'
  for (const input of document.querySelectorAll('input[name="enabled"]')) input.checked = input.value === value
  const confirmToggle = document.getElementById('confirm-in-page')
  if (confirmToggle) confirmToggle.checked = state.confirmInPage !== false
  const detectToggle = document.getElementById('detect-streams')
  if (detectToggle) detectToggle.checked = state.detectStreams !== false

  if (typeof state.tabId === 'number') currentTabId = state.tabId
  if (typeof state.currentHost === 'string') currentHost = normalizeHost(state.currentHost)
  showStreams(state)
  showRestyleControls({
    enabled: state.restyleEnabled === true,
    pausedSites: Array.isArray(state.restylePausedSites) ? state.restylePausedSites : currentPausedSites,
  })

  const latest = document.getElementById('latest')
  latest.replaceChildren()
  const lines = state.records.map(sentence).filter(Boolean).slice(-SHOWN).reverse()
  for (const line of lines.length ? lines : ['Nothing yet.']) {
    const item = document.createElement('li')
    item.textContent = line
    latest.append(item)
  }
}

document.getElementById('modes').addEventListener('change', (event) => {
  if (event.target.name === 'enabled') {
    browser.storage.local.set({ enabled: event.target.value === 'on' })
  }
})

document.getElementById('confirm-in-page').addEventListener('change', (event) => {
  browser.storage.local.set({ confirmInPage: event.target.checked })
})

document.getElementById('detect-streams')?.addEventListener('change', (event) => {
  browser.storage.local.set({ detectStreams: event.target.checked })
})

document.getElementById('send-page').addEventListener('click', async () => {
  const button = document.getElementById('send-page')
  const result = document.getElementById('send-result')
  button.disabled = true
  const reply = await browser.runtime.sendMessage({ type: 'sendPage' }).catch((error) => ({
    ok: false,
    error: error?.message ?? 'Failed',
  }))
  result.hidden = false
  result.textContent = outcomeText(reply)
  button.disabled = false
  const refreshed = await browser.runtime.sendMessage({ type: 'state' }).catch(() => null)
  if (refreshed) show(refreshed)
})

function showStreams(state) {
  const section = document.getElementById('streams-section')
  const suppressedNote = document.getElementById('streams-suppressed')
  const revealButton = document.getElementById('reveal-streams')
  const list = document.getElementById('streams-list')
  if (!section || !suppressedNote || !revealButton || !list) return

  const streams = Array.isArray(state.streams) ? state.streams : []
  const suppressed = state.streamsSuppressed === true
  const suppressedCount = Number(state.streamsSuppressedCount) || 0
  const shouldShowStreams =
    state.detectStreams !== false && state.canSendPage === true && (suppressed || streams.length > 0)
  section.hidden = !shouldShowStreams
  if (!shouldShowStreams) {
    list.replaceChildren()
    return
  }

  if (suppressed) {
    suppressedNote.hidden = false
    suppressedNote.textContent = currentHost
      ? `Quiet on ${currentHost} — use Send This Page.`
      : 'Quiet on this site — use Send This Page.'
    revealButton.hidden = suppressedCount === 0
    revealButton.disabled = false
    revealButton.textContent = suppressedCount > 0 ? `Show Raw Streams (${suppressedCount})` : 'Show Raw Streams'
    list.replaceChildren()
    return
  }

  suppressedNote.hidden = true
  revealButton.hidden = true
  list.replaceChildren()
  const result = document.getElementById('stream-result')

  for (const stream of streams) {
    const item = document.createElement('li')
    item.className = 'stream-row'

    const title = document.createElement('span')
    title.textContent = stream.name || 'Video Stream'

    const meta = document.createElement('span')
    meta.className = stream.drm ? 'stream-meta stream-drm' : 'stream-meta'
    meta.textContent = formatStreamBadge(stream)

    const actions = document.createElement('div')
    const button = document.createElement('button')
    button.type = 'button'
    button.textContent = stream.drm ? 'DRM Unsupported' : 'Try This Video'
    button.disabled = Boolean(stream.drm) || !state.app
    if (!stream.drm) {
      button.addEventListener('click', async () => {
        button.disabled = true
        const reply = await browser.runtime
          .sendMessage({ type: 'sendStream', tabId: currentTabId, streamId: stream.id })
          .catch((error) => ({ ok: false, error: error?.message ?? 'Failed' }))
        if (result) {
          result.hidden = false
          result.textContent = outcomeText(reply)
        }
        button.disabled = false
        const refreshed = await browser.runtime.sendMessage({ type: 'state' }).catch(() => null)
        if (refreshed) show(refreshed)
      })
    }
    actions.append(button)
    item.append(title, meta, actions)
    list.append(item)
  }
}

document.getElementById('reveal-streams')?.addEventListener('click', async () => {
  const button = document.getElementById('reveal-streams')
  if (button) button.disabled = true
  await browser.runtime.sendMessage({ type: 'revealTabStreams', tabId: currentTabId }).catch(() => null)
  const refreshed = await browser.runtime.sendMessage({ type: 'state' }).catch(() => null)
  if (refreshed) show(refreshed)
})

function showRestyleControls({ enabled, pausedSites }) {
  currentPausedSites = Array.isArray(pausedSites) ? pausedSites : []
  const restyleToggle = document.getElementById('restyle-enabled')
  if (restyleToggle) restyleToggle.checked = enabled === true
  const siteRow = document.getElementById('restyle-site-row')
  const pauseToggle = document.getElementById('restyle-pause-site')
  const hostLabel = document.getElementById('restyle-site-host')
  if (siteRow && pauseToggle && hostLabel) {
    if (currentHost) {
      siteRow.hidden = false
      hostLabel.textContent = currentHost
      pauseToggle.checked = isHostPaused(currentHost, currentPausedSites)
    } else {
      siteRow.hidden = true
    }
  }
}

async function refreshSettingsFromStorage() {
  const stored = await browser.storage.local.get([...RESTYLE_STORAGE_KEYS, ...STREAM_STORAGE_KEYS]).catch(() => ({}))
  const normalized = normalizeRestyleSettings(stored)
  showRestyleControls({ enabled: normalized.enabled, pausedSites: normalized.pausedSites })
  const streamSettings = normalizeStreamSettings(stored)
  const detectToggle = document.getElementById('detect-streams')
  if (detectToggle) detectToggle.checked = streamSettings.detectStreams
}

document.getElementById('restyle-enabled')?.addEventListener('change', (event) => {
  void browser.storage.local.set({ restyleEnabled: event.target.checked })
})

document.getElementById('restyle-pause-site')?.addEventListener('change', (event) => {
  if (!currentHost) return
  const next = togglePausedSite(currentPausedSites, currentHost, event.target.checked)
  currentPausedSites = next
  void browser.storage.local.set({ restylePausedSites: next })
})

document.getElementById('restyle-options')?.addEventListener('click', () => {
  void browser.runtime.openOptionsPage().catch(() => null)
})

browser.storage.onChanged.addListener((changes, area) => {
  if (area !== 'local') return
  if ([...RESTYLE_STORAGE_KEYS, ...STREAM_STORAGE_KEYS].some((key) => key in changes)) {
    void refreshSettingsFromStorage()
  }
})

void refreshSettingsFromStorage()

browser.runtime.sendMessage({ type: 'state' }).then(show, (error) => {
  document.getElementById('app').textContent = `The extension's background page doesn't answer: ${error.message}`
})
