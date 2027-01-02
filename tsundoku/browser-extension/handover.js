// Handing the browser's downloads over to Tsundoku, through its helper (Tsundoku's own exe, which the browser starts
// and which passes messages on to the running app).
//
// A download is caught where the browser has its answer's headers and nothing of its body yet, or once the browser
// started it when it never passed there (a link with the download attribute, Save Link As…). In Look mode, the
// browser never waits and nothing is cancelled; in Take mode, headers are held up to `HOLD_MS` (or `REDIRECT_HOLD_MS`
// after a redirect), and the browser's copy is cancelled only when Tsundoku got strictly the file. Anything else stays
// with the browser, and Tsundoku adopts finished files (moving by Rules, unpacking, recording in History) except
// manual Save As folders, POST forms, and private windows.
//
// Chromium-based browsers (`inChromium`) let no extension hold an answer at its headers. There, the download made of it
// is held as the browser is about to name it (`holdUntilNamed`), and cancelled then if Tsundoku takes it.

import {
  BADGE_COLORS,
  DEFAULT_ACTION_TITLE,
  UPDATE_BADGE,
  adoptedToast,
  copiedLinkToast,
  deliverConfirmation,
  downloadToast,
  isOlderVersion,
  magnetToast,
  notStartedToast,
  sendLinkToast,
  streamToast,
} from './confirmations.js'
import { filePagesIn } from './filePages.js'
import {
  HOST_PAGES_ON_STORAGE_KEY,
  HOST_PAGES_STORAGE_KEY,
  HOST_STARTS_STORAGE_KEY,
  hostPageAction,
  hostPageName,
  normalizeHostStarts,
} from './hostPages.js'
import {
  CHECK_CHUNK_SIZE,
  RESTYLE_STORAGE_KEYS,
  buildStyleCss,
  hidesDownloaded,
  isSiteListed,
  isRestyleTargetTab,
  linksToMark,
  normalizeHost,
  normalizeRestyleSettings,
  partitionRestyleTabs,
  shouldScanUrl,
} from './restyle.js'
import { loadToolbarIcon, renderProgressIcons } from './downloads.js'
import {
  MAX_SCANNED_IMAGES,
  dedupeScannedImages,
} from './images.js'
import {
  FLOATING_VIDEO_STORAGE_KEYS,
  getDomainPlacement,
  isFloatingVideoHidden,
  normalizeFloatingVideoSettings,
  resolveFloatingVideoTarget,
  saveDomainPlacement,
  toggleHiddenSite,
} from './videoButton.js'
import {
  APPEARANCE_STORAGE_KEY,
  THEME_OVERRIDE_STORAGE_KEY,
  effectiveThemeFor,
  normalizeAppearance,
  normalizeThemeOverride,
} from './theme.js'
import {
  MAX_MANIFEST_INSPECT_BYTES,
  classifyStreamResponse,
  filterStreamHeaders,
  inspectDashManifest,
  inspectHlsManifest,
  isSuppressedPageHost,
  normalizeStreamKey,
  pickBestStreamForContext,
  upsertTabStream,
} from './streams.js'

import {
  ANSWER_MS,
  DOWNLOAD_CREATE_WAIT_MS,
  HOLD_MS,
  LATE_TAKE_MS,
  RECENT_HEADER_MS,
  REDIRECT_HOLD_MS,
  classifyBrowserDownload,
  createHeaderDownloadTracker,
  isExtensionInitiatedDownload,
  isSuccessNotification,
  runTwoPhaseHeaderTake,
  shouldSuppressAdoptedToast,
  upsertAdoptedRecord,
} from './twoPhase.js'

export { HOLD_MS, LATE_TAKE_MS, REDIRECT_HOLD_MS }

/** The helper's name: the app's identifier (Tsundoku writes the one of the copy that packs this file in its place). */
export const HOST = 'io.github.fuzen777.tsundoku'
/** Whether this is a Chromium-based browser (`chromium.js`): only those ask extensions for a download's name. */
const inChromium = Boolean(browser.downloads.onDeterminingFilename)
const CAUGHT_FRAMES = ['main_frame', 'sub_frame']
const KEPT_RECORDS = 60
const KEPT_HOSTS = 200
const KEPT_REQUESTS = 300
const REQUEST_AGE_MS = 2 * 60 * 1000

/** Answers the browser saves rather than shows, even without "attachment". */
const DOWNLOAD_TYPES = new Set([
  'application/octet-stream',
  'application/x-bittorrent',
  'application/zip',
  'application/x-zip-compressed',
  'application/x-7z-compressed',
  'application/x-rar-compressed',
  'application/vnd.rar',
  'application/x-tar',
  'application/gzip',
  'application/x-gzip',
  'application/x-bzip2',
  'application/x-xz',
  'application/zstd',
  'application/x-msdownload',
  'application/x-msi',
  'application/x-iso9660-image',
  'application/x-apple-diskimage',
  'application/vnd.android.package-archive',
  'application/epub+zip',
])

let enabled = null
let take = null
let hold = null
let customNotifications = false
let confirmInPage = null
let detectStreams = null
let badgeTimer = null
let extensionUpdateAvailable = false
let port = null
/** Active popup ports subscribed to live Downloads snapshots. */
const popupPorts = new Set()
let latestDownloadsSnapshot = null
let currentProgressIndicator = { active: false, percent: null, failed: false }
let toolbarIconShowingProgress = false
/** The extension's own icon, read the first time a download shows on it. */
let toolbarIcon = null

async function updateToolbarProgressIcon() {
  if (!browser.action?.setIcon) return
  const { default_icon: defaultIcon } = browser.runtime.getManifest().action
  if (app && currentProgressIndicator?.active) {
    toolbarIcon ??= loadToolbarIcon(defaultIcon, (path) => browser.runtime.getURL(path)).catch(() => null)
    const icon = await toolbarIcon
    if (!icon) {
      toolbarIcon = null
      return
    }
    // The download may have gone on, or ended, while the icon was read.
    if (!app || !currentProgressIndicator?.active) return
    const imageData = renderProgressIcons({
      icon,
      percent: currentProgressIndicator.percent,
      failed: currentProgressIndicator.failed === true,
    })
    if (imageData) {
      toolbarIconShowingProgress = true
      void browser.action.setIcon({ imageData }).catch(() => null)
    }
    return
  }
  if (toolbarIconShowingProgress) {
    toolbarIconShowingProgress = false
    void browser.action.setIcon({ path: defaultIcon }).catch(() => null)
  }
}

function broadcastPopupMessage(message) {
  for (const popupPort of popupPorts) {
    try {
      popupPort.postMessage(message)
    } catch {
      popupPorts.delete(popupPort)
    }
  }
}

browser.runtime.onConnect?.addListener((connectedPort) => {
  if (connectedPort?.name !== 'popup') return
  popupPorts.add(connectedPort)
  if (app && port && popupPorts.size === 1) {
    tell('subscribeDownloads')
  }
  if (latestDownloadsSnapshot) {
    try {
      connectedPort.postMessage({ type: 'downloadsSnapshot', snapshot: latestDownloadsSnapshot })
    } catch {
      /* ignore */
    }
  }
  connectedPort.onDisconnect.addListener(() => {
    popupPorts.delete(connectedPort)
    if (popupPorts.size === 0 && app && port) {
      tell('unsubscribeDownloads')
    }
  })
})

/** Tsundoku's greeting: its version, the shipped extension version, and whether Take is enabled. */
let app = null
let appError = null
/** Whether the active native connection was opened only as a non-launching probe (`checkUrls`). */
let portNoLaunch = false
let lastNoLaunchMissAt = 0
const NO_APP_COOLDOWN_MS = 10_000
/** The greeting under way with the helper just started. */
let greeting = null
let nextId = 1
let nextOffer = 1
let nextStreamId = 1
let records = []
/** Questions to the helper waiting for their answers, by ID. */
const waiting = new Map()
/** What the browser sent for each request still under way, by request ID. In memory only. */
const sent = new Map()
/** Headers/store/page captured for stream detection (`xmlhttprequest`, `media`, etc.), by request ID. */
const streamSent = new Map()
/** Detected video streams per tab: `{ pageUrl, pageTitle, streams, revealSuppressed }`. */
const tabStreams = new Map()
/** The same by address, for a download offered once the browser has started it. In memory only, two minutes. */
const sentByAddress = new Map()
/** Offers caught at their headers recently (`url -> { id, at }`), so `downloads.onCreated` for the same navigation isn't offered twice. */
const RECENT_BYPASSED_MS = 15_000
const CLICK_MODIFIER_MS = 5_000
const recentHeaders = new Map()
const recentBypassed = new Map()
/** Recent Alt+click / Shift+Alt+click events reported by `page.js`: { tabId, href, page, modifier, at }. */
let clickModifiers = []
/** Active browser downloads mapped to their offer IDs (`downloadId -> offerId`). */
const offerByDownloadId = new Map()
/** Header-held offers tracked into `downloads.onCreated` / `downloads.onChanged` for Phase 2 late take. */
const headerDownloads = createHeaderDownloadTracker({ maxEntries: KEPT_REQUESTS })
/** Confirmation contexts remembered per offer so delayed `adopted` messages target the originating tab. */
const offerContext = new Map()
/** Offers that already emitted a success/duplicate toast (avoid double success toasts if `adopted` also arrives). */
const notifiedSuccessOffers = new Set()
/** In Chromium, whether Tsundoku takes a download held until it has a name, by its offer's ID. */
const heldOffers = new Map()
/** In Chromium, downloads that have no name yet, each with what it was once finished if it was that quick. */
const unnamedDownloads = new Map()
/** Offers already confirmed as adopted by Tsundoku before Phase 2 settled. */
const adoptedOffers = new Set()
/** The sites a download was offered from: the only ones Tsundoku is given cookies for. */
let offeredHosts = []
const offeredHostSet = new Set()
/** Cached restyling settings kept in sync with `browser.storage.local` for live multi-tab broadcasts. */
let restyleSettings = normalizeRestyleSettings(null)
let latestUrlStatusRevision = 0
/** Background tabs invalidated while hidden (`tabId -> revision`), refreshed as soon as activated. */
const dirtyRestyleTabs = new Map()

const restyleSettingsReady = browser.storage.local
  .get(RESTYLE_STORAGE_KEYS)
  .then((stored) => {
    restyleSettings = normalizeRestyleSettings(stored)
  })
  .catch(() => null)

/** How many times this page has started: more than once in a session means the browser put it to sleep. */
const starts = (async () => {
  const stored = await browser.storage.local.get('starts')
  const count = (Number(stored.starts) || 0) + 1
  await browser.storage.local.set({ starts: count })
  return count
})()

const hostsReady = browser.storage.local.get('offeredHosts').then((stored) => {
  if (Array.isArray(stored.offeredHosts)) {
    for (const host of stored.offeredHosts) {
      if (typeof host === 'string' && host && !offeredHostSet.has(host)) {
        offeredHosts.push(host)
        offeredHostSet.add(host)
      }
    }
    if (offeredHosts.length > KEPT_HOSTS) {
      offeredHosts = offeredHosts.slice(-KEPT_HOSTS)
      offeredHostSet.clear()
      for (const host of offeredHosts) offeredHostSet.add(host)
    }
  }
})

browser.storage.session.get('records').then((stored) => {
  if (Array.isArray(stored.records)) records = [...stored.records, ...records].slice(-KEPT_RECORDS)
})

// The browser puts this page to sleep when nothing happens: the videos found in the open tabs are kept beside it, in the
// browser's memory only, and without what signs the person in (`sendStream` asks for that again).
const streamsReady = browser.storage.session
  .get('tabStreams')
  .then((stored) => {
    for (const [tabId, entry] of stored.tabStreams ?? []) {
      if (!tabStreams.has(tabId)) tabStreams.set(tabId, entry)
      for (const { id } of entry.streams) nextStreamId = Math.max(nextStreamId, Number(id.slice(1)) + 1 || 0)
    }
  })
  .catch(() => null)
let keepStreamsTimer = null
function keepStreams() {
  keepStreamsTimer ??= setTimeout(async () => {
    keepStreamsTimer = null
    await streamsReady
    const kept = [...tabStreams].map(([tabId, entry]) => [
      tabId,
      {
        ...entry,
        streams: entry.streams.map((stream) => ({
          ...stream,
          headers: stream.headers.filter(({ name }) => !/^(cookie|authorization)$/i.test(name)),
        })),
      },
    ])
    browser.storage.session.set({ tabStreams: kept }).catch(() => null)
  }, 300)
}

export async function isEnabled() {
  if (enabled === null) {
    const stored = await browser.storage.local.get(['enabled', 'mode'])
    if (typeof stored.enabled === 'boolean') {
      enabled ??= stored.enabled
    } else if (stored.mode === 'off') {
      enabled ??= false
    } else {
      enabled ??= true
    }
  }
  return enabled
}

