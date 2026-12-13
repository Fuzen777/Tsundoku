// Handing the browser's downloads over to Tsundoku, through its helper (Tsundoku's own exe, which the browser starts
// and which passes messages on to the running app).
//
// A download is caught where the browser has its answer's headers and nothing of its body yet, or once the browser
// started it when it never passed there (a link with the download attribute, Save Link As…). In Look mode, the
// browser never waits and nothing is cancelled; in Take mode, headers are held up to `HOLD_MS` (or `REDIRECT_HOLD_MS`
// after a redirect), and the browser's copy is cancelled only when Tsundoku got strictly the file. Anything else stays
// with the browser, and Tsundoku adopts finished files (moving by Rules, unpacking, recording in History) except
// manual Save As folders, POST forms, and private windows.

import { BADGE_COLORS, adoptedToast, downloadToast, magnetToast, sendLinkToast } from './confirmations.js'
import {
  CHECK_CHUNK_SIZE,
  RESTYLE_STORAGE_KEYS,
  buildPresetCss,
  isHostPaused,
  normalizeHost,
  normalizeRestyleSettings,
  shouldScanUrl,
} from './restyle.js'

/** The helper's name: the app's identifier (Tsundoku writes the one of the copy that packs this file in its place). */
export const HOST = 'io.github.fuzen777.tsundoku'
/** How long a direct download's headers are held for Tsundoku's answer in Take mode. */
export const HOLD_MS = 3000
/** How long a redirected download's headers are held in Take mode. */
export const REDIRECT_HOLD_MS = 6000
/** How long Tsundoku has to answer when nothing is held for it. */
const ANSWER_MS = 20_000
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
let confirmInPage = null
let badgeTimer = null
let port = null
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
let records = []
/** Questions to the helper waiting for their answers, by ID. */
const waiting = new Map()
/** What the browser sent for each request still under way, by request ID. In memory only. */
const sent = new Map()
/** The same by address, for a download offered once the browser has started it. In memory only, two minutes. */
const sentByAddress = new Map()
/** Offers caught at their headers recently (`url -> { id, at }`), so `downloads.onCreated` for the same navigation isn't offered twice. */
const RECENT_HEADER_MS = 15_000
const RECENT_BYPASSED_MS = 15_000
const CLICK_MODIFIER_MS = 5_000
const recentHeaders = new Map()
const recentBypassed = new Map()
/** Recent Alt+click / Shift+Alt+click events reported by `page.js`: { tabId, href, page, modifier, at }. */
let clickModifiers = []
/** Active browser downloads mapped to their offer IDs (`downloadId -> offerId`). */
const offerByDownloadId = new Map()
/** Confirmation contexts remembered per offer so delayed `adopted` messages target the originating tab. */
const offerContext = new Map()
/** Offers whose `settleTake` already toasted (avoid double toasts if `adopted` also arrives). */
const notifiedOffers = new Set()
/** The sites a download was offered from: the only ones Tsundoku is given cookies for. */
let offeredHosts = []
const offeredHostSet = new Set()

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

