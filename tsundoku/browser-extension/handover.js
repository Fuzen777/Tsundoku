// Showing the browser's downloads to Tsundoku, through its helper (Tsundoku's own exe, which the browser starts and
// which passes messages on to the running app).
//
// A download is caught where the browser has its answer's headers and nothing of its body yet, or once the browser
// started it when it never passed there (a link with the download attribute, Save Link As). In Look, the extension
// offers it to Tsundoku, which asks the site for the same address itself and says whether it got strictly the file.
// The browser never waits and nothing is ever cancelled: the extension only notes how long Tsundoku's answer took,
// since in a later step the browser's answer will be held for it, `HOLD_MS` at most.

/** The helper's name: the app's identifier (Tsundoku writes the one of the copy that packs this file in its place). */
export const HOST = 'io.github.fuzen777.tsundoku'
/** How long the browser's answer will be held for Tsundoku's, once downloads are taken: a later answer is too late. */
export const HOLD_MS = 3000
/** How long Tsundoku has to answer, since nothing waits for it. */
const ANSWER_MS = 20_000
export const MODES = ['off', 'look']
const CAUGHT_FRAMES = ['main_frame', 'sub_frame']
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
let port = null
/** Tsundoku's greeting: its version and the version of this extension it ships. */
let app = null
let appError = null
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
/** The downloads seen at their headers, by address: the offer's ID. */
const seenAtHeaders = new Map()
/** The sites a download was offered from: the only ones Tsundoku is given cookies for. */
const offeredHosts = new Set()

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
    mode ??= MODES.includes(stored.mode) ? stored.mode : 'look'
  }
  return mode
}

browser.storage.onChanged.addListener((changes, area) => {
  if (area === 'local' && changes.mode && MODES.includes(changes.mode.newValue)) mode = changes.mode.newValue
})

/** Notes something that happened, for the popup: names and verdicts, never an address. */
function record(kind, data = {}) {
  records.push({ at: Date.now(), kind, ...data })
  if (records.length > KEPT_RECORDS) records.shift()
  browser.storage.session.set({ records }).catch(() => null)
}

function trim(map, most) {
  while (map.size > most) map.delete(map.keys().next().value)
}

// Tsundoku ------------------------------------------------------------------------------------------------------------

function connect() {
  if (port) return port
  const opened = browser.runtime.connectNative(HOST)
  port = opened
  opened.onMessage.addListener((message) => fromApp(opened, message))
  opened.onDisconnect.addListener(() => {
    const error = opened.error?.message ?? null
    if (port === opened) {
      port = null
      app = null
    }
    if (error) appError = error
    for (const [id, entry] of waiting) {
      if (entry.port !== opened) continue
      waiting.delete(id)
      entry.answer(null)
    }
  })
  greeting = greet(opened)
  return opened
}

/** Says hello on the connection just opened, and only on it: a connection that failed is never opened again for it. */
async function greet(opened) {
  const payload = {
    extension: browser.runtime.getManifest().version,
    browser: await browser.runtime.getBrowserInfo(),
    mode: await currentMode(),
    starts: await starts,
  }
  const answer = await askOn(opened, 'hello', payload, 15_000)
  if (answer && !answer.error) {
    app = answer
    appError = null
  } else if (answer?.error === 'noApp') {
    appError = "Tsundoku isn't running and couldn't be started"
  } else {
    appError ??= "Tsundoku didn't answer"
  }
}

/** Tsundoku's greeting, starting the helper when it isn't running. Null when Tsundoku can't be reached. */
async function reach() {
  if (app) return app
  try {
    connect()
  } catch (error) {
    appError = String(error?.message ?? error)
    return null
  }
  await greeting
  return app
}

/** Asks Tsundoku something, starting the helper when it isn't running. Null when it's gone, can't be reached or didn't
 * answer in time. */