async function currentTake() {
  if (take === null) {
    const stored = await browser.storage.local.get('lastTake')
    take ??= stored.lastTake !== false
  }
  return take
}

async function currentHold() {
  if (hold === null) {
    const stored = await browser.storage.local.get(['lastHold', 'lastTake'])
    hold ??= typeof stored.lastHold === 'boolean' ? stored.lastHold : stored.lastTake !== false
  }
  return hold
}

async function shouldConfirmInPage() {
  if (confirmInPage === null) {
    const stored = await browser.storage.local.get('confirmInPage')
    confirmInPage ??= stored.confirmInPage !== false
  }
  return confirmInPage
}

async function shouldDetectStreams() {
  if (detectStreams === null) {
    const stored = await browser.storage.local.get('detectStreams')
    detectStreams ??= stored.detectStreams !== false
  }
  return detectStreams
}

void shouldDetectStreams()

browser.storage.onChanged.addListener((changes, area) => {
  if (area === 'local' && changes.enabled && typeof changes.enabled.newValue === 'boolean') {
    enabled = changes.enabled.newValue
    if (!enabled) {
      tabStreams.clear()
      void refreshActiveStreamBadge()
    }
    if (port) void greet(port)
  }
  if (area === 'local' && changes.lastTake && typeof changes.lastTake.newValue === 'boolean') {
    take = changes.lastTake.newValue
  }
  if (area === 'local' && changes.lastHold && typeof changes.lastHold.newValue === 'boolean') {
    hold = changes.lastHold.newValue
  }
  if (area === 'local' && changes.confirmInPage && typeof changes.confirmInPage.newValue === 'boolean') {
    confirmInPage = changes.confirmInPage.newValue
  }
  if (area === 'local' && changes.detectStreams && typeof changes.detectStreams.newValue === 'boolean') {
    detectStreams = changes.detectStreams.newValue
    if (!detectStreams) tabStreams.clear()
    void refreshActiveStreamBadge()
  }
  if (area === 'local' && RESTYLE_STORAGE_KEYS.some((key) => key in changes)) {
    void browser.storage.local
      .get(RESTYLE_STORAGE_KEYS)
      .then((stored) => {
        restyleSettings = normalizeRestyleSettings(stored)
        if (!restyleSettings.enabled) dirtyRestyleTabs.clear()
      })
      .catch(() => null)
  }
})

/** Notes something that happened, for the popup: names and verdicts, never an address. */
function record(kind, data = {}) {
  records.push({ at: Date.now(), kind, ...data })
  if (records.length > KEPT_RECORDS) records.shift()
  browser.storage.session.set({ records }).catch(() => null)
}

function rememberHost(address) {
  if (!address) return
  try {
    const host = new URL(address).host
    if (!host || offeredHostSet.has(host)) return
    offeredHosts.push(host)
    offeredHostSet.add(host)
    if (offeredHosts.length > KEPT_HOSTS) {
      const removed = offeredHosts.shift()
      offeredHostSet.delete(removed)
    }
    void browser.storage.local.set({ offeredHosts }).catch(() => null)
  } catch {
    // Not an address Tsundoku would ask anyway.
  }
}

function pruneModifiers(now = Date.now()) {
  clickModifiers = clickModifiers.filter((entry) => now - entry.at < CLICK_MODIFIER_MS)
}

function recordClickModifier(tabId, message) {
  if (message.modifier !== 'bypass' && message.modifier !== 'skipDuplicate') return
  const now = Date.now()
  pruneModifiers(now)
  clickModifiers.push({
    tabId: typeof tabId === 'number' ? tabId : -1,
    href: typeof message.href === 'string' && message.href ? message.href : null,
    page: typeof message.page === 'string' && message.page ? message.page : null,
    modifier: message.modifier,
    at: now,
  })
  if (clickModifiers.length > KEPT_RECORDS) clickModifiers.shift()
}

function consumeClickModifier({ tabId, urls, pages }) {
  pruneModifiers()
  const urlList = urls.filter(Boolean)
  const pageList = pages.filter(Boolean)
  for (let index = clickModifiers.length - 1; index >= 0; index -= 1) {
    const entry = clickModifiers[index]
    const matches =
      (entry.href && urlList.includes(entry.href)) ||
      (entry.page && pageList.includes(entry.page)) ||
      (tabId >= 0 && entry.tabId === tabId)
    if (matches) {
      clickModifiers.splice(index, 1)
      return entry.modifier
    }
  }
  return null
}

function pruneBypassed(now = Date.now()) {
  for (const [address, at] of recentBypassed) {
    if (now - at >= RECENT_BYPASSED_MS) recentBypassed.delete(address)
  }
  trim(recentBypassed, KEPT_REQUESTS)
}

function markBypassed(urls) {
  const now = Date.now()
  pruneBypassed(now)
  for (const address of urls) {
    if (!address) continue
    recentBypassed.delete(address)
    recentBypassed.set(address, now)
  }
  trim(recentBypassed, KEPT_REQUESTS)
}

function isRecentBypassed(urls) {
  pruneBypassed()
  return urls.some((address) => address && recentBypassed.has(address))
}

async function notifyBypassed({ url, name, page, mime, size }) {
  const id = `b${Date.now().toString(36)}-${nextOffer}`
  nextOffer += 1
  record('bypassed', { name })
  if (await reach()) {
    tell('event', {
      name: 'bypassed',
      data: { id, url, name, page: page ?? null, mime: mime ?? '', size: size ?? null },
    })
  }
}

function tabStreamState(tabId) {
  if (typeof tabId !== 'number' || tabId < 0) return null
  return tabStreams.get(tabId) ?? null
}

function applyIdleGlobalBadge() {
  if (!browser.action?.setBadgeText || badgeTimer) return
  if (extensionUpdateAvailable) {
    void browser.action.setBadgeBackgroundColor?.({ color: UPDATE_BADGE.color }).catch(() => null)
    void browser.action.setBadgeTextColor?.({ color: UPDATE_BADGE.textColor }).catch(() => null)
    void browser.action.setBadgeText({ text: UPDATE_BADGE.text }).catch(() => null)
    void browser.action.setTitle?.({ title: UPDATE_BADGE.title }).catch(() => null)
  } else {
    void browser.action.setBadgeText({ text: '' }).catch(() => null)
    void browser.action.setBadgeBackgroundColor?.({ color: null }).catch(() => null)
    void browser.action.setBadgeTextColor?.({ color: null }).catch(() => null)
    void browser.action.setTitle?.({ title: DEFAULT_ACTION_TITLE }).catch(() => null)
  }
}

function setTabBadge(tabId, text) {
  if (!browser.action?.setBadgeText || badgeTimer) return
  if (text) {
    void browser.action.setBadgeBackgroundColor?.({ color: BADGE_COLORS.info, tabId }).catch(() => null)
    void browser.action.setBadgeTextColor?.({ color: '#ffffff', tabId }).catch(() => null)
    void browser.action.setBadgeText({ text, tabId }).catch(() => null)
  } else {
    // Clearing with null removes the per-tab override so any global update badge shows through cleanly.
    void browser.action.setBadgeText({ text: null, tabId }).catch(() => null)
    void browser.action.setBadgeBackgroundColor?.({ color: null, tabId }).catch(() => null)
    void browser.action.setBadgeTextColor?.({ color: null, tabId }).catch(() => null)
  }
}

function updateTabStreamBadge(tabId, tabUrl) {
  if (typeof tabId !== 'number' || tabId < 0) return
  if (enabled === false || detectStreams === false) {
    setTabBadge(tabId, '')
    return
  }
  const entry = tabStreamState(tabId)
  if (!entry || entry.streams.length === 0) {
    setTabBadge(tabId, '')
    return
  }
  const pageUrl = entry.pageUrl || tabUrl || ''
  const suppressed = isSuppressedPageHost(pageUrl) && !entry.revealSuppressed
  setTabBadge(tabId, suppressed ? '' : String(entry.streams.length))
}

async function refreshActiveStreamBadge() {
  try {
    const [tab] = await browser.tabs.query({ active: true, currentWindow: true })
    if (tab && typeof tab.id === 'number') updateTabStreamBadge(tab.id, tab.url)
  } catch {
    // Tabs query unavailable.
  }
}

function flashBadge(toast) {
  if (!browser.action?.setBadgeText) return
  if (badgeTimer) clearTimeout(badgeTimer)
  void browser.action.setBadgeBackgroundColor?.({ color: BADGE_COLORS[toast.tone] ?? BADGE_COLORS.info }).catch(() => null)
  void browser.action.setBadgeTextColor?.({ color: '#ffffff' }).catch(() => null)
  void browser.action.setBadgeText({ text: toast.badge }).catch(() => null)
  badgeTimer = setTimeout(() => {
    badgeTimer = null
    applyIdleGlobalBadge()
    void refreshActiveStreamBadge()
  }, 2200)
}

async function resolveToastTab(preferredTabId, preferActive = false) {
  if (!preferActive && typeof preferredTabId === 'number' && preferredTabId >= 0) {
    try {
      const tab = await browser.tabs.get(preferredTabId)
      if (tab && !tab.incognito && /^https?:/i.test(tab.url ?? '')) return tab
    } catch {
      // Tab closed or unavailable; fall back to the active tab.
    }
  }
  for (const query of [
    { active: true, currentWindow: true },
    { active: true, lastFocusedWindow: true },
  ]) {
    try {
      const [tab] = await browser.tabs.query(query)
      if (tab && !tab.incognito && /^https?:/i.test(tab.url ?? '')) return tab
    } catch {
      // Query unavailable in this window state.
    }
  }
  return null
}

async function broadcastUrlStatuses(preferredTabId, statuses, afterClose) {
  if (!statuses || Object.keys(statuses).length === 0) return
  await restyleSettingsReady
  if (afterClose) await afterClose
  if (!restyleSettings.enabled) return
  let tabs
  try {
    tabs = await browser.tabs.query({ url: ['http://*/*', 'https://*/*'] })
  } catch {
    tabs = []
  }
  const eligible = tabs.filter((tab) => isRestyleTargetTab(tab, restyleSettings))
  eligible.sort((a, b) => Number(b.id === preferredTabId) - Number(a.id === preferredTabId))
  await Promise.allSettled(
    eligible.map((tab) => browser.tabs.sendMessage(tab.id, { type: 'tsundokuUrlStatus', statuses })),
  )
}

async function notifyRestyleTabsUrlsChanged(revision) {
  latestUrlStatusRevision = Math.max(latestUrlStatusRevision + 1, Number(revision) || 0)
  await restyleSettingsReady
  if (!restyleSettings.enabled) {
    dirtyRestyleTabs.clear()
    return
  }
  let tabs
  try {
    tabs = await browser.tabs.query({ url: ['http://*/*', 'https://*/*'] })
  } catch {
    return
  }
  const { activeTabIds, hiddenTabIds } = partitionRestyleTabs(tabs, restyleSettings)
  for (const tabId of hiddenTabIds) {
    dirtyRestyleTabs.set(tabId, latestUrlStatusRevision)
  }
  await Promise.allSettled(
    activeTabIds.map((tabId) => {
      dirtyRestyleTabs.delete(tabId)
      return browser.tabs.sendMessage(tabId, {
        type: 'tsundokuRefreshStatuses',
        revision: latestUrlStatusRevision,
      })
    }),
  )
}

browser.tabs?.onActivated?.addListener(({ tabId }) => {
  if (!dirtyRestyleTabs.has(tabId)) return
  const revision = dirtyRestyleTabs.get(tabId)
  dirtyRestyleTabs.delete(tabId)
  void (async () => {
    await restyleSettingsReady
    if (!restyleSettings.enabled) return
    const tab = await browser.tabs.get(tabId).catch(() => null)
    if (!isRestyleTargetTab(tab, restyleSettings)) return
    await browser.tabs
      .sendMessage(tabId, { type: 'tsundokuRefreshStatuses', revision })
      .catch(() => null)
  })()
})

browser.tabs?.onRemoved?.addListener((tabId) => {
  dirtyRestyleTabs.delete(tabId)
})

