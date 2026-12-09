// Handing the browser's downloads over to the helper (which stands where Tsundoku would).
//
// A download is caught where the browser has its answer's headers and nothing of its body yet. In Take mode the
// answer is held there while the helper asks for the same address itself; if the helper gets strictly the file, the
// browser's copy is cancelled, and otherwise the browser carries on as if nothing had looked. Observe mode never
// holds or cancels: it only asks the helper what it would have done. A download that never passes there (a link with
// the download attribute, Save Link As) is offered once the browser has started it.

/** The helper's name: its registration's (`Scripts\Browser-Prototype.cmd setup`). */
export const HOST = 'tsundoku_browser_prototype'
/** How long the browser's answer is held for the helper's, at most. */
export const HOLD_MS = 3000
/** How long the helper has to answer when nothing is held for it. */
const ANSWER_MS = 20_000
export const MODES = ['off', 'observe', 'take']
const HELD_FRAMES = ['main_frame', 'sub_frame']
const KEPT_RECORDS = 60
const KEPT_REQUESTS = 300
const REQUEST_AGE_MS = 2 * 60 * 1000

/** Answers the browser saves rather than shows, even without "attachment". */
const DOWNLOAD_TYPES = new Set([
  'application/octet-stream',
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

let mode = null
let hostName = HOST
let port = null
let helper = null
let helperError = null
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
/** The downloads seen at their headers, by address: the offer's ID, or null for one that wasn't offered. */
const seenAtHeaders = new Map()
/** Each offer's address, by its ID. */
const offerAddresses = new Map()
/** The sites a download was offered from: the only ones the helper is given cookies for. */
const offeredHosts = new Set()
const watchers = new Set()

/** How many times this page has started: more than once in a session means the browser put it to sleep. */
const starts = (async () => {
  const stored = await browser.storage.local.get('starts')
  const count = (Number(stored.starts) || 0) + 1
  await browser.storage.local.set({ starts: count })
  return count
})()

browser.storage.session.get('records').then((stored) => {
  if (Array.isArray(stored.records)) records = [...stored.records, ...records].slice(-KEPT_RECORDS)
})

export async function currentMode() {
  if (mode === null) {
    const stored = await browser.storage.local.get('mode')
    // Unless the popup changed it meanwhile.
    mode ??= MODES.includes(stored.mode) ? stored.mode : 'observe'
  }
  return mode
}

export async function setMode(next) {
  mode = next
  await browser.storage.local.set({ mode: next })
}

browser.storage.onChanged.addListener((changes, area) => {
  if (area === 'local' && changes.mode && MODES.includes(changes.mode.newValue)) mode = changes.mode.newValue
})

/** Notes something that happened, for the popup and the self-test. */
export function record(kind, data = {}) {
  const entry = { at: Date.now(), kind, ...data }
  records.push(entry)
  if (records.length > KEPT_RECORDS) records.shift()
  browser.storage.session.set({ records }).catch(() => null)
  for (const watcher of watchers) watcher(entry)
  return entry
}

/** Calls `watcher` with every record from now on, until the function it answers is called. */
export function watch(watcher) {
  watchers.add(watcher)
  return () => watchers.delete(watcher)
}

/** The first record `test` accepts, or null when none came in time. */
export function waitFor(test, ms) {
  return new Promise((resolve) => {
    const timer = setTimeout(() => {
      stop()
      resolve(null)
    }, ms)
    const stop = watch((entry) => {
      if (!test(entry)) return
      clearTimeout(timer)
      stop()
      resolve(entry)
    })
  })
}

function trim(map, most) {
  while (map.size > most) map.delete(map.keys().next().value)
}

// The helper ----------------------------------------------------------------------------------------------------------

function connect() {
  if (port) return port
  const opened = browser.runtime.connectNative(hostName)
  port = opened
  opened.onMessage.addListener((message) => fromHelper(opened, message))
  opened.onDisconnect.addListener(() => {
    const error = opened.error?.message ?? null
    if (port === opened) {
      port = null
      helper = null
    }
    helperError = error
    for (const [id, entry] of waiting) {
      if (entry.port !== opened) continue
      waiting.delete(id)
      entry.answer(null)
    }
    record('helperGone', { error })
  })
  greeting = greet()
  return opened
}

async function greet() {
  const answer = await ask(
    'hello',
    {
      extension: browser.runtime.getManifest().version,
      browser: await browser.runtime.getBrowserInfo(),
      mode: await currentMode(),
      starts: await starts,
    },
    5000,
  )
  if (answer && !answer.error) {
    helper = answer
    helperError = null
  }
}

/** The helper's greeting, starting it when it isn't running. Null when it can't be started or doesn't answer. */
async function reach() {
  if (helper) return helper
  try {
    connect()
  } catch (error) {
    helperError = String(error?.message ?? error)
    return null
  }
  await greeting
  return helper
}

/** Asks the helper something. Null when it's gone, can't be started or didn't answer in time. */
export function ask(type, payload = {}, ms = 10_000) {
  return new Promise((resolve) => {
    const id = `e${nextId}`
    nextId += 1
    let opened
    try {
      opened = connect()
    } catch (error) {
      helperError = String(error?.message ?? error)
      resolve(null)
      return
    }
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
      clearTimeout(timer)
      waiting.delete(id)
      resolve(null)
    }
  })
}

/** Tells the helper something that needs no answer. */
export function tell(type, payload = {}) {
  try {
    connect().postMessage({ type, ...payload })
  } catch {
    // No helper: the browser goes on by itself, which is the point.
  }
}

/** Which helper is asked: the self-test names one that doesn't exist to see what a missing helper does. */
export function useHelper(name) {
  hostName = name
  const opened = port
  port = null
  helper = null
  opened?.disconnect()
}

function fromHelper(opened, message) {
  if (typeof message.replyTo === 'string') {
    const entry = waiting.get(message.replyTo)
    waiting.delete(message.replyTo)
    entry?.answer(message)
    return
  }
  if (message.type === 'taken') {
    record('taken', {
      offerId: message.offerId,
      url: offerAddresses.get(message.offerId) ?? null,
      ok: message.ok === true,
      bytes: message.bytes ?? null,
      error: message.error ?? null,
    })
  } else if (message.type === 'getCookies') {
    void answerCookies(opened, message)
  }
}

/** A site's cookies for the helper, from the container it names: only for a site a download was offered from. */
async function answerCookies(opened, message) {
  let cookies = []
  let refused = null
  try {
    if (!offeredHosts.has(new URL(message.url).host)) {
      refused = 'no download was offered from this site'
    } else {
      const query = { url: message.url }
      if (message.storeId) query.storeId = message.storeId
      cookies = (await browser.cookies.getAll(query)).map(({ name, value }) => ({ name, value }))
    }
  } catch (error) {
    refused = String(error?.message ?? error)
  }
  record('cookiesGiven', { url: message.url, storeId: message.storeId ?? null, count: cookies.length, refused })
  try {
    opened.postMessage({ replyTo: message.id, cookies, refused })
  } catch {
    // The helper left meanwhile.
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
  { urls: ['<all_urls>'], types: [...HELD_FRAMES, 'other'] },
  ['requestHeaders'],
)

function forget(details) {
  sent.delete(details.requestId)
}
browser.webRequest.onCompleted.addListener(forget, { urls: ['<all_urls>'], types: [...HELD_FRAMES, 'other'] })
browser.webRequest.onErrorOccurred.addListener(forget, { urls: ['<all_urls>'], types: [...HELD_FRAMES, 'other'] })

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
  offerAddresses.set(offer.id, offer.url)
  trim(offerAddresses, KEPT_REQUESTS)
  try {
    offeredHosts.add(new URL(offer.url).host)
  } catch {
    // Not an address the helper would ask anyway.
  }
  return offer
}

function notOffered(address, name, why) {
  seenAtHeaders.set(address, null)
  trim(seenAtHeaders, KEPT_REQUESTS)
  record('notOffered', { url: address, name, why })
  tell('event', { name: 'notOffered', data: { url: address, name, why } })
}

/**
 * Offers a download to the helper and decides. `cancelBrowsers` cancels the browser's copy and answers whether it
 * did; it's only called in Take mode, once the helper got strictly the file.
 */
async function settle(offer, now, wait, cancelBrowsers) {
  const started = performance.now()
  record('offer', { offerId: offer.id, url: offer.url, name: offer.name, via: offer.via, mode: now })
  const verdict = await ask('offer', { offer, mode: now }, wait)
  const ms = Math.round(performance.now() - started)
  let cancelled = false
  let reason = verdict === null ? 'no answer in time' : (verdict.error ?? verdict.reason ?? null)
  if (now === 'take' && verdict?.match === true) {
    cancelled = await cancelBrowsers()
    if (!cancelled) reason = 'the browser had finished'
  }
  const decision = { offerId: offer.id, cancelled, reason, ms }
  record('decision', { ...decision, url: offer.url, name: offer.name, via: offer.via, mode: now, match: verdict?.match ?? null })
  tell('decision', decision)
  return cancelled
}

/** A tab opened only for a download stays empty once the download is cancelled: the browser closes its own too. */
function closeIfLeftBlank(details) {
  if (details.type !== 'main_frame' || details.tabId < 0) return
  setTimeout(async () => {
    try {
      const tab = await browser.tabs.get(details.tabId)
      if (tab.url !== 'about:blank') return
      await browser.tabs.remove(tab.id)
      record('tabClosed', { url: details.url })
    } catch {
      // The tab is gone already.
    }
  }, 400)
}

async function held(details, found) {
  const now = await currentMode()
  if (now === 'off') return {}
  if (details.method !== 'GET') {
    // A form's answer can't be asked for again without sending the form again.
    notOffered(details.url, found.name, `a ${details.method} request`)
    return {}
  }
  if (details.incognito) {
    notOffered(details.url, found.name, 'a private window')
    return {}
  }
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
    headers: request?.headers ?? [],
  })
  seenAtHeaders.set(offer.url, offer.id)
  seenAtHeaders.set(offer.firstUrl, offer.id)
  trim(seenAtHeaders, KEPT_REQUESTS)
  if (now === 'observe') {
    void settle(offer, now, ANSWER_MS, async () => false)
    return {}
  }
  const cancelled = await settle(offer, now, HOLD_MS, async () => true)
  if (!cancelled) return {}
  closeIfLeftBlank(details)
  return { cancel: true }
}