browser.storage.onChanged.addListener((changes, area) => {
  if (area === 'local' && changes.enabled && typeof changes.enabled.newValue === 'boolean') {
    enabled = changes.enabled.newValue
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

function flashBadge(toast) {
  if (!browser.action?.setBadgeText) return
  if (badgeTimer) clearTimeout(badgeTimer)
  void browser.action.setBadgeBackgroundColor?.({ color: BADGE_COLORS[toast.tone] ?? BADGE_COLORS.info }).catch(() => null)
  void browser.action.setBadgeTextColor?.({ color: '#ffffff' }).catch(() => null)
  void browser.action.setBadgeText({ text: toast.badge }).catch(() => null)
  badgeTimer = setTimeout(() => {
    badgeTimer = null
    void browser.action.setBadgeText({ text: '' }).catch(() => null)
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
  const preferActive = afterClose ? Boolean(await afterClose) : false
  const tab = await resolveToastTab(preferredTabId, preferActive)
  if (!tab || typeof tab.id !== 'number') return
  try {
    await browser.tabs.sendMessage(tab.id, { type: 'tsundokuUrlStatus', statuses })
  } catch {
    // Restricted or unloaded page.
  }
}

async function notifyConfirmation(preferredTabId, toast, options = {}) {
  if (!toast || !(await shouldConfirmInPage())) return
  const preferActive = options.afterClose ? Boolean(await options.afterClose) : false
  const tab = await resolveToastTab(preferredTabId, preferActive)
  if (tab && typeof tab.id === 'number') {
    try {
      const reply = await browser.tabs.sendMessage(tab.id, { type: 'tsundokuToast', toast }, { frameId: 0 })
      if (reply?.shown === true) return
    } catch {
      // Restricted page (about:, store, WebExtension) or unloaded page: fall back to toolbar badge.
    }
  }
  flashBadge(toast)
}

/** Answers Tsundoku with a link sent from context menu or popup. */
async function sendLink(address, page) {
  if (!/^(https?|magnet):/i.test(address)) {
    return { ok: false, error: "This page can't be sent to Tsundoku." }
  }
      const reply = await ask('sendLink', { url: address, page: page ?? null }, 10_000)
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

async function registerMenus() {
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

void registerMenus()
browser.runtime.onInstalled?.addListener(() => {
  void registerMenus()
})
browser.contextMenus?.onClicked.addListener((info, tab) => {
  if (tab?.incognito) return
  const target =
    info.menuItemId === 'tsundoku-send-link'
      ? info.linkUrl
      : info.menuItemId === 'tsundoku-send-media'
        ? info.srcUrl
        : info.pageUrl || tab?.url
  if (!target || !/^(https?|magnet):/i.test(target)) return
  const name = /^magnet:/i.test(target) ? magnetDisplayName(target) : lastPart(target)
  void sendLink(target, info.pageUrl || tab?.url || null).then((reply) => {
    void pushSentUrlRestyle(tab?.id ?? -1, target, reply)
    return notifyConfirmation(tab?.id ?? -1, sendLinkToast({ name, ...reply }))
  })
})

function trim(map, most) {
  while (map.size > most) map.delete(map.keys().next().value)
}

// Tsundoku ------------------------------------------------------------------------------------------------------------

function connect({ launch = true } = {}) {
  if (port) return port
  const opened = browser.runtime.connectNative(HOST)
  port = opened
  portNoLaunch = !launch
  opened.onMessage.addListener((message) => fromApp(opened, message))
  opened.onDisconnect.addListener(() => {
    const error = opened.error?.message ?? null
    if (port === opened) {
      port = null
      app = null
      portNoLaunch = false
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
    void browser.storage.local.set({ lastTake: take, lastHold: hold }).catch(() => null)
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
  return { statuses: reply.statuses ?? {}, offline: false }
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

function fromApp(opened, message) {
  if (typeof message.replyTo === 'string') {
    const entry = waiting.get(message.replyTo)
    waiting.delete(message.replyTo)
    entry?.answer(message)
    return
  }
  if (message.type === 'config' && typeof message.take === 'boolean') {
    take = message.take
    hold = typeof message.hold === 'boolean' ? message.hold : take
    void browser.storage.local.set({ lastTake: take, lastHold: hold }).catch(() => null)
    return
  }
  if (message.type === 'eraseDownload' && typeof message.downloadId === 'number') {
    browser.downloads.erase({ id: message.downloadId }).catch(() => null)
    return
  }
  if (message.type === 'adopted' && typeof message.offerId === 'string') {
    const ctx = offerContext.get(message.offerId)
    offerContext.delete(message.offerId)
    const alreadyNotified = notifiedOffers.delete(message.offerId)
    const duplicate = message.duplicate === true
    if (!alreadyNotified) {
      const toast = adoptedToast({ name: message.name, duplicate })
      void notifyConfirmation(ctx?.tabId ?? -1, toast, { afterClose: ctx?.afterClose })
    }
    const updates = {}
    for (const candidateUrl of [message.url, message.firstUrl, message.page]) {
      if (shouldScanUrl(candidateUrl)) updates[candidateUrl] = 'downloaded'
    }
    void broadcastUrlStatuses(ctx?.tabId ?? -1, updates, ctx?.afterClose)
    return
  }
  if (message.type === 'getCookies') void answerCookies(opened, message)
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

// A download at its headers -------------------------------------------------------------------------------------------

function header(headers, name) {
  return headers?.find((entry) => entry.name.toLowerCase() === name)?.value ?? null
}

/** The file name a Content-Disposition header gives, `filename*` first. */
function nameIn(disposition) {
  if (!disposition) return null
  const extended = /filename\*\s*=\s*[^';]*'[^';]*'([^;]+)/i.exec(disposition)
  if (extended) {
    try {
      return decodeURIComponent(extended[1].trim())
    } catch {
      // Not UTF-8 after all: the plain name below.
    }
  }
  const quoted = /filename\s*=\s*"((?:[^"\\]|\\.)*)"/i.exec(disposition)
  if (quoted) return quoted[1].replace(/\\(.)/g, '$1')
  const plain = /filename\s*=\s*([^;]+)/i.exec(disposition)
  return plain ? plain[1].trim() : null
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

/** Offers a download in Take mode, holding up to `holdMs`, and cancels the browser's copy only if Tsundoku matched. */
async function settleTake(offer, holdMs, cancelBrowsers, confirmContext = {}) {
  offerContext.set(offer.id, {
    tabId: confirmContext.tabId ?? -1,
    afterClose: confirmContext.afterClose,
  })
  trim(offerContext, KEPT_REQUESTS)
  const started = performance.now()
  const verdict = await ask('offer', { offer, mode: 'take' }, holdMs)
  const ms = Math.round(performance.now() - started)
  const answered = verdict !== null && !verdict.error
  let outcome = { cancelled: false }
  if (verdict?.take === true && verdict?.match === true) {
    outcome = await cancelBrowsers()
  }
  const cancelled = outcome.cancelled === true
  const reason = answered
    ? !cancelled && verdict?.take === true && verdict?.match === true
      ? 'the browser had finished'
      : verdict.reason
    : verdict?.error === 'noApp'
      ? "Tsundoku isn't running"
      : 'no answer in time'
  const duplicate = verdict?.duplicate === true
  const browserFinished = outcome.browserFinished === true
  record('decision', {
    name: offer.name,
    answered,
    taken: cancelled,
    duplicate,
    match: answered ? verdict.match === true : null,
    reason,
    ms,
    late: ms > holdMs,
  })
  tell('decision', {
    offerId: offer.id,
    cancelled,
    answered,
    ms,
    holdMs,
    browserFinished,
    path: outcome.path ?? null,
    bytes: outcome.bytes ?? null,
    downloadId: outcome.downloadId ?? null,
  })
  const toast = downloadToast({
    name: offer.name,
    answered,
    taken: cancelled,
    duplicate,
    browserFinished,
    verdict,
    reason,
  })
  if (toast) {
    notifiedOffers.add(offer.id)
    if (notifiedOffers.size > KEPT_REQUESTS) {
      const oldest = notifiedOffers.values().next().value
      if (oldest !== undefined) notifiedOffers.delete(oldest)
    }
    void notifyConfirmation(confirmContext.tabId ?? -1, toast, {
      afterClose: confirmContext.afterClose,
    })
  }
  if (cancelled || (browserFinished && verdict?.take === true && verdict?.match === true)) {
    const status = duplicate ? 'downloaded' : 'queued'
    const updates = {}
    for (const candidateUrl of [offer.url, offer.firstUrl, offer.page]) {
      if (shouldScanUrl(candidateUrl)) updates[candidateUrl] = status
    }
    void broadcastUrlStatuses(confirmContext.tabId ?? -1, updates, confirmContext.afterClose)
  }
  return cancelled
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

async function handleHeaders(details, offer) {
  if (!(await isEnabled())) return {}
  if (!(await currentHold())) {
    void settleLook(offer)
    return {}
  }
  let finishClose = () => {}
  const afterClose = new Promise((resolve) => {
    finishClose = resolve
  })
  const cancelled = await settleTake(
    offer,
    holdFor(offer),
    async () => ({ cancelled: true }),
    { tabId: details.tabId, afterClose },
  )
  if (!cancelled) {
    finishClose(false)
    return {}
  }
  void closeIfLeftBlank(details).then(finishClose)
  return { cancel: true }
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
    const magnetUrl = magnetLocationIn(details)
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

async function cancelBrowserDownload(id) {
  const [latest] = await browser.downloads.search({ id })
  if (latest?.state === 'in_progress') {
    await browser.downloads.cancel(id)
    await browser.downloads.erase({ id })
    return { cancelled: true }
  }
  if (latest?.state === 'complete') {
    return {
      cancelled: false,
      browserFinished: true,
      path: latest.filename || null,
      bytes: latest.fileSize,
      downloadId: id,
    }
  }
  return { cancelled: false }
}

async function created(item) {
  if (item.incognito || !/^https?:/i.test(item.url)) return
  if (isRecentBypassed([item.url])) return
  const headerOfferId = takeRecentHeaderOffer(item.url)
  if (headerOfferId) {
    offerByDownloadId.set(item.id, headerOfferId)
    trim(offerByDownloadId, KEPT_REQUESTS)
    return
  }
  if (!(await isEnabled())) return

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
  if (await currentHold()) {
    await settleTake(offer, ANSWER_MS, () => cancelBrowserDownload(item.id), { tabId: -1 })
  } else {
    await settleLook(offer)
  }
}

async function changed(delta) {
  if (!delta.state) return
  const [item] = await browser.downloads.search({ id: delta.id })
  const offerId =
    offerByDownloadId.get(delta.id) ?? (item ? takeRecentHeaderOffer(item.url) : null)
  if (!offerId) return
  if (delta.state.current === 'complete') {
    offerByDownloadId.delete(delta.id)
    tell('browserFinished', {
      offerId,
      downloadId: item?.id ?? delta.id,
      path: item?.filename || null,
      bytes: item?.fileSize ?? null,
    })
  } else if (delta.state.current === 'interrupted') {
    offerByDownloadId.delete(delta.id)
    tell('event', { name: 'browserInterrupted', data: { offerId, error: item?.error ?? null } })
  }
}

browser.downloads.onCreated.addListener((item) => void created(item))
browser.downloads.onChanged.addListener((delta) => void changed(delta))

// Messages from popup and `page.js` content script --------------------------------------------------------------------

browser.runtime.onMessage.addListener((message, sender) => {
  if (message?.type === 'clickModifier') {
    recordClickModifier(sender?.tab?.id ?? -1, message)
    return undefined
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
      const reply = await sendLink(tab.url, tab.url)
      void pushSentUrlRestyle(tab.id ?? -1, tab.url, reply)
      return reply
    })()
  }
  if (message?.type === 'restyleConfig') {
    return (async () => {
      const stored = await browser.storage.local.get(RESTYLE_STORAGE_KEYS)
      const settings = normalizeRestyleSettings(stored)
      const host = normalizeHost(message.host)
      const paused = isHostPaused(host, settings.pausedSites)
      return {
        active: settings.enabled && !paused,
        enabled: settings.enabled,
        paused,
        preset: settings.preset,
        presetCss: buildPresetCss(settings.preset),
        customCss: settings.customCss,
      }
    })()
  }
  if (message?.type === 'checkUrls') {
    if (sender?.tab?.incognito) {
      return Promise.resolve({ statuses: {}, offline: false })
    }
    return checkUrlsQuietly(Array.isArray(message.urls) ? message.urls : [])
  }
  if (message?.type !== 'state') return undefined
  return (async () => {
    const on = await isEnabled()
    const reached = await reach()
    const taking = await currentTake()
    const holding = await currentHold()
    const confirming = await shouldConfirmInPage()
    const restyleStored = await browser.storage.local.get(RESTYLE_STORAGE_KEYS)
    const restyleSettings = normalizeRestyleSettings(restyleStored)
    const [tab] = await browser.tabs.query({ active: true, currentWindow: true }).catch(() => [])
    const canSendPage = Boolean(tab && !tab.incognito && /^https?:/i.test(tab.url ?? ''))
    const currentHost = tab && !tab.incognito && /^https?:/i.test(tab.url ?? '') ? normalizeHost(tab.url) : ''
    return {
      enabled: on,
      take: taking,
      hold: holding,
      confirmInPage: confirming,
      canSendPage,
      currentHost,
      restyleEnabled: restyleSettings.enabled,
      restylePausedSites: restyleSettings.pausedSites,
      app: reached,
      appError,
      version: browser.runtime.getManifest().version,
      records: records.slice(-KEPT_RECORDS),
    }
  })()
})