function isTorrentOffer(offer) {
  if (!offer) return false
  const kind = typeof offer.kind === 'string' ? offer.kind.split(';')[0].trim().toLowerCase() : ''
  if (kind === 'application/x-bittorrent') return true
  const pattern = /\.torrent(?:$|[?#])/i
  return pattern.test(String(offer.name ?? '')) || pattern.test(String(offer.url ?? ''))
}

async function notifyConfirmation(preferredTabId, toast, options = {}) {
  const preferActive = options.afterClose ? Boolean(await options.afterClose) : false
  await deliverConfirmation(toast, {
    confirmInPage: await shouldConfirmInPage(),
    useAppOverlay: Boolean(app && port && customNotifications),
    sendToAppOverlay: async (payload) => {
      if (!port) return false
      const reply = await askOn(port, 'showToast', { toast: payload }, 1500)
      return reply?.shown === true
    },
    sendToPage: async (payload) => {
      const tab = await resolveToastTab(preferredTabId, preferActive)
      if (!tab || typeof tab.id !== 'number') return false
      try {
        const reply = await browser.tabs.sendMessage(tab.id, { type: 'tsundokuToast', toast: payload }, { frameId: 0 })
        return reply?.shown === true
      } catch {
        // Restricted page (about:, store, WebExtension) or unloaded page: fall back to toolbar badge.
        return false
      }
    },
    flashBadge,
  })
}

/** What a tab's page shows and links to, sent with the page for Tsundoku's Look for Files on This Page. `null` when the
 * page can't say (a restricted or unloaded one), or not soon. */
async function pageContents(tab) {
  if (typeof tab?.id !== 'number' || tab.incognito) return null
  const answer = browser.tabs.sendMessage(tab.id, { type: 'scanPageFiles' }, { frameId: 0 }).catch(() => null)
  const late = new Promise((resolve) => setTimeout(resolve, 1500, null))
  const contents = await Promise.race([answer, late])
  return Array.isArray(contents?.found) ? { title: contents.title ?? '', found: contents.found } : null
}

/** Sends a tab's own page, with what it shows. */
async function sendTabPage(tab) {
  return sendLink(tab.url, tab.url, tab.cookieStoreId ?? null, await pageContents(tab))
}

/** Answers Tsundoku with a link sent from context menu or popup, and a page's contents when it's the page itself. */
async function sendLink(address, page, storeId = null, contents = null) {
  if (!/^(https?|magnet):/i.test(address)) {
    return { ok: false, error: "This page can't be sent to Tsundoku." }
  }
  const reply = await ask(
    'sendLink',
    { url: address, page: page ?? null, storeId: storeId ?? null, ...(contents ? { contents } : {}) },
    10_000,
  )
  const outcome = reply?.outcome ?? null
  if (outcome === 'torrents' || outcome === 'pending') {
    const name = /^magnet:/i.test(address) ? magnetDisplayName(address) : lastPart(address)
    record('sent', { name, outcome })
  }
  const rawError = reply?.error ?? null
  const error =
    rawError === 'noApp'
      ? "Tsundoku isn't running"
      : rawError ?? (reply ? null : "Tsundoku didn't answer.")
  return {
    ok: Boolean(reply && !reply.error),
    outcome,
    error,
  }
}

async function pushSentUrlRestyle(tabId, address, reply) {
  if (!reply?.ok || !address) return
  if (reply.outcome === 'torrents' || reply.outcome === 'pending') {
    await broadcastUrlStatuses(tabId, { [address]: 'queued' })
  } else if (reply.outcome === 'alreadyHere') {
    const checked = await checkUrlsQuietly([address])
    const status = checked.statuses[address] ?? 'queued'
    await broadcastUrlStatuses(tabId, { [address]: status })
  }
}

/** One after the other: made twice at once, each menu item would be there already the second time. */
let menusMade = Promise.resolve()
function registerMenus() {
  menusMade = menusMade.then(makeMenus)
}

async function makeMenus() {
  if (!browser.contextMenus) return
  try {
    await browser.contextMenus.removeAll()
    browser.contextMenus.create({
      id: 'tsundoku-send-link',
      title: 'Send Link to Tsundoku',
      contexts: ['link'],
    })
    browser.contextMenus.create({
      id: 'tsundoku-send-media',
      title: 'Send Media to Tsundoku',
      contexts: ['image', 'video', 'audio'],
    })
    browser.contextMenus.create({
      id: 'tsundoku-send-page',
      title: 'Send Page to Tsundoku',
      contexts: ['page'],
    })
  } catch {
    // Context menus may be restricted in an older engine.
  }
}

registerMenus()
browser.runtime.onInstalled?.addListener(({ reason }) => {
  registerMenus()
  if (inChromium && (reason === 'install' || reason === 'update')) void runInOpenTabs(reason)
})

/** Chromium starts an extension's scripts only in pages opened after it: they're started here in those open already. */
async function runInOpenTabs(reason) {
  const scripts = browser.runtime
    .getManifest()
    .content_scripts // The page's own world still has what an earlier version put there.
    .filter(({ world }) => reason === 'install' || world !== 'MAIN')
  const tabs = await browser.tabs.query({ url: ['http://*/*', 'https://*/*'] })
  for (const tab of tabs) {
    if (tab.discarded || tab.status === 'unloaded') continue
    for (const { js, world } of scripts) {
      await browser.scripting
        .executeScript({
          target: { tabId: tab.id, allFrames: true },
          files: js,
          injectImmediately: true,
          ...(world ? { world } : {}),
        })
        .catch(() => null) // A page no extension may touch, or closed meanwhile.
    }
  }
}

/**
 * In Chromium, the extension is a folder that Tsundoku keeps up to date (`extension::write_unpacked`): once it holds a
 * newer version than this one, it's loaded, as soon as nothing is under way. Answers whether it will.
 */
async function loadNewerVersion() {
  if (!inChromium) return false
  // Read from the folder each time, unlike `getManifest`.
  const inFolder = await fetch(browser.runtime.getURL('manifest.json'), { cache: 'no-store' })
    .then((answer) => answer.json())
    .catch(() => null)
  if (!isOlderVersion(browser.runtime.getManifest().version, inFolder?.version)) return false
  const busy = () =>
    waiting.size > 0 ||
    heldOffers.size > 0 ||
    offerByDownloadId.size > 0 ||
    unnamedDownloads.size > 0 ||
    popupPorts.size > 0
  const load = () => {
    if (busy()) setTimeout(load, 1000)
    else browser.runtime.reload()
  }
  setTimeout(load, 1000)
  return true
}
browser.contextMenus?.onClicked.addListener((info, tab) => {
  if (tab?.incognito) return
  if (info.menuItemId === 'tsundoku-send-media') {
    const tabId = tab?.id ?? -1
    const srcUrl = info.srcUrl ?? ''
    const tabState = tabStreamState(tabId)
    if (!srcUrl || /^blob:/i.test(srcUrl)) {
      const picked = pickBestStreamForContext(tabState?.streams ?? [], info.frameId)
      if (!picked) {
        void notifyConfirmation(tabId, streamToast({ noneDetected: true }))
        return
      }
      if (picked.drmOnly) {
        void notifyConfirmation(
          tabId,
          streamToast({ name: picked.stream.name, drm: true, drmSystem: picked.stream.drmSystem }),
        )
        return
      }
      void sendStream(picked.stream, tabId).then((reply) =>
        notifyConfirmation(tabId, streamToast({ name: picked.stream.pageTitle || picked.stream.name, ...reply })),
      )
      return
    }
    const matchedStream = (tabState?.streams ?? []).find(
      (candidate) => normalizeStreamKey(candidate.url) === normalizeStreamKey(srcUrl),
    )
    if (matchedStream) {
      if (matchedStream.drm) {
        void notifyConfirmation(
          tabId,
          streamToast({ name: matchedStream.name, drm: true, drmSystem: matchedStream.drmSystem }),
        )
        return
      }
      void sendStream(matchedStream, tabId).then((reply) =>
        notifyConfirmation(
          tabId,
          streamToast({ name: matchedStream.pageTitle || matchedStream.name, ...reply }),
        ),
      )
      return
    }
  }
  const target =
    info.menuItemId === 'tsundoku-send-link'
      ? info.linkUrl
      : info.menuItemId === 'tsundoku-send-media'
        ? info.srcUrl
        : info.pageUrl || tab?.url
  if (!target || !/^(https?|magnet):/i.test(target)) return
  const name = /^magnet:/i.test(target) ? magnetDisplayName(target) : lastPart(target)
  const toastTarget = /^magnet:|\.torrent(?:$|[?#])/i.test(target) ? 'torrents' : 'pending'
  const sendsPage = info.menuItemId === 'tsundoku-send-page' && target === tab?.url
  const sent = sendsPage ? sendTabPage(tab) : sendLink(target, info.pageUrl || tab?.url || null, tab?.cookieStoreId ?? null)
  void sent.then((reply) => {
    void pushSentUrlRestyle(tab?.id ?? -1, target, reply)
    return notifyConfirmation(tab?.id ?? -1, sendLinkToast({ name, target: toastTarget, ...reply }))
  })
})

/** Sends a detected video stream (manifest or progressive) to Tsundoku Pending with headers, cookies, and page context. */
async function sendStream(stream, tabId) {
  if (!stream?.url || !/^https?:/i.test(stream.url)) {
    return { ok: false, error: "This video stream can't be sent to Tsundoku." }
  }
  rememberHost(stream.url)
  rememberHost(stream.pageUrl)

  const headers = Array.isArray(stream.headers) ? [...stream.headers] : []
  const hasHeader = (wanted) => headers.some((entry) => entry.name.toLowerCase() === wanted)
  if (stream.pageUrl && !hasHeader('referer')) {
    headers.push({ name: 'Referer', value: stream.pageUrl })
  }
  if (!hasHeader('cookie')) {
    try {
      const query = { url: stream.url }
      if (stream.storeId) query.storeId = stream.storeId
      const cookies = await browser.cookies.getAll(query)
      const pairs = cookies.filter((c) => c.name).map((c) => `${c.name}=${c.value}`)
      if (pairs.length > 0) headers.push({ name: 'Cookie', value: pairs.join('; ') })
    } catch {
      // Proceed without cookie header if unavailable.
    }
  }

  let tabTitle = stream.pageTitle ?? ''
  let tabUrl = stream.pageUrl ?? ''
  if ((!tabTitle || !tabUrl) && typeof tabId === 'number' && tabId >= 0) {
    try {
      const tab = await browser.tabs.get(tabId)
      if (!tabTitle && tab?.title) tabTitle = tab.title
      if (!tabUrl && tab?.url) tabUrl = tab.url
    } catch {
      // Ignore closed/inaccessible tab.
    }
  }

  const payload = {
    url: stream.url,
    kind: stream.kind,
    name: stream.name || lastPart(stream.url),
    mime: stream.mime || '',
    size: stream.size ?? null,
    resolution: stream.resolution ?? null,
    pageUrl: tabUrl || null,
    pageTitle: tabTitle || null,
    storeId: stream.storeId ?? null,
    headers,
  }
  const reply = await ask('sendStream', { stream: payload }, 10_000)
  const outcome = reply?.outcome ?? null
  if (outcome === 'torrents' || outcome === 'pending') {
    record('sent', { name: tabTitle || payload.name, outcome })
  }
  const rawError = reply?.error ?? null
  const error =
    rawError === 'noApp'
      ? "Tsundoku isn't running"
      : rawError ?? (reply ? null : "Tsundoku didn't answer.")
  const result = {
    ok: Boolean(reply && !reply.error),
    outcome,
    error,
  }
  if (result.ok && payload.url) {
    void pushSentUrlRestyle(tabId, payload.url, result)
  }
  return result
}

function trim(map, most) {
  while (map.size > most) map.delete(map.keys().next().value)
}

function addBounded(set, value, most = KEPT_REQUESTS) {
  set.add(value)
  while (set.size > most) {
    const oldest = set.values().next().value
    if (oldest === undefined) break
    set.delete(oldest)
  }
}

// Tsundoku ------------------------------------------------------------------------------------------------------------

function connect({ launch = true } = {}) {
  if (port) return port
  const opened = browser.runtime.connectNative(HOST)
  port = opened
  portNoLaunch = !launch
  opened.onMessage.addListener((message) => fromApp(opened, message))
  opened.onDisconnect.addListener(() => {
    const error = opened.error?.message ?? browser.runtime.lastError?.message ?? null
    if (port === opened) {
      if (app) lookForTsundoku()
      port = null
      app = null
      portNoLaunch = false
      customNotifications = false
      latestDownloadsSnapshot = null
      currentProgressIndicator = { active: false, percent: null, failed: false }
      void updateToolbarProgressIcon()
      broadcastPopupMessage({ type: 'disconnected' })
    }
    if (error) appError = error
    for (const [id, entry] of waiting) {
      if (entry.port !== opened) continue
      waiting.delete(id)
      entry.answer(null)
    }
  })
  greeting = greet(opened, { noLaunch: !launch })
  return opened
}

/** Says hello on the connection just opened, and only on it: a connection that failed is never opened again for it. */
async function greet(opened, { noLaunch = false } = {}) {
  const payload = {
    extension: browser.runtime.getManifest().version,
    browser: await browser.runtime.getBrowserInfo(),
    enabled: await isEnabled(),
    starts: await starts,
    ...(noLaunch ? { noLaunch: true } : {}),
  }
  const answer = await askOn(opened, 'hello', payload, 15_000)
  if (answer && !answer.error) {
    app = answer
    appError = null
    portNoLaunch = false
    lastNoLaunchMissAt = 0
    take = answer.take === true
    hold = typeof answer.hold === 'boolean' ? answer.hold : take
    customNotifications = answer.customNotifications === true
    extensionUpdateAvailable =
      isOlderVersion(payload.extension, answer.extension) && !(await loadNewerVersion())
    applyIdleGlobalBadge()
    void refreshActiveStreamBadge()
    const updates = { lastTake: take, lastHold: hold, signIns: answer.signIns === true }
    void browser.alarms?.clear(LOOK_ALARM)
    if (answer.appearance) {
      updates[APPEARANCE_STORAGE_KEY] = normalizeAppearance(answer.appearance)
    }
    if (answer.progress) {
      currentProgressIndicator = answer.progress
    }
    void updateToolbarProgressIcon()
    if (popupPorts.size > 0) {
      tell('subscribeDownloads')
    }
    void notifyRestyleTabsUrlsChanged()
    void browser.tabs.query({}).then(tellFilePages, () => null)
    void browser.storage.local.set(updates).catch(() => null)
  } else if (answer?.error === 'noApp') {
    if (noLaunch) {
      lastNoLaunchMissAt = Date.now()
    } else {
      appError = "Tsundoku isn't running and couldn't be started"
    }
  } else if (!noLaunch) {
    appError ??= "Tsundoku didn't answer"
  }
}

// Tsundoku asks a Chromium-based browser for its sign-ins through the extension (`answerSiteCookies`), so it has to be
// connected without anything happening in the browser. When it isn't, Tsundoku is looked for as the browser starts and
// as the person comes back to it, and every minute for a while after it closed, as it does to update itself, or for as
// long as something in it uses this browser's sign-ins. A closed one is never started for that.
const LOOK_ALARM = 'look-for-tsundoku'
const LOOK_EVERY_MS = 60_000
const LOOK_AFTER_CLOSING_MS = 10 * 60_000
let lastLookAt = 0

function lookForTsundoku() {
  if (!inChromium) return
  void browser.storage.session.set({ lookUntil: Date.now() + LOOK_AFTER_CLOSING_MS }).catch(() => null)
  void browser.alarms.create(LOOK_ALARM, { periodInMinutes: LOOK_EVERY_MS / 60_000 })
}

async function look() {
  if (app || Date.now() - lastLookAt < LOOK_EVERY_MS - 5_000) return
  lastLookAt = Date.now()
  await reachQuietly()
}

if (inChromium) {
  browser.alarms.onAlarm.addListener(async ({ name }) => {
    if (name !== LOOK_ALARM) return
    await look()
    const { signIns } = await browser.storage.local.get('signIns')
    const { lookUntil } = await browser.storage.session.get('lookUntil')
    if (app || (!signIns && !(lookUntil > Date.now()))) await browser.alarms.clear(LOOK_ALARM)
  })
  browser.runtime.onStartup.addListener(lookForTsundoku)
  browser.runtime.onStartup.addListener(() => void look())
  browser.tabs.onActivated.addListener(() => void look())
  browser.windows.onFocusChanged.addListener((windowId) => {
    if (windowId !== browser.windows.WINDOW_ID_NONE) void look()
  })
}

/** Connects quietly without ever launching a closed Tsundoku (used when opening the popup). */
async function reachQuietly() {
  if (app) return app
  let opened
  try {
    opened = connect({ launch: false })
  } catch {
    return null
  }
  if (opened === port && greeting) {
    await greeting
  }
  return app
}

/** Tsundoku's greeting, starting the helper when it isn't running. Null when Tsundoku can't be reached. */
async function reach() {
  if (app) return app
  lastNoLaunchMissAt = 0
  if (port && portNoLaunch) {
    await greeting
  }
  try {
    connect({ launch: true })
  } catch (error) {
    appError = String(error?.message ?? error)
    return null
  }
  await greeting
  return app
}

/** Asks Tsundoku something, starting the helper when it isn't running. Null when it's gone, can't be reached or didn't
 * answer in time. */
async function ask(type, payload = {}, ms = 10_000) {
  lastNoLaunchMissAt = 0
  if (port && !app && portNoLaunch) {
    await greeting
  }
  let opened
  try {
    opened = connect({ launch: true })
  } catch (error) {
    appError = String(error?.message ?? error)
    return Promise.resolve(null)
  }
  return askOn(opened, type, payload, ms)
}

/** Queries URL statuses over native messaging without ever launching Tsundoku when closed. */
async function checkUrlsQuietly(urls) {
  const filtered = urls.filter(shouldScanUrl).slice(0, CHECK_CHUNK_SIZE)
  if (filtered.length === 0) return { statuses: {}, offline: false }
  if (!port && Date.now() - lastNoLaunchMissAt < NO_APP_COOLDOWN_MS) {
    return { statuses: {}, offline: true }
  }
  let opened
  try {
    opened = connect({ launch: false })
  } catch {
    lastNoLaunchMissAt = Date.now()
    return { statuses: {}, offline: true }
  }
  const reply = await askOn(opened, 'checkUrls', { urls: filtered }, 5_000)
  if (!reply || reply.error) {
    if (reply?.error === 'noApp' || !reply) lastNoLaunchMissAt = Date.now()
    return { statuses: {}, offline: true }
  }
  lastNoLaunchMissAt = 0
  return {
    statuses: reply.statuses ?? {},
    works: reply.works ?? {},
    marks: reply.marks ?? {},
    creators: reply.creators ?? {},
    followed: reply.followed ?? [],
    offline: false,
  }
}

/** Asks on one connection. Null once it's closed or when no answer came in time. */
function askOn(opened, type, payload, ms) {
  return new Promise((resolve) => {
    const id = `e${nextId}`
    nextId += 1
    const timer = setTimeout(() => {
      waiting.delete(id)
      resolve(null)
    }, ms)
    waiting.set(id, {
      port: opened,
      answer: (message) => {
        clearTimeout(timer)
        resolve(message)
      },
    })
    try {
      opened.postMessage({ id, type, ...payload })
    } catch {
      // Closed already.
      clearTimeout(timer)
      waiting.delete(id)
      resolve(null)
    }
  })
}

/** Tells Tsundoku something that needs no answer, while it's connected: never starts it for that. */
function tell(type, payload = {}) {
  try {
    port?.postMessage({ type, ...payload })
  } catch {
    // Gone meanwhile: the browser goes on by itself, which is the point.
  }
}

/** Gives Tsundoku the titles of the file pages among some tabs (`filePages.js`). It's never started for that. */
async function tellFilePages(tabs) {
  const pages = filePagesIn(tabs)
  if (pages.length === 0 || !(await isEnabled())) return
  if (await reachQuietly()) tell('event', { name: 'filePages', data: { pages } })
}

browser.tabs.onUpdated.addListener((tabId, changeInfo, tab) => {
  if (changeInfo.title || changeInfo.status === 'complete') void tellFilePages([tab])
  // Some sites (MEGA) go from one file to the next without loading a page.
  if (changeInfo.status === 'complete' || (changeInfo.url && tab.status === 'complete')) {
    hostPageTurn = hostPageTurn.then(() => openedHostPage(tab)).catch(() => null)
  }
})
browser.tabs.onRemoved.addListener((tabId) => {
  handledHostPages.delete(tabId)
  startedHostPages.delete(tabId)
})

/** One page after the other: a check's page and the file's behind it may load while the link is still being sent. */
let hostPageTurn = Promise.resolve()
/** The last file host page each tab did something about, so a page that loads again doesn't do it twice. */
const handledHostPages = new Map()
/** The last one each tab started the download of. */
const startedHostPages = new Map()

/** Copies or sends the link of a file host's page a tab has just opened, as picked for that host (`hostPages.js`), and
 * starts its download when that was picked too. Tsundoku is never started for it, and a link it has already isn't sent. */
async function openedHostPage(tab) {
  const stored = await browser.storage.local.get([HOST_PAGES_ON_STORAGE_KEY, HOST_PAGES_STORAGE_KEY, HOST_STARTS_STORAGE_KEY])
  const page = hostPageAction(tab, stored)
  if (!page || !(await isEnabled())) return
  const isHandled = handledHostPages.get(tab.id) === page.url
  handledHostPages.set(tab.id, page.url)
  const name = hostPageName(tab)
  if (page.action === 'copy') {
    if (isHandled) return
    const reply = await browser.tabs
      .sendMessage(tab.id, { type: 'tsundokuCopyLink', hostId: page.hostId, url: page.url }, { frameId: 0 })
      .catch(() => null)
    await notifyConfirmation(tab.id, copiedLinkToast({ name, ok: reply?.copied === true }))
    return
  }
  // The page of a check and the file's have the same address, so this one may load after the link was sent.
  const mayStart = normalizeHostStarts(stored[HOST_STARTS_STORAGE_KEY])[page.hostId] && startedHostPages.get(tab.id) !== page.url
  if (isHandled && !mayStart) return
  const known = await checkUrlsQuietly([page.url])
  if (known.offline) {
    // Tried again if the page is loaded once Tsundoku is open.
    handledHostPages.delete(tab.id)
    return
  }
  let isWaiting = ['pending', 'needs-you'].includes(known.marks[page.url]?.state)
  if (!known.statuses[page.url] && !isHandled) {
    const reply = await sendLink(page.url, page.url, tab.cookieStoreId ?? null)
    void pushSentUrlRestyle(tab.id, page.url, reply)
    if (reply.outcome !== 'alreadyHere') void notifyConfirmation(tab.id, sendLinkToast({ name, target: 'pending', ...reply }))
    isWaiting = reply.ok && reply.outcome !== 'nothing'
  }
  if (mayStart && isWaiting) await startHostDownload(tab.id, page, name)
}

/** Starts the download of a file host's page, for Tsundoku to take. Nothing happens while the page is still its check's. */
async function startHostDownload(tabId, page, name) {
  if (!(await currentTake()) || startedHostPages.get(tabId) === page.url) return
  startedHostPages.set(tabId, page.url)
  const reply = await browser.tabs
    .sendMessage(tabId, { type: 'tsundokuStartDownload', hostId: page.hostId }, { frameId: 0 })
    .catch(() => null)
  if (!reply?.found) startedHostPages.delete(tabId)
  else if (!reply.started) await notifyConfirmation(tabId, notStartedToast({ name }))
}

function fromApp(opened, message) {
  if (typeof message.replyTo === 'string') {
    const entry = waiting.get(message.replyTo)
    waiting.delete(message.replyTo)
    entry?.answer(message)
    return
  }
  if (message.type === 'config') {
    const updates = {}
    if (typeof message.take === 'boolean') {
      take = message.take
      hold = typeof message.hold === 'boolean' ? message.hold : take
      updates.lastTake = take
      updates.lastHold = hold
    }
    if (typeof message.customNotifications === 'boolean') {
      customNotifications = message.customNotifications
    }
    if (message.appearance) {
      const appearance = normalizeAppearance(message.appearance)
      if (app) app = { ...app, appearance }
      updates[APPEARANCE_STORAGE_KEY] = appearance
    }
    if (Object.keys(updates).length > 0) {
      void browser.storage.local.set(updates).catch(() => null)
    }
    return
  }
  if (message.type === 'downloadProgress' && message.progress) {
    currentProgressIndicator = message.progress
    void updateToolbarProgressIcon()
    return
  }
  if (message.type === 'downloadsSnapshot' && message.snapshot) {
    latestDownloadsSnapshot = message.snapshot
    broadcastPopupMessage({ type: 'downloadsSnapshot', snapshot: message.snapshot })
    return
  }
  if (message.type === 'urlStatusesChanged') {
    void notifyRestyleTabsUrlsChanged(message.revision)
    return
  }
  if (message.type === 'eraseDownload' && typeof message.downloadId === 'number') {
    browser.downloads.erase({ id: message.downloadId }).catch(() => null)
    return
  }
  if (message.type === 'adopted' && typeof message.offerId === 'string') {
    const ctx = offerContext.get(message.offerId)
    offerContext.delete(message.offerId)
    headerDownloads.forget(message.offerId)
    addBounded(adoptedOffers, message.offerId)
    const duplicate = message.duplicate === true
    records = upsertAdoptedRecord(records, {
      offerId: message.offerId,
      name: message.name,
      duplicate,
      maxRecords: KEPT_RECORDS,
    })
    browser.storage.session.set({ records }).catch(() => null)
    const alreadyNotified = shouldSuppressAdoptedToast(message.offerId, notifiedSuccessOffers)
    if (!alreadyNotified) {
      addBounded(notifiedSuccessOffers, message.offerId)
      const toast = adoptedToast({ name: message.name, duplicate, torrent: message.torrent === true })
      if (toast) void notifyConfirmation(ctx?.tabId ?? -1, toast, { afterClose: ctx?.afterClose })
    }
    const updates = {}
    for (const link of linksToMark(message)) updates[link] = 'downloaded'
    void broadcastUrlStatuses(ctx?.tabId ?? -1, updates, ctx?.afterClose)
    return
  }
  if (message.type === 'getCookies') void answerCookies(opened, message)
  if (message.type === 'getSiteCookies') void answerSiteCookies(opened, message)
}

/**
 * Every cookie of some domains, for what the person set to use this browser's sign-in in Tsundoku. Only a Chromium-based
 * browser gives them, as Tsundoku can't read its files; Tsundoku keeps none.
 */
async function answerSiteCookies(opened, message) {
  let cookies = []
  let refused = inChromium ? null : "Tsundoku reads this browser's sign-ins itself"
  try {
    if (!refused) {
      const found = await Promise.all((message.domains ?? []).map((domain) => browser.cookies.getAll({ domain })))
      cookies = found.flat()
    }
  } catch (error) {
    refused = String(error?.message ?? error)
  }
  try {
    opened.postMessage({ replyTo: message.id, cookies, refused })
  } catch {
    // Tsundoku left meanwhile.
  }
}

/** A site's cookies for Tsundoku, from the container it names: only for a site a download was offered from. */
async function answerCookies(opened, message) {
  await hostsReady
  let cookies = []
  let refused = null
  try {
    if (!offeredHostSet.has(new URL(message.url).host)) {
      refused = 'no download was offered from this site'
    } else {
      const query = { url: message.url }
      if (message.storeId) query.storeId = message.storeId
      cookies = (await browser.cookies.getAll(query)).map(({ name, value }) => ({ name, value }))
    }
  } catch (error) {
    refused = String(error?.message ?? error)
  }
  try {
    opened.postMessage({ replyTo: message.id, cookies, refused })
  } catch {
    // Tsundoku left meanwhile.
  }
}

// What the browser sent -----------------------------------------------------------------------------------------------

browser.webRequest.onSendHeaders.addListener(
  (details) => {
    const known = sent.get(details.requestId)
    const entry = {
      at: Date.now(),
      headers: details.requestHeaders ?? [],
      // A redirect keeps the request's ID: the first address is the one the person followed.
      firstUrl: known?.firstUrl ?? details.url,
      method: details.method,
      type: details.type,
      storeId: details.cookieStoreId ?? null,
      page: details.originUrl ?? null,
    }
    sent.set(details.requestId, entry)
    trim(sent, KEPT_REQUESTS)
    for (const [address, old] of sentByAddress) {
      if (entry.at - old.at < REQUEST_AGE_MS) break
      sentByAddress.delete(address)
    }
    sentByAddress.delete(details.url)
    sentByAddress.set(details.url, entry)
    trim(sentByAddress, KEPT_REQUESTS)
  },
  { urls: ['<all_urls>'], types: [...CAUGHT_FRAMES, 'other'] },
  ['requestHeaders'],
)

function forget(details) {
  sent.delete(details.requestId)
}
browser.webRequest.onCompleted.addListener(forget, { urls: ['<all_urls>'], types: [...CAUGHT_FRAMES, 'other'] })
browser.webRequest.onErrorOccurred.addListener(forget, { urls: ['<all_urls>'], types: [...CAUGHT_FRAMES, 'other'] })

// Video stream detection (HLS / DASH / progressive) -------------------------------------------------------------------

const STREAM_TYPES = ['xmlhttprequest', 'media', 'other', 'object', 'sub_frame', 'main_frame']

function getOrCreateTabEntry(tabId) {
  let entry = tabStreams.get(tabId)
  if (!entry) {
    entry = { pageUrl: '', pageTitle: '', streams: [], revealSuppressed: false }
    tabStreams.set(tabId, entry)
    void browser.tabs
      .get(tabId)
      .then((tab) => {
        if (!tab || tab.incognito) return
        if (!entry.pageUrl && /^https?:/i.test(tab.url ?? '')) entry.pageUrl = tab.url
        if (!entry.pageTitle && tab.title) entry.pageTitle = tab.title
        for (const stream of entry.streams) stream.pageUrl ??= entry.pageUrl || null
        updateTabStreamBadge(tabId, tab.url)
        keepStreams()
      })
      .catch(() => null)
  }
  return entry
}

function recordDetectedStream(tabId, candidate) {
  const entry = getOrCreateTabEntry(tabId)
  entry.streams = upsertTabStream(entry.streams, candidate)
  updateTabStreamBadge(tabId, entry.pageUrl)
  keepStreams()
}

/** Adds what a stream's manifest says of it (its best quality, its parts, whether it's protected). */
function recordManifest(tabId, candidate, text) {
  const info = candidate.kind === 'hls' ? inspectHlsManifest(text, candidate.url) : inspectDashManifest(text)
  recordDetectedStream(tabId, {
    ...candidate,
    resolution: info.resolution ?? candidate.resolution,
    isMaster: candidate.kind === 'hls' ? info.isMaster : false,
    variants: info.variants ?? candidate.variants,
    drm: Boolean(candidate.drm || info.drm),
    drmSystem: info.drmSystem ?? candidate.drmSystem,
  })
}

/** Manifests asked for already in Chromium, by tab and address: a live one is fetched by its page every few seconds. */
const askedManifests = new Set()

/** Chromium shows no extension what a page receives, so the manifest is asked for again. */
async function askForManifest(tabId, candidate) {
  const key = `${tabId} ${normalizeStreamKey(candidate.url)}`
  if (askedManifests.has(key)) return
  addBounded(askedManifests, key)
  try {
    const answer = await fetch(candidate.url, { credentials: 'include' })
    if (!answer.ok || Number(answer.headers.get('content-length')) >= MAX_MANIFEST_INSPECT_BYTES) return
    const text = await answer.text()
    if (text.length < MAX_MANIFEST_INSPECT_BYTES && tabStreams.has(tabId)) recordManifest(tabId, candidate, text)
  } catch {
    // The site answers its own pages only: the stream is listed without its quality.
  }
}

function inspectManifestResponse(details, candidate) {
  if (typeof browser.webRequest.filterResponseData !== 'function') {
    void askForManifest(details.tabId, candidate)
    return
  }
  let filter
  try {
    filter = browser.webRequest.filterResponseData(details.requestId)
  } catch {
    return
  }
  const chunks = []
  let total = 0
  const decoder = new TextDecoder()

  filter.ondata = (event) => {
    try {
      filter.write(event.data)
    } catch {
      // Response stream closed early.
    }
    if (total < MAX_MANIFEST_INSPECT_BYTES) {
      chunks.push(decoder.decode(event.data, { stream: true }))
      total += event.data.byteLength
    }
  }
  filter.onstop = () => {
    try {
      filter.close()
    } catch {
      // Already closed.
    }
    if (total >= MAX_MANIFEST_INSPECT_BYTES) return
    recordManifest(details.tabId, candidate, chunks.join('') + decoder.decode())
  }
  filter.onerror = () => {
    try {
      filter.disconnect()
    } catch {
      // Ignore disconnect errors.
    }
  }
}

browser.webRequest.onSendHeaders.addListener(
  (details) => {
    if (details.incognito || details.tabId < 0 || enabled === false || detectStreams === false) return
    const headers = filterStreamHeaders(details.requestHeaders ?? [])
    streamSent.set(details.requestId, {
      at: Date.now(),
      headers,
      storeId: details.cookieStoreId ?? null,
      page: details.originUrl ?? details.documentUrl ?? null,
      frameId: typeof details.frameId === 'number' ? details.frameId : 0,
    })
    trim(streamSent, KEPT_REQUESTS)
  },
  { urls: ['<all_urls>'], types: STREAM_TYPES },
  ['requestHeaders'],
)

function forgetStreamSent(details) {
  streamSent.delete(details.requestId)
}
browser.webRequest.onCompleted.addListener(forgetStreamSent, { urls: ['<all_urls>'], types: STREAM_TYPES })
browser.webRequest.onErrorOccurred.addListener(forgetStreamSent, { urls: ['<all_urls>'], types: STREAM_TYPES })

const streamHeadersExtra =
  typeof browser.webRequest.filterResponseData === 'function'
    ? ['blocking', 'responseHeaders']
    : ['responseHeaders']

browser.webRequest.onHeadersReceived.addListener(
  (details) => {
    if (details.incognito || details.tabId < 0 || enabled === false || detectStreams === false) return {}
    const classified = classifyStreamResponse({
      url: details.url,
      statusCode: details.statusCode,
      method: details.method,
      responseHeaders: details.responseHeaders ?? [],
    })
    if (!classified) return {}

    const req = streamSent.get(details.requestId)
    const entry = getOrCreateTabEntry(details.tabId)
    const pageUrl =
      entry.pageUrl ||
      req?.page ||
      details.originUrl ||
      details.documentUrl ||
      null
    if (!entry.pageUrl && pageUrl && details.type === 'main_frame') entry.pageUrl = pageUrl

    const candidate = {
      id: `v${nextStreamId++}`,
      url: details.url,
      kind: classified.kind,
      container: classified.container,
      mime: classified.mime,
      name: classified.name,
      size: classified.size,
      resolution: null,
      isMaster: false,
      variants: [],
      drm: false,
      drmSystem: null,
      at: Date.now(),
      frameId: typeof details.frameId === 'number' ? details.frameId : (req?.frameId ?? 0),
      storeId: details.cookieStoreId ?? req?.storeId ?? null,
      pageUrl,
      pageTitle: entry.pageTitle || null,
      headers: req?.headers ?? [],
    }
    recordDetectedStream(details.tabId, candidate)
    if (classified.kind === 'hls' || classified.kind === 'dash') {
      inspectManifestResponse(details, candidate)
    }
    return {}
  },
  { urls: ['<all_urls>'], types: STREAM_TYPES },
  streamHeadersExtra,
)

browser.tabs?.onRemoved.addListener((tabId) => {
  if (tabStreams.delete(tabId)) keepStreams()
})

browser.tabs?.onActivated.addListener((activeInfo) => {
  if (typeof activeInfo?.tabId === 'number') updateTabStreamBadge(activeInfo.tabId)
})

browser.tabs?.onUpdated.addListener((tabId, changeInfo, tab) => {
  if (changeInfo.url) {
    const cleanNext = changeInfo.url.split('#')[0]
    const prev = tabStreams.get(tabId)
    const cleanPrev = (prev?.pageUrl || '').split('#')[0]
    if (!prev || (cleanNext && cleanPrev && cleanNext !== cleanPrev)) {
      tabStreams.set(tabId, {
        pageUrl: changeInfo.url,
        pageTitle: tab?.title ?? '',
        streams: [],
        revealSuppressed: false,
      })
      updateTabStreamBadge(tabId, changeInfo.url)
      for (const key of askedManifests) if (key.startsWith(`${tabId} `)) askedManifests.delete(key)
      if (prev?.streams.length) keepStreams()
    } else if (prev && !prev.pageUrl) {
      prev.pageUrl = changeInfo.url
    }
  }
  if (typeof changeInfo.title === 'string') {
    const entry = tabStreams.get(tabId)
    if (entry) {
      entry.pageTitle = changeInfo.title
      for (const stream of entry.streams) {
        if (!stream.pageTitle) stream.pageTitle = changeInfo.title
      }
    }
  }
})

// A download at its headers -------------------------------------------------------------------------------------------

function header(headers, name) {
  return headers?.find((entry) => entry.name.toLowerCase() === name)?.value ?? null
}

/** The file name a Content-Disposition header gives, `filename*` first, or null when it's empty or blank. */
function nameIn(disposition) {
  if (!disposition) return null
  const extended = /filename\*\s*=\s*[^';]*'[^';]*'([^;]+)/i.exec(disposition)
  if (extended) {
    try {
      const name = decodeURIComponent(extended[1].trim()).trim()
      if (name) return name
    } catch {
      // Not UTF-8 after all: the plain name below.
    }
  }
  const quoted = /filename\s*=\s*"((?:[^"\\]|\\.)*)"/i.exec(disposition)
  if (quoted) return quoted[1].replace(/\\(.)/g, '$1').trim() || null
  const plain = /filename\s*=\s*([^;]+)/i.exec(disposition)
  return plain?.[1].trim() || null
}

function lastPart(address) {
  try {
    const parts = new URL(address).pathname.split('/').filter(Boolean)
    return decodeURIComponent(parts.at(-1) ?? '') || 'download'
  } catch {
    return 'download'
  }
}

/** What an answer's headers say of a download, or null for an answer the browser will show. */
function downloadIn(details) {
  if (details.statusCode !== 200) return null
  const disposition = header(details.responseHeaders, 'content-disposition')
  const kind = (header(details.responseHeaders, 'content-type') ?? '').split(';')[0].trim().toLowerCase()
  const attachment = disposition !== null && /^\s*attachment/i.test(disposition)
  if (!attachment && !DOWNLOAD_TYPES.has(kind)) return null
  const length = (header(details.responseHeaders, 'content-length') ?? '').trim()
  // A compressed answer's length isn't the file's.
  const encoded = header(details.responseHeaders, 'content-encoding') !== null
  return {
    why: attachment ? 'attachment' : 'type',
    name: nameIn(disposition) ?? lastPart(details.url),
    kind,
    size: /^\d+$/.test(length) && !encoded ? Number(length) : null,
  }
}

function newOffer(fields) {
  const offer = { id: `o${Date.now().toString(36)}-${nextOffer}`, ...fields }
  nextOffer += 1
  rememberHost(offer.url)
  rememberHost(offer.firstUrl)
  return offer
}

function holdFor(offer) {
  return offer.firstUrl && offer.firstUrl !== offer.url ? REDIRECT_HOLD_MS : HOLD_MS
}

/** A download the extension doesn't offer: a form's answer, which can't be asked for again without sending the form. */
async function notOffered(address, name, method) {
  const id = `n${Date.now().toString(36)}-${nextOffer}`
  nextOffer += 1
  record('notOffered', { name, method })
  if (await reach()) tell('event', { name: 'notOffered', data: { id, url: address, name, method } })
}

/** Offers a download in Look mode without holding or cancelling the browser's copy. */
async function settleLook(offer) {
  const holdMs = holdFor(offer)
  const started = performance.now()
  const verdict = await ask('offer', { offer, mode: 'look' }, ANSWER_MS)
  const ms = Math.round(performance.now() - started)
  const answered = verdict !== null && !verdict.error
  record('decision', {
    name: offer.name,
    answered,
    taken: false,
    match: answered ? verdict.match === true : null,
    reason: answered ? verdict.reason : verdict?.error === 'noApp' ? "Tsundoku isn't running" : 'no answer in time',
    ms,
    late: ms > holdMs,
  })
  tell('decision', { offerId: offer.id, cancelled: false, answered, ms, holdMs })
}

/** Records, notifies Tsundoku, and displays the final Take/Leave confirmation for an offer. */
function finalizeTakeDecision(offer, verdict, outcome = { cancelled: false }, { ms, holdMs, confirmContext = {} } = {}) {
  const answered = verdict !== null && !verdict.error
  const cancelled = outcome.cancelled === true
  const duplicate = verdict?.duplicate === true
  const browserFinished = outcome.browserFinished === true
  const pickedFolder = outcome.pickedFolder === true
  const userCancelled = outcome.userCancelled === true
  const alreadyAdopted = outcome.alreadyAdopted === true || adoptedOffers.has(offer.id)
  const reason = answered
    ? pickedFolder
      ? 'you picked a folder for this download'
      : userCancelled
        ? 'cancelled in the browser'
        : !cancelled && verdict?.take === true && verdict?.match === true
          ? 'the browser had finished'
          : verdict.reason
    : verdict?.error === 'noApp'
      ? "Tsundoku isn't running"
      : 'no answer in time'

  if (!alreadyAdopted) {
    record('decision', {
      offerId: offer.id,
      name: offer.name,
      answered,
      taken: cancelled,
      duplicate,
      browserFinished,
      match: answered ? verdict.match === true : null,
      reason,
      ms,
      late: !cancelled && !browserFinished && !pickedFolder && !userCancelled && ms > holdMs,
    })
  }
  tell('decision', {
    offerId: offer.id,
    cancelled,
    answered,
    ms,
    holdMs,
    browserFinished,
    pickedFolder,
    userCancelled,
    path: outcome.path ?? null,
    bytes: outcome.bytes ?? null,
    downloadId: outcome.downloadId ?? null,
  })
  const toast = downloadToast({
    name: offer.name,
    answered,
    taken: cancelled,
    duplicate,
    isTorrent: Boolean(verdict?.torrent) || isTorrentOffer(offer),
    browserFinished,
    pickedFolder,
    userCancelled,
    alreadyAdopted,
    verdict,
    reason,
  })
  if (toast) {
    if (isSuccessNotification(toast, { taken: cancelled, duplicate, browserFinished, verdict })) {
      addBounded(notifiedSuccessOffers, offer.id)
    }
    void notifyConfirmation(confirmContext.tabId ?? -1, toast, {
      afterClose: confirmContext.afterClose,
    })
  }
  if (cancelled || (browserFinished && verdict?.take === true && verdict?.match === true)) {
    const status = duplicate ? 'downloaded' : 'queued'
    const updates = {}
    for (const link of linksToMark(offer)) updates[link] = status
    void broadcastUrlStatuses(confirmContext.tabId ?? -1, updates, confirmContext.afterClose)
  }
  return cancelled
}

/** Offers a download in Take mode (`via: "downloads"`), cancelling the browser's copy only if Tsundoku matched. */
async function settleTake(offer, holdMs, cancelBrowsers, confirmContext = {}) {
  offerContext.set(offer.id, {
    tabId: confirmContext.tabId ?? -1,
    afterClose: confirmContext.afterClose,
  })
  trim(offerContext, KEPT_REQUESTS)
  const started = performance.now()
  const verdict = await ask('offer', { offer, mode: 'take' }, holdMs)
  const ms = Math.round(performance.now() - started)
  let outcome = { cancelled: false }
  if (verdict?.take === true && verdict?.match === true) {
    outcome = await cancelBrowsers()
  }
  return finalizeTakeDecision(offer, verdict, outcome, { ms, holdMs, confirmContext })
}

/** A tab opened only for a download stays empty once the download is cancelled: close it as the browser would. */
function closeIfLeftBlank(details) {
  if (details.type !== 'main_frame' || details.tabId < 0) return Promise.resolve(false)
  return new Promise((resolve) => {
    setTimeout(async () => {
      let closed = false
      try {
        const tab = await browser.tabs.get(details.tabId)
        if (tab.url === 'about:blank') {
          await browser.tabs.remove(tab.id)
          closed = true
        }
      } catch {
        // The tab is gone already.
      }
      resolve(closed)
    }, 400)
  })
}

/**
 * The offer for a download at its headers, made at once: a small file is done in moments, and the browser's request
 * is forgotten then.
 */
function pruneRecentHeaders(now = Date.now()) {
  for (const [address, entry] of recentHeaders) {
    if (now - entry.at >= RECENT_HEADER_MS) recentHeaders.delete(address)
  }
  trim(recentHeaders, KEPT_REQUESTS)
}

function takeRecentHeaderOffer(url) {
  pruneRecentHeaders()
  const entry = recentHeaders.get(url)
  if (!entry) return null
  for (const [address, candidate] of recentHeaders) {
    if (candidate.id === entry.id) recentHeaders.delete(address)
  }
  return entry.id
}

function offerAtHeaders(details, found, skipDuplicate = false) {
  const request = sent.get(details.requestId)
  const offer = newOffer({
    via: 'headers',
    url: details.url,
    firstUrl: request?.firstUrl ?? details.url,
    name: found.name,
    size: found.size,
    kind: found.kind,
    why: found.why,
    page: details.originUrl ?? null,
    storeId: details.cookieStoreId ?? null,
    frame: details.type,
    skipDuplicate,
    headers: request?.headers ?? [],
  })
  const now = Date.now()
  pruneRecentHeaders(now)
  recentHeaders.set(offer.url, { id: offer.id, at: now })
  recentHeaders.set(offer.firstUrl, { id: offer.id, at: now })
  trim(recentHeaders, KEPT_REQUESTS)
  return offer
}

/**
 * The page a download was started from, in Chromium, which names only its site: the one its tab shows, or the one that
 * opened its tab. `null` when no page asked for it, as with an address typed in.
 */
async function pageBehind(details) {
  if (!details.initiator || details.initiator === 'null' || details.tabId < 0) return null
  const isPage = (address) => /^https?:/i.test(address ?? '') && address !== details.url
  try {
    const tab = await browser.tabs.get(details.tabId)
    if (isPage(tab.url)) return tab.url
    const opener = tab.openerTabId === undefined ? null : await browser.tabs.get(tab.openerTabId)
    if (isPage(opener?.url)) return opener.url
  } catch {
    // The tab is gone already.
  }
  return `${details.initiator}/`
}

/** What the browser would send for an address, when its request came before this page was put to sleep. */
async function headersFor(address, page) {
  const cookies = await browser.cookies.getAll({ url: address }).catch(() => [])
  const pairs = cookies.filter(({ name }) => name).map(({ name, value }) => `${name}=${value}`)
  return [
    { name: 'User-Agent', value: navigator.userAgent },
    ...(page ? [{ name: 'Referer', value: page }] : []),
    ...(pairs.length > 0 ? [{ name: 'Cookie', value: pairs.join('; ') }] : []),
  ]
}

/** In Chromium, keeps a download waiting for its name until `handled` says whether Tsundoku takes it. */
function holdUntilNamed(offer, handled) {
  heldOffers.set(
    offer.id,
    handled.then(({ cancel }) => cancel === true).catch(() => false),
  )
  // Not every answer becomes a download: another extension may have cancelled it.
  setTimeout(() => heldOffers.delete(offer.id), RECENT_HEADER_MS)
}

async function handleHeaders(details, offer) {
  if (!(await isEnabled())) return {}
  if (inChromium) {
    offer.page ??= await pageBehind(details)
    if (offer.headers.length === 0) offer.headers = await headersFor(offer.url, offer.page)
  }
  if (!(await currentHold())) {
    void settleLook(offer)
    return {}
  }
  const holdMs = holdFor(offer)
  offerContext.set(offer.id, { tabId: details.tabId })
  trim(offerContext, KEPT_REQUESTS)
  headerDownloads.track(offer.id)

  const started = performance.now()
  const verdictPromise = ask('offer', { offer, mode: 'take' }, LATE_TAKE_MS)

  const result = await runTwoPhaseHeaderTake({
    offer,
    holdMs,
    verdictPromise,
    isAlreadyAdopted: (offerId) => adoptedOffers.has(offerId),
    onPhase1Result: (verdict, cancelAtHeaders) => {
      headerDownloads.forget(offer.id)
      const ms = Math.round(performance.now() - started)
      if (!cancelAtHeaders) {
        finalizeTakeDecision(offer, verdict, { cancelled: false }, { ms, holdMs, confirmContext: { tabId: details.tabId } })
        return
      }
      const afterClose = closeIfLeftBlank(details)
      offerContext.set(offer.id, { tabId: details.tabId, afterClose })
      finalizeTakeDecision(offer, verdict, { cancelled: true }, { ms, holdMs, confirmContext: { tabId: details.tabId, afterClose } })
    },
    onPhase2Take: async () => {
      const dl = await headerDownloads.waitForDownload(offer.id, DOWNLOAD_CREATE_WAIT_MS)
      if (!dl?.downloadId) return { cancelled: false }
      if (dl.state === 'complete') {
        return {
          cancelled: false,
          browserFinished: true,
          path: dl.filename || null,
          bytes: dl.fileSize,
          downloadId: dl.downloadId,
        }
      }
      if (dl.state === 'interrupted' && dl.error === 'USER_CANCELED') {
        return { cancelled: false, userCancelled: true }
      }
      return cancelBrowserDownload(dl.downloadId, { checkPickedFolder: true })
    },
    onPhase2Settled: (verdict, outcome) => {
      headerDownloads.forget(offer.id)
      const ms = Math.round(performance.now() - started)
      const afterClose = outcome.cancelled ? closeIfLeftBlank(details) : Promise.resolve(false)
      offerContext.set(offer.id, { tabId: details.tabId, afterClose })
      finalizeTakeDecision(offer, verdict, outcome, {
        ms,
        holdMs: LATE_TAKE_MS,
        confirmContext: { tabId: details.tabId, afterClose },
      })
    },
  })

  if (result.cancelAtHeaders) return { cancel: true }
  void result.phase2
  return {}
}

/** Extracts a `magnet:` redirect target from a 3xx response. */
function magnetLocationIn(details) {
  if (![301, 302, 303, 307, 308].includes(details.statusCode)) return null
  const location = header(details.responseHeaders, 'location')?.trim() ?? ''
  return /^magnet:/i.test(location) ? location : null
}

function magnetDisplayName(magnetUrl) {
  try {
    const dn = new URL(magnetUrl).searchParams.get('dn')?.trim()
    if (dn) return dn
  } catch {
    // Fallback below.
  }
  return 'Magnet Link'
}

async function handleMagnet(magnetUrl, page, skipDuplicate = false, confirmContext = {}) {
  if (!(await isEnabled()) || !(await currentHold())) return false
  const name = magnetDisplayName(magnetUrl)
  const started = performance.now()
  const reply = await ask(
    'magnet',
    { url: magnetUrl, page: page ?? null, skipDuplicate: Boolean(skipDuplicate) },
    HOLD_MS,
  )
  const ms = Math.round(performance.now() - started)
  const answered = reply !== null && !reply.error
  const handled = reply?.handled === true
  record('decision', {
    name,
    answered,
    taken: handled,
    duplicate: false,
    match: handled,
    reason: handled
      ? 'the file'
      : reply?.error === 'noApp'
        ? "Tsundoku isn't running"
        : (reply?.reason ?? 'left to the browser'),
    ms,
    late: ms > HOLD_MS,
  })
  const toast = magnetToast({ name, answered, handled, reply })
  if (toast) {
    void notifyConfirmation(confirmContext.tabId ?? -1, toast, {
      afterClose: confirmContext.afterClose,
    })
  }
  if (handled && shouldScanUrl(magnetUrl)) {
    void broadcastUrlStatuses(confirmContext.tabId ?? -1, { [magnetUrl]: 'queued' }, confirmContext.afterClose)
  }
  return handled
}

async function handleMagnetRedirect(details, magnetUrl, skipDuplicate = false) {
  let finishClose = () => {}
  const afterClose = new Promise((resolve) => {
    finishClose = resolve
  })
  const handled = await handleMagnet(magnetUrl, details.originUrl ?? null, skipDuplicate, {
    tabId: details.tabId,
    afterClose,
  })
  if (!handled) {
    finishClose(false)
    return {}
  }
  void closeIfLeftBlank(details).then(finishClose)
  return { cancel: true }
}

// Blocking so Take/Rules mode can hold headers, and Look mode captures offers before Firefox forgets small requests.
browser.webRequest.onHeadersReceived.addListener(
  (details) => {
    const request = sent.get(details.requestId)
    const candidateUrls = [details.url, request?.firstUrl]
    // Chromium asks the person about the magnet's app in any case, so it's left to that.
    const magnetUrl = inChromium ? null : magnetLocationIn(details)
    if (magnetUrl && !details.incognito && enabled !== false) {
      if (isRecentBypassed(candidateUrls)) return
      const modifier = consumeClickModifier({
        tabId: details.tabId,
        urls: candidateUrls,
        pages: [details.originUrl, request?.page],
      })
      if (modifier === 'bypass') {
        markBypassed(candidateUrls)
        void notifyBypassed({
          url: magnetUrl,
          name: magnetDisplayName(magnetUrl),
          page: details.originUrl ?? null,
          mime: '',
          size: null,
        })
        return
      }
      if (enabled === true && hold === false) return
      return handleMagnetRedirect(details, magnetUrl, modifier === 'skipDuplicate')
    }
    const found = downloadIn(details)
    if (!found || details.incognito || enabled === false) return
    if (isRecentBypassed(candidateUrls)) return
    const modifier = consumeClickModifier({
      tabId: details.tabId,
      urls: candidateUrls,
      pages: [details.originUrl, request?.page],
    })
    if (modifier === 'bypass') {
      markBypassed(candidateUrls)
      void notifyBypassed({
        url: details.url,
        name: found.name,
        page: details.originUrl ?? null,
        mime: found.kind,
        size: found.size,
      })
      return
    }
    if (details.method !== 'GET') {
      void isEnabled().then((on) => on && notOffered(details.url, found.name, details.method))
      return
    }
    const offer = offerAtHeaders(details, found, modifier === 'skipDuplicate')
    if (inChromium) {
      holdUntilNamed(offer, handleHeaders(details, offer))
      return
    }
    if (enabled === true && hold === false) {
      void settleLook(offer)
      return
    }
    return handleHeaders(details, offer)
  },
  { urls: ['<all_urls>'], types: CAUGHT_FRAMES },
  ['blocking', 'responseHeaders'],
)

// A download the browser started --------------------------------------------------------------------------------------

function fileName(filePath) {
  return String(filePath ?? '').split(/[\\/]/).at(-1) || 'download'
}

async function cancelBrowserDownload(id, { checkPickedFolder = false } = {}) {
  const [latest] = await browser.downloads.search({ id })
  const decision = await classifyBrowserDownload(latest, {
    isPickedFolder: checkPickedFolder
      ? async (filePath) => (await ask('isPickedFolder', { path: filePath }, 2000))?.picked === true
      : null,
  })
  if (decision.action === 'cancel') {
    // Drop the download mapping before cancelling so our own Phase 2 cancel never emits `browserInterrupted`.
    offerByDownloadId.delete(id)
    await browser.downloads.cancel(id)
    await browser.downloads.erase({ id })
  }
  return decision.outcome
}

// The browser asks for a name only once it has the download's headers, and goes on when it has an answer. The file is
// already coming in meanwhile, out of the person's sight.
browser.downloads.onDeterminingFilename?.addListener((item, suggest) => {
  const offerId = offerByDownloadId.get(item.id)
  const taken = offerId && heldOffers.get(offerId)
  if (!taken) return false
  void taken
    .then(async (cancel) => {
      heldOffers.delete(offerId)
      if (!cancel) return false
      offerByDownloadId.delete(item.id)
      await browser.downloads.cancel(item.id)
      await browser.downloads.erase({ id: item.id })
      return true
    })
    .catch(() => false)
    .then((cancelled) => {
      if (!cancelled) suggest()
    })
  return true
})

async function created(item) {
  if (isExtensionInitiatedDownload(item)) return
  if (item.incognito || !/^https?:/i.test(item.url)) return
  if (isRecentBypassed([item.url])) return
  const headerOfferId =
    takeRecentHeaderOffer(item.url) ?? (item.finalUrl ? takeRecentHeaderOffer(item.finalUrl) : null)
  if (headerOfferId) {
    offerByDownloadId.set(item.id, headerOfferId)
    trim(offerByDownloadId, KEPT_REQUESTS)
    headerDownloads.noteCreated(headerOfferId, item)
    return
  }
  // Chromium names a download only later, once the person picked its place when it asks for one (`changed`).
  if (inChromium && !item.filename) {
    unnamedDownloads.set(item.id, null)
    trim(unnamedDownloads, KEPT_REQUESTS)
    return
  }
  if (!(await isEnabled())) {
    unnamedDownloads.delete(item.id)
    return
  }

  // It never passed the headers: a link with the download attribute, Save Link As… The browser is downloading it.
  const known = sentByAddress.get(item.url)
  const request = known && Date.now() - known.at < REQUEST_AGE_MS ? known : null
  const name = fileName(item.filename)
  const size = item.totalBytes > 0 ? item.totalBytes : null
  const mime = item.mime ?? ''
  const page = item.referrer || request?.page || null
  const modifier = consumeClickModifier({
    tabId: -1,
    urls: [item.url],
    pages: [page],
  })
  if (modifier === 'bypass') {
    markBypassed([item.url])
    void notifyBypassed({ url: item.url, name, page, mime, size })
    return
  }
  if (request && request.method !== 'GET') {
    void notOffered(item.url, name, request.method)
    return
  }
  const offer = newOffer({
    via: 'downloads',
    url: item.url,
    firstUrl: item.url,
    name,
    size,
    kind: mime,
    why: 'started',
    page,
    storeId: item.cookieStoreId ?? request?.storeId ?? null,
    frame: request?.type ?? null,
    path: item.filename || null,
    downloadId: item.id,
    skipDuplicate: modifier === 'skipDuplicate',
    headers: request?.headers ?? [],
  })
  offerByDownloadId.set(item.id, offer.id)
  trim(offerByDownloadId, KEPT_REQUESTS)
  const settled = (await currentHold())
    ? settleTake(offer, ANSWER_MS, () => cancelBrowserDownload(item.id), { tabId: -1 })
    : settleLook(offer)
  const finished = unnamedDownloads.get(item.id)
  unnamedDownloads.delete(item.id)
  if (finished && (await reach())) finishedInBrowser(offer.id, finished)
  await settled
}

/** Tells Tsundoku the browser has a download's whole file. */
function finishedInBrowser(offerId, item) {
  offerByDownloadId.delete(item.id)
  tell('browserFinished', {
    offerId,
    downloadId: item.id,
    path: item.filename || null,
    bytes: item.fileSize ?? null,
  })
}

async function changed(delta) {
  const named = Boolean(delta.filename?.current) && unnamedDownloads.has(delta.id)
  if (!delta.state && !named) return
  const [item] = await browser.downloads.search({ id: delta.id })
  if (isExtensionInitiatedDownload(item)) return
  if (named && item) void created(item)
  if (!delta.state) return
  if (unnamedDownloads.has(delta.id)) {
    // Over before it was offered: `created` says so once it is.
    if (delta.state.current === 'complete' && item) unnamedDownloads.set(delta.id, item)
    else if (delta.state.current === 'interrupted') unnamedDownloads.delete(delta.id)
    return
  }
  const offerId =
    offerByDownloadId.get(delta.id) ?? (item ? takeRecentHeaderOffer(item.url) : null)
  if (!offerId) return
  headerDownloads.noteChanged(offerId, delta, item)
  if (delta.state.current === 'complete') {
    finishedInBrowser(offerId, item ?? { id: delta.id })
  } else if (delta.state.current === 'interrupted') {
    offerByDownloadId.delete(delta.id)
    tell('event', { name: 'browserInterrupted', data: { offerId, error: item?.error ?? null } })
  }
}

browser.downloads.onCreated.addListener((item) => void created(item))
browser.downloads.onChanged.addListener((delta) => void changed(delta))

function floatingReplyStatus(reply) {
  if (!reply?.ok) {
    return reply?.error === "Tsundoku isn't running" ? 'offline' : 'failed'
  }
  if (reply.outcome === 'alreadyHere') return 'alreadyHere'
  if (reply.outcome === 'pending' || reply.outcome === 'torrents') return 'sent'
  return 'failed'
}

// Messages from popup and `page.js` content script --------------------------------------------------------------------

browser.runtime.onMessage.addListener((message, sender) => {
  if (message?.type === 'floatingVideoConfig') {
    if (sender?.tab?.incognito) {
      return Promise.resolve({ active: false, enabled: false, hidden: true })
    }
    return (async () => {
      const on = await isEnabled()
      const stored = await browser.storage.local.get([
        ...FLOATING_VIDEO_STORAGE_KEYS,
        APPEARANCE_STORAGE_KEY,
        THEME_OVERRIDE_STORAGE_KEY,
      ])
      const floating = normalizeFloatingVideoSettings(stored)
      const host = normalizeHost(sender?.tab?.url || message.host || '')
      const hidden = isFloatingVideoHidden(host, floating.hiddenSites)
      const placement = getDomainPlacement(floating.positions, host)
      const appearance = normalizeAppearance(app?.appearance ?? stored?.[APPEARANCE_STORAGE_KEY])
      const themeOverride = normalizeThemeOverride(stored?.[THEME_OVERRIDE_STORAGE_KEY])
      return {
        active: on && floating.enabled && !hidden,
        enabled: on && floating.enabled,
        hidden,
        placement,
        appearance,
        themeOverride,
      }
    })()
  }
  if (message?.type === 'saveFloatingVideoPosition') {
    if (sender?.tab?.incognito) return Promise.resolve({ ok: false })
    return (async () => {
      const host = normalizeHost(sender?.tab?.url || message.host || '')
      if (!host || !message.placement) return { ok: false }
      const stored = await browser.storage.local.get(['floatingVideoPositions'])
      const nextPositions = saveDomainPlacement(stored?.floatingVideoPositions, host, message.placement)
      await browser.storage.local.set({ floatingVideoPositions: nextPositions })
      return { ok: true }
    })()
  }
  if (message?.type === 'hideFloatingVideoSite') {
    if (sender?.tab?.incognito) return Promise.resolve({ ok: false })
    return (async () => {
      const host = normalizeHost(sender?.tab?.url || message.host || '')
      if (!host) return { ok: false }
      const stored = await browser.storage.local.get(['floatingVideoHiddenSites'])
      const nextHidden = toggleHiddenSite(stored?.floatingVideoHiddenSites, host, true)
      await browser.storage.local.set({ floatingVideoHiddenSites: nextHidden })
      return { ok: true, hiddenSites: nextHidden }
    })()
  }
  if (message?.type === 'floatingVideoSend') {
    if (sender?.tab?.incognito) {
      return Promise.resolve({ ok: false, status: 'failed', error: 'Private windows are disabled.' })
    }
    return (async () => {
      const tabId = sender?.tab?.id ?? -1
      const frameId = typeof sender?.frameId === 'number' ? sender.frameId : -1
      const pageUrl = sender?.tab?.url || message.pageUrl || ''
      const frameUrl = message.frameUrl || sender?.url || ''
      const storeId = sender?.tab?.cookieStoreId ?? null
      await streamsReady
      const tabState = tabStreamState(tabId)
      const resolved = resolveFloatingVideoTarget({
        pageUrl,
        frameUrl,
        canonicalUrl: message.canonicalUrl ?? null,
        videoSrc: message.videoSrc ?? null,
        candidateUrls: Array.isArray(message.candidateUrls) ? message.candidateUrls : [],
        streams: tabState?.streams ?? [],
        frameId,
      })
      if (resolved.mode === 'none') {
        return { ok: false, status: 'playVideo' }
      }
      if (resolved.mode === 'drm') {
        return { ok: false, status: 'drm', drmSystem: resolved.drmSystem ?? null }
      }
      let reply
      if (resolved.mode === 'page') {
        reply = await sendLink(resolved.url, pageUrl || resolved.url, storeId)
        void pushSentUrlRestyle(tabId, resolved.url, reply)
      } else if (resolved.mode === 'stream') {
        reply = await sendStream(resolved.stream, tabId)
      } else {
        reply = await sendStream(
          {
            url: resolved.url,
            kind: resolved.kind,
            name: resolved.name,
            pageUrl,
            pageTitle: sender?.tab?.title ?? '',
            storeId,
            headers: [],
          },
          tabId,
        )
      }
      return {
        ok: Boolean(reply?.ok),
        status: floatingReplyStatus(reply),
        outcome: reply?.outcome ?? null,
        error: reply?.error ?? null,
      }
    })()
  }
  if (message?.type === 'clickModifier') {
    recordClickModifier(sender?.tab?.id ?? -1, message)
    return undefined
  }
  if (message?.type === 'streamDrm') {
    const tabId = sender?.tab?.id ?? -1
    const frameId = typeof sender?.frameId === 'number' ? sender.frameId : -1
    const entry = tabStreamState(tabId)
    if (entry) {
      for (const stream of entry.streams) {
        if (frameId < 0 || stream.frameId === frameId) {
          stream.drm = true
          stream.drmSystem ??= 'EME'
        }
      }
      entry.streams = entry.streams.slice()
      updateTabStreamBadge(tabId, entry.pageUrl)
    }
    return undefined
  }
  if (message?.type === 'sendStream' && typeof message.streamId === 'string') {
    return (async () => {
      let tabId = typeof message.tabId === 'number' && message.tabId >= 0 ? message.tabId : -1
      if (tabId < 0) {
        const [tab] = await browser.tabs.query({ active: true, currentWindow: true }).catch(() => [])
        tabId = tab?.id ?? -1
      }
      await streamsReady
      const entry = tabStreamState(tabId)
      const stream = entry?.streams.find((candidate) => candidate.id === message.streamId)
      if (!stream) return { ok: false, error: 'Stream expired — reload the page and try again.' }
      return sendStream(stream, tabId)
    })()
  }
  if (message?.type === 'revealTabStreams') {
    const tabId = typeof message.tabId === 'number' ? message.tabId : -1
    const entry = tabStreamState(tabId)
    if (entry) {
      entry.revealSuppressed = true
      updateTabStreamBadge(tabId, entry.pageUrl)
    }
    return Promise.resolve({ ok: true })
  }
  if (message?.type === 'magnetBypassed' && typeof message.url === 'string') {
    void notifyBypassed({
      url: message.url,
      name: magnetDisplayName(message.url),
      page: message.page ?? null,
      mime: '',
      size: null,
    })
    return undefined
  }
  if (message?.type === 'magnet' && typeof message.url === 'string') {
    return handleMagnet(message.url, message.page ?? null, message.skipDuplicate === true, {
      tabId: sender?.tab?.id ?? -1,
    }).then((handled) => ({ handled }))
  }
  if (message?.type === 'sendPage') {
    return (async () => {
      const [tab] = await browser.tabs.query({ active: true, currentWindow: true })
      if (!tab || tab.incognito || !/^https?:/i.test(tab.url ?? '')) {
        return { ok: false, error: "This page can't be sent to Tsundoku." }
      }
      const reply = await sendTabPage(tab)
      void pushSentUrlRestyle(tab.id ?? -1, tab.url, reply)
      return reply
    })()
  }
  if (message?.type === 'scanTabImages') {
    return (async () => {
      let tab = null
      if (typeof message.tabId === 'number' && message.tabId >= 0) {
        tab = await browser.tabs.get(message.tabId).catch(() => null)
      }
      if (!tab) {
        const [active] = await browser.tabs.query({ active: true, currentWindow: true }).catch(() => [])
        tab = active ?? null
      }
      if (!tab || tab.incognito || !/^https?:/i.test(tab.url ?? '')) {
        return { ok: false, error: "This page can't be scanned for images.", images: [] }
      }
      try {
        const scanned = await browser.tabs.sendMessage(tab.id, { type: 'scanPageImages' }, { frameId: 0 })
        const images = dedupeScannedImages(scanned?.images ?? [], MAX_SCANNED_IMAGES)
        return {
          ok: true,
          pageUrl: scanned?.pageUrl || tab.url,
          pageTitle: scanned?.pageTitle || tab.title || '',
          images,
        }
      } catch {
        return {
          ok: false,
          error: 'Reload this tab to scan its images.',
          images: [],
        }
      }
    })()
  }
  if (message?.type === 'sendImages') {
    return (async () => {
      let tab = null
      if (typeof message.tabId === 'number' && message.tabId >= 0) {
        tab = await browser.tabs.get(message.tabId).catch(() => null)
      }
      if (!tab) {
        const [active] = await browser.tabs.query({ active: true, currentWindow: true }).catch(() => [])
        tab = active ?? null
      }
      if (!tab || tab.incognito) {
        return { ok: false, error: 'Images cannot be sent from a private window.' }
      }
      const rawImages = Array.isArray(message.images) ? message.images : []
      const cleaned = dedupeScannedImages(rawImages, MAX_SCANNED_IMAGES).map((img) => ({
        url: img.url,
        name: img.name || '',
        format: img.format || '',
        width: img.width > 0 ? img.width : null,
        height: img.height > 0 ? img.height : null,
      }))
      if (cleaned.length === 0) {
        return { ok: false, error: 'Select at least one image to send.' }
      }
      const pageUrl =
        typeof message.pageUrl === 'string' && /^https?:/i.test(message.pageUrl)
          ? message.pageUrl
          : /^https?:/i.test(tab.url ?? '')
            ? tab.url
            : ''
      const pageTitle = typeof message.pageTitle === 'string' ? message.pageTitle : tab.title ?? ''
      const packageName =
        typeof message.packageName === 'string' && message.packageName.trim()
          ? message.packageName.trim()
          : null

      rememberHost(pageUrl)
      for (const img of cleaned) {
        rememberHost(img.url)
      }

      const headers = []
      if (pageUrl) {
        headers.push({ name: 'Referer', value: pageUrl })
        try {
          headers.push({ name: 'Origin', value: new URL(pageUrl).origin })
        } catch {
          /* ignore */
        }
      }

      const batch = {
        images: cleaned,
        pageUrl: pageUrl || null,
        pageTitle: pageTitle || null,
        storeId: tab.cookieStoreId ?? null,
        packageName,
        headers,
      }
      const reply = await ask('sendImages', { batch }, 15_000)
      if (!reply || reply.error) {
        const rawError = reply?.error ?? null
        return {
          ok: false,
          error:
            rawError === 'noApp'
              ? "Tsundoku isn't running"
              : rawError ?? "Tsundoku didn't answer.",
        }
      }
      const added = Number(reply.added) || 0
      const alreadyHere = Number(reply.alreadyHere) || 0
      const packageId = typeof reply.packageId === 'number' ? reply.packageId : null
      if (added > 0) {
        record('sent', {
          name: added === 1 ? cleaned[0].name || '1 image' : `${added} images`,
          outcome: 'pending',
        })
        const statusUpdates = {}
        for (const img of cleaned) {
          statusUpdates[img.url] = 'queued'
        }
        void broadcastUrlStatuses(tab.id ?? -1, statusUpdates)
      }
      return {
        ok: true,
        added,
        alreadyHere,
        packageId,
      }
    })()
  }
  if (message?.type === 'restyleConfig') {
    return (async () => {
      const stored = await browser.storage.local.get(RESTYLE_STORAGE_KEYS)
      const settings = normalizeRestyleSettings(stored)
      const host = normalizeHost(message.host)
      const paused = isSiteListed(host, settings.pausedSites)
      return {
        active: settings.enabled && !paused,
        enabled: settings.enabled,
        paused,
        style: settings.style,
        styleCss: buildStyleCss(settings.style),
        customCss: settings.customCss,
        hideDownloaded: hidesDownloaded(settings, host, sender?.tab?.url),
      }
    })()
  }
  if (message?.type === 'checkUrls') {
    if (sender?.tab?.incognito) {
      return Promise.resolve({ statuses: {}, offline: false })
    }
    return checkUrlsQuietly(Array.isArray(message.urls) ? message.urls : [])
  }
  if (message?.type === 'linkActions' || message?.type === 'linkAction') {
    if (sender?.tab?.incognito) return Promise.resolve({ ok: false, actions: [] })
    return (async () => {
      const stored = await browser.storage.local.get([APPEARANCE_STORAGE_KEY, THEME_OVERRIDE_STORAGE_KEY])
      const theme = effectiveThemeFor(stored?.[APPEARANCE_STORAGE_KEY], stored?.[THEME_OVERRIDE_STORAGE_KEY])
      const reached = await reachQuietly()
      if (!reached || !port) return { ok: false, actions: [], theme, error: "Tsundoku isn't running" }
      const { type, url, action } = message
      const reply = await askOn(port, type, type === 'linkAction' ? { url, action } : { url }, 5_000)
      if (!reply) return { ok: false, actions: [], theme, error: "Tsundoku didn't answer." }
      return { ok: true, actions: [], ...reply, theme }
    })()
  }
  if (message?.type === 'controlDownload') {
    return (async () => {
      const reached = await reachQuietly()
      if (!reached || !port) {
        return { ok: false, error: "Tsundoku isn't running" }
      }
      const reply = await askOn(port, 'controlDownload', { control: message.control ?? {} }, 10_000)
      if (!reply) return { ok: false, error: "Tsundoku didn't answer." }
      if (reply.snapshot) {
        latestDownloadsSnapshot = reply.snapshot
        broadcastPopupMessage({ type: 'downloadsSnapshot', snapshot: reply.snapshot })
      }
      return reply
    })()
  }
  if (message?.type !== 'state') return undefined
  return (async () => {
    const on = await isEnabled()
    const reached = await reachQuietly()
    let downloadsSnapshot = latestDownloadsSnapshot
    if (reached && port) {
      const snapReply = await askOn(port, 'downloadsSnapshot', {}, 3_000)
      if (snapReply?.snapshot) {
        downloadsSnapshot = snapReply.snapshot
        latestDownloadsSnapshot = snapReply.snapshot
      }
    }
    const taking = await currentTake()
    const holding = await currentHold()
    const confirming = await shouldConfirmInPage()
    const streamDetecting = await shouldDetectStreams()
    const restyleStored = await browser.storage.local.get([
      ...RESTYLE_STORAGE_KEYS,
      ...FLOATING_VIDEO_STORAGE_KEYS,
      APPEARANCE_STORAGE_KEY,
      THEME_OVERRIDE_STORAGE_KEY,
    ])
    const restyleSettings = normalizeRestyleSettings(restyleStored)
    const floatingSettings = normalizeFloatingVideoSettings(restyleStored)
    const appearance = normalizeAppearance(reached?.appearance ?? restyleStored?.[APPEARANCE_STORAGE_KEY])
    const themeOverride = normalizeThemeOverride(restyleStored?.[THEME_OVERRIDE_STORAGE_KEY])
    const [tab] = await browser.tabs.query({ active: true, currentWindow: true }).catch(() => [])
    const tabId = tab?.id ?? -1
    const canSendPage = Boolean(tab && !tab.incognito && /^https?:/i.test(tab.url ?? ''))
    const currentHost = tab && !tab.incognito && /^https?:/i.test(tab.url ?? '') ? normalizeHost(tab.url) : ''
    await streamsReady
    const tabEntry = !tab?.incognito ? tabStreamState(tabId) : null
    const suppressed =
      on && streamDetecting && isSuppressedPageHost(tab?.url || currentHost) && !tabEntry?.revealSuppressed
    const rawStreams = tabEntry?.streams ?? []
    const shownStreams =
      on && streamDetecting && canSendPage && !suppressed
        ? rawStreams.map(({ id, kind, container, name, size, resolution, drm, drmSystem }) => ({
            id,
            kind,
            container,
            name,
            size,
            resolution,
            drm,
            drmSystem,
          }))
        : []
    return {
      enabled: on,
      take: taking,
      hold: holding,
      confirmInPage: confirming,
      detectStreams: streamDetecting,
      floatingVideoButton: floatingSettings.enabled,
      floatingVideoHiddenSites: floatingSettings.hiddenSites,
      tabId,
      canSendPage,
      currentHost,
      pageTitle: !tab?.incognito && tab?.title ? tab.title : '',
      pageUrl: !tab?.incognito && /^https?:/i.test(tab?.url ?? '') ? tab.url : '',
      streamsSuppressed: suppressed,
      streamsSuppressedCount: suppressed ? rawStreams.length : 0,
      streams: shownStreams,
      restyleEnabled: restyleSettings.enabled,
      restylePausedSites: restyleSettings.pausedSites,
      restyleHideMode: restyleSettings.hideMode,
      restyleHideSites: restyleSettings.hideSites,
      restyleHideExceptSites: restyleSettings.hideExceptSites,
      appearance,
      themeOverride,
      app: reached,
      appError,
      downloadsSnapshot,
      version: browser.runtime.getManifest().version,
      records: records.slice(-KEPT_RECORDS),
    }
  })()
})