browser.webRequest.onHeadersReceived.addListener(
  (details) => {
    // Decided at once for anything that isn't a download, so pages never wait.
    const found = downloadIn(details)
    return found ? held(details, found) : undefined
  },
  { urls: ['<all_urls>'], types: HELD_FRAMES },
  ['blocking', 'responseHeaders'],
)

// A download the browser started --------------------------------------------------------------------------------------

function fileName(filePath) {
  return String(filePath ?? '').split(/[\\/]/).at(-1) || 'download'
}

async function created(item) {
  const now = await currentMode()
  const atHeaders = seenAtHeaders.has(item.url)
  const data = {
    downloadId: item.id,
    url: item.url,
    offerId: seenAtHeaders.get(item.url) ?? null,
    atHeaders,
    mime: item.mime ?? null,
    bytes: item.totalBytes,
  }
  record('downloadCreated', data)
  tell('event', { name: 'downloadCreated', data })
  if (atHeaders || now === 'off' || item.incognito || !/^https?:/i.test(item.url)) return

  // It never passed the hold: a link with the download attribute, Save Link As… The browser is downloading it.
  const known = sentByAddress.get(item.url)
  const request = known && Date.now() - known.at < REQUEST_AGE_MS ? known : null
  const name = fileName(item.filename)
  if (request && request.method !== 'GET') {
    notOffered(item.url, name, `a ${request.method} request`)
    return
  }
  const offer = newOffer({
    via: 'downloads',
    url: item.url,
    firstUrl: item.url,
    name,
    size: item.totalBytes > 0 ? item.totalBytes : null,
    kind: item.mime ?? '',
    why: 'started',
    page: item.referrer || request?.page || null,
    storeId: item.cookieStoreId ?? request?.storeId ?? null,
    frame: request?.type ?? null,
    headers: request?.headers ?? [],
  })
  seenAtHeaders.set(offer.url, offer.id)
  trim(seenAtHeaders, KEPT_REQUESTS)
  await settle(offer, now, ANSWER_MS, async () => {
    const [latest] = await browser.downloads.search({ id: item.id })
    if (latest?.state !== 'in_progress') return false
    await browser.downloads.cancel(item.id)
    await browser.downloads.erase({ id: item.id })
    return true
  })
}

async function changed(delta) {
  if (!delta.state) return
  const [item] = await browser.downloads.search({ id: delta.id })
  if (!item) return
  const data = {
    downloadId: item.id,
    url: item.url,
    offerId: seenAtHeaders.get(item.url) ?? null,
    path: item.filename,
    bytes: item.fileSize,
    error: item.error ?? null,
  }
  if (delta.state.current === 'complete') {
    record('browserFinished', data)
    tell('browserFinished', data)
  } else if (delta.state.current === 'interrupted') {
    record('browserInterrupted', data)
    tell('event', { name: 'browserInterrupted', data })
  }
}

browser.downloads.onCreated.addListener((item) => void created(item))
browser.downloads.onChanged.addListener((delta) => void changed(delta))

// The popup -----------------------------------------------------------------------------------------------------------

browser.runtime.onMessage.addListener((message) => {
  if (message?.type !== 'state') return undefined
  return (async () => {
    const now = await currentMode()
    const reached = await reach()
    return { mode: now, helper: reached, helperError, records: records.slice(-KEPT_RECORDS) }
  })()
})
