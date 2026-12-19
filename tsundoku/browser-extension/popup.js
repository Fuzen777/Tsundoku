// The popup: live theme/accent sync, connection status pill, On/Off capture control, Send This Page, Detected Videos, Page Restyling, and latest verdicts.

import { isOlderVersion, recordSentence } from './confirmations.js'
import {
  RESTYLE_STORAGE_KEYS,
  isHostPaused,
  normalizeHost,
  normalizeRestyleSettings,
  togglePausedSite,
} from './restyle.js'
import { STREAM_STORAGE_KEYS, formatStreamBadge, normalizeStreamSettings } from './streams.js'
import {
  FLOATING_VIDEO_STORAGE_KEYS,
  isFloatingVideoHidden,
  normalizeFloatingVideoSettings,
  toggleHiddenSite,
} from './videoButton.js'
import {
  APPEARANCE_STORAGE_KEY,
  appearanceFromSearch,
  applyAppearanceToRoot,
  normalizeAppearance,
} from './theme.js'

const extBrowser = typeof globalThis.browser !== 'undefined' ? globalThis.browser : null
const SHOWN = 12

let currentHost = ''
let currentPausedSites = []
let currentHiddenVideoSites = []
let currentTabId = -1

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
  appearance: appearanceFromSearch(globalThis.location?.search ?? '') ?? normalizeAppearance(null),
  app: { version: '0.2.220', extension: '0.5.10', take: true },
  appError: null,
  version: '0.5.10',
  records: [
    { at: Date.now() - 120000, kind: 'taken', name: 'Sample_Archive.zip' },
    { at: Date.now() - 60000, kind: 'sent', name: 'Mountain Timelapse (1080p)', outcome: 'pending' },
    { at: Date.now() - 15000, kind: 'duplicate', name: 'Repeat_Guide.pdf' },
  ],
}

applyAppearanceToRoot(document.documentElement, standalonePreviewState.appearance)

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

function show(state) {
  if (state.appearance) {
    applyAppearanceToRoot(document.documentElement, state.appearance)
  }

  const versionChip = document.getElementById('app-version')
  if (versionChip) {
    versionChip.textContent = state.version ? `Extension ${state.version}` : 'Extension'
  }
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
  showStreams(state)
  showFloatingVideoControls({
    enabled: state.floatingVideoButton !== false,
    hiddenSites: Array.isArray(state.floatingVideoHiddenSites)
      ? state.floatingVideoHiddenSites
      : currentHiddenVideoSites,
  })
  showRestyleControls({
    enabled: state.restyleEnabled === true,
    pausedSites: Array.isArray(state.restylePausedSites) ? state.restylePausedSites : currentPausedSites,
  })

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
  const section = document.getElementById('streams-section')
  const suppressedNote = document.getElementById('streams-suppressed')
  const revealRow = document.getElementById('reveal-row')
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

function showFloatingVideoControls({ enabled, hiddenSites }) {
  currentHiddenVideoSites = Array.isArray(hiddenSites) ? hiddenSites : []
  const toggle = document.getElementById('floating-video-button')
  if (toggle) toggle.checked = enabled !== false
  const siteRow = document.getElementById('floating-video-site-row')
  const hostLabel = document.getElementById('floating-video-site-host')
  if (siteRow && hostLabel) {
    const hidden = Boolean(currentHost && isFloatingVideoHidden(currentHost, currentHiddenVideoSites))
    siteRow.hidden = !hidden
    hostLabel.textContent = hidden ? currentHost : ''
  }
}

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
  if (!extBrowser?.storage?.local) return
  const stored = await extBrowser.storage.local
    .get([
      ...RESTYLE_STORAGE_KEYS,
      ...STREAM_STORAGE_KEYS,
      ...FLOATING_VIDEO_STORAGE_KEYS,
      APPEARANCE_STORAGE_KEY,
    ])
    .catch(() => ({}))
  if (stored?.[APPEARANCE_STORAGE_KEY]) {
    applyAppearanceToRoot(document.documentElement, stored[APPEARANCE_STORAGE_KEY])
  }
  const normalized = normalizeRestyleSettings(stored)
  showRestyleControls({ enabled: normalized.enabled, pausedSites: normalized.pausedSites })
  const floating = normalizeFloatingVideoSettings(stored)
  showFloatingVideoControls({ enabled: floating.enabled, hiddenSites: floating.hiddenSites })
  const streamSettings = normalizeStreamSettings(stored)
  const detectToggle = document.getElementById('detect-streams')
  if (detectToggle) detectToggle.checked = streamSettings.detectStreams
}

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
  if (extBrowser?.storage?.local) {
    void extBrowser.storage.local.set({ floatingVideoButton: event.target.checked })
  } else {
    standalonePreviewState.floatingVideoButton = event.target.checked
    show(standalonePreviewState)
  }
})

document.getElementById('floating-video-show-site')?.addEventListener('click', () => {
  if (!currentHost) return
  const next = toggleHiddenSite(currentHiddenVideoSites, currentHost, false)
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
  const next = togglePausedSite(currentPausedSites, currentHost, event.target.checked)
  currentPausedSites = next
  if (extBrowser?.storage?.local) {
    void extBrowser.storage.local.set({ restylePausedSites: next })
  } else {
    standalonePreviewState.restylePausedSites = next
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
    applyAppearanceToRoot(document.documentElement, changes[APPEARANCE_STORAGE_KEY].newValue)
  }
  if (
    [...RESTYLE_STORAGE_KEYS, ...STREAM_STORAGE_KEYS, ...FLOATING_VIDEO_STORAGE_KEYS, APPEARANCE_STORAGE_KEY].some(
      (key) => key in changes,
    )
  ) {
    void refreshSettingsFromStorage()
  }
})

if (extBrowser?.runtime) {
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