function ask(type, payload = {}, ms = 10_000) {
  let opened
  try {
    opened = connect()
  } catch (error) {
    appError = String(error?.message ?? error)
    return Promise.resolve(null)
  }
  return askOn(opened, type, payload, ms)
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
  if (message.type === 'getCookies') void answerCookies(opened, message)
}

/** A site's cookies for Tsundoku, from the container it names: only for a site a download was offered from. */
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
  try {
    offeredHosts.add(new URL(offer.url).host)
  } catch {
    // Not an address Tsundoku would ask anyway.
  }
  return offer
}

/** A download the extension doesn't offer: a form's answer, which can't be asked for again without sending the form. */
async function notOffered(address, name, method) {
  const id = `n${Date.now().toString(36)}-${nextOffer}`
  nextOffer += 1
  record('notOffered', { name, method })
  if (await reach()) tell('event', { name: 'notOffered', data: { id, url: address, name, method } })
}

/** Offers a download to Tsundoku, then tells it how long its answer took, or that none came in time. */
async function settle(offer) {
  const started = performance.now()
  const verdict = await ask('offer', { offer, mode: 'look' }, ANSWER_MS)
  const ms = Math.round(performance.now() - started)
  const answered = verdict !== null && !verdict.error
  record('decision', {
    name: offer.name,
    answered,
    match: answered ? verdict.match === true : null,
    reason: answered ? verdict.reason : verdict?.error === 'noApp' ? "Tsundoku isn't running" : 'no answer in time',
    ms,
    late: ms > HOLD_MS,
  })
  tell('decision', { offerId: offer.id, cancelled: false, answered, ms })
}

/**
 * The offer for a download at its headers, made at once: a small file is done in moments, and the browser's request
 * is forgotten then.
 */
function offerAtHeaders(details, found) {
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
  return offer
}

async function settleWhenOn(offer) {
  if ((await currentMode()) !== 'off') await settle(offer)
}

// Blocking, though it answers at once and never holds anything: the browser then hears it before it starts the download,
// so a download caught here is never taken for one that never passed (`created`).
browser.webRequest.onHeadersReceived.addListener(
  (details) => {
    const found = downloadIn(details)
    if (!found || details.incognito || mode === 'off') return
    if (details.method !== 'GET') {
      void currentMode().then((now) => now !== 'off' && notOffered(details.url, found.name, details.method))
      return
    }
    void settleWhenOn(offerAtHeaders(details, found))
  },
  { urls: ['<all_urls>'], types: CAUGHT_FRAMES },
  ['blocking', 'responseHeaders'],
)

// A download the browser started --------------------------------------------------------------------------------------

function fileName(filePath) {
  return String(filePath ?? '').split(/[\\/]/).at(-1) || 'download'
}

async function created(item) {
  if (seenAtHeaders.has(item.url) || item.incognito || !/^https?:/i.test(item.url)) return
  if ((await currentMode()) === 'off') return

  // It never passed the headers: a link with the download attribute, Save Link As… The browser is downloading it.
  const known = sentByAddress.get(item.url)
  const request = known && Date.now() - known.at < REQUEST_AGE_MS ? known : null
  const name = fileName(item.filename)
  if (request && request.method !== 'GET') {
    void notOffered(item.url, name, request.method)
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
  await settle(offer)
}

async function changed(delta) {
  if (!delta.state) return
  const [item] = await browser.downloads.search({ id: delta.id })
  const offerId = item ? seenAtHeaders.get(item.url) : null
  if (!offerId) return
  if (delta.state.current === 'complete') {
    tell('browserFinished', { offerId, bytes: item.fileSize })
  } else if (delta.state.current === 'interrupted') {
    tell('event', { name: 'browserInterrupted', data: { offerId, error: item.error ?? null } })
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
    return {
      mode: now,
      app: reached,
      appError,
      version: browser.runtime.getManifest().version,
      records: records.slice(-KEPT_RECORDS),
    }
  })()
})
