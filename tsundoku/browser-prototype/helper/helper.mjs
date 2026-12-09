// The prototype's helper: the program the browser starts when the extension asks for it, and talks to over its
// standard input and output (native messaging: a 4-byte length, then JSON). It stands where Tsundoku would.
//
// For each download the extension offers, it asks for the same address itself, as the browser did (its user agent,
// cookies and Referer), and says whether it got strictly the file: the rule of the app's `strictly_the_file`. The
// extension then cancels the browser's copy, and the helper saves the file, or lets the browser carry on.
//
// What it writes: `events.jsonl`, one line per thing that happened. Never a cookie's or a header's value, and outside
// the self-test never an address's query values.

import fs from 'node:fs'
import path from 'node:path'
import http from 'node:http'
import https from 'node:https'
import crypto from 'node:crypto'
import { pipeline } from 'node:stream/promises'
import { dataFolder } from './shared.mjs'

const VERSION = '0.1.0'
/** The browser's request headers the helper sends again. The rest is the connection's, or the browser's alone. */
const REPLAYED = ['user-agent', 'accept', 'accept-language', 'referer', 'cookie', 'authorization']
const REDIRECTS_AT_MOST = 5
const HEADERS_WAIT_MS = 15_000
/** How long a file the helper could take waits for the extension to say it cancelled the browser's copy. */
const DECISION_WAIT_MS = 5_000
const COOKIES_WAIT_MS = 5_000
const SELFTEST_FRESH_MS = 20 * 60 * 1000
/** What a log line never holds, whoever sent it. */
const NEVER_LOGGED = new Set(['headers', 'cookies', 'cookie', 'value', 'authorization'])

const args = process.argv.slice(2)
const folder = args[0] === '--data' && args[1] ? path.resolve(args[1]) : dataFolder()
const selftest = readSelftest()
const runFolder = selftest ? selftest.folder : folder
const logFile = path.join(runFolder, 'events.jsonl')
const takenFolder = path.join(runFolder, 'taken')
fs.mkdirSync(takenFolder, { recursive: true })

/** The offers being settled, by ID: whether the extension let go of one, and who waits for its decision. */
const offers = new Map()
/** The helper's own questions to the extension, waiting for their answers. */
const answers = new Map()
/** Files being saved: the helper only leaves once they're done. */
const saving = new Set()
let nextQuestion = 1
let delayMs = 0
let closing = false

/** The self-test's run, when its runner started one a moment ago: its token, its server and its folder. */
function readSelftest() {
  try {
    const run = JSON.parse(fs.readFileSync(path.join(folder, 'selftest.json'), 'utf8'))
    const fresh = Date.now() - run.startedAt < SELFTEST_FRESH_MS
    return fresh && run.token && run.base && run.folder ? run : null
  } catch {
    return null
  }
}

function isWebAddress(text) {
  return /^https?:\/\//i.test(text)
}

/** An address as the log shows it: whole in the self-test, else with its query's values blanked. */
function shownAddress(text) {
  if (selftest) return text
  try {
    const url = new URL(text)
    const keys = [...url.searchParams.keys()]
    const query = keys.length ? `?${keys.map((key) => `${key}=…`).join('&')}` : ''
    return `${url.origin}${url.pathname}${query}`
  } catch {
    return '(unreadable address)'
  }
}

function shown(value) {
  if (typeof value === 'string') return isWebAddress(value) ? shownAddress(value) : value
  if (Array.isArray(value)) return value.map(shown)
  if (value && typeof value === 'object') {
    const kept = Object.entries(value).filter(([key]) => !NEVER_LOGGED.has(key.toLowerCase()))
    return Object.fromEntries(kept.map(([key, inner]) => [key, shown(inner)]))
  }
  return value
}

function log(kind, data = {}) {
  const line = { at: new Date().toISOString(), pid: process.pid, kind, ...shown(data) }
  try {
    fs.appendFileSync(logFile, `${JSON.stringify(line)}\n`)
  } catch {
    // Nowhere to say so: the browser reads the standard output, and a log that can't be written mustn't stop a download.
  }
}

function send(message) {
  const body = Buffer.from(JSON.stringify(message), 'utf8')
  const length = Buffer.alloc(4)
  length.writeUInt32LE(body.length, 0)
  process.stdout.write(Buffer.concat([length, body]))
}

function pause(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

/** The names of the cookies in a Cookie header. */
function cookieNames(header) {
  return (header ?? '')
    .split(';')
    .map((pair) => pair.trim().split('=')[0])
    .filter(Boolean)
}

/** The headers of the browser's request that the helper's own carries, by lowercase name. */
function replayed(headers) {
  const kept = {}
  for (const { name, value } of headers ?? []) {
    const lower = String(name).toLowerCase()
    if (REPLAYED.includes(lower) && typeof value === 'string') kept[lower] = value
  }
  // The file as it is, so its size is the one to compare.
  kept['accept-encoding'] = 'identity'
  return kept
}

function get(url, headers) {
  return new Promise((resolve, reject) => {
    const sending = { ...headers }
    if (selftest && url.origin === selftest.base) sending['x-tsundoku-selftest'] = 'helper'
    const request = (url.protocol === 'https:' ? https : http).request(url, { method: 'GET', headers: sending }, resolve)
    request.setTimeout(HEADERS_WAIT_MS, () => request.destroy(new Error('no answer in time')))
    request.on('error', reject)
    request.end()
  })
}

/**
 * Asks for the offer's address and answers the response once it isn't a redirect, its body not read yet. Cookies and
 * sign-ins stay with the site they're for: a redirect to another host goes without them.
 */
async function open(offer) {
  let url = new URL(offer.url)
  if (url.protocol !== 'http:' && url.protocol !== 'https:') throw new Error('not a web address')
  const headers = replayed(offer.headers)
  for (let hop = 0; ; hop += 1) {
    const response = await get(url, headers)
    const location = response.headers.location
    if (![301, 302, 303, 307, 308].includes(response.statusCode) || !location) return response
    response.destroy()
    if (hop === REDIRECTS_AT_MOST) throw new Error('too many redirects')
    const next = new URL(location, url)
    if (next.protocol !== 'http:' && next.protocol !== 'https:') throw new Error('redirected off the web')
    if (next.host !== url.host) {
      delete headers.cookie
      delete headers.authorization
    }
    url = next
  }
}

/**
 * Whether a response is strictly the file: a 200 with its size, not a page, and of the size the browser was told when
 * it was told one. The app's `strictly_the_file`, for a download from its start.
 */
function judge(response, expected) {
  if (response.statusCode !== 200) return { match: false, reason: `status ${response.statusCode}` }
  const length = (response.headers['content-length'] ?? '').trim()
  if (!/^\d+$/.test(length)) return { match: false, reason: 'no size' }
  const total = Number(length)
  const kind = (response.headers['content-type'] ?? '').trim().toLowerCase()
  if (kind.startsWith('text/html') || kind.startsWith('application/xhtml+xml')) {
    return { match: false, reason: 'a page', total }
  }
  if (typeof expected === 'number' && expected !== total) return { match: false, reason: 'another size', total }
  return { match: true, reason: 'the file', total }
}

/** A file name Windows takes, from one a site gave. */
function safeName(name) {
  const refused = '<>:"/\\|?*'
  const cleaned = [...String(name ?? '')]
    .map((letter) => (refused.includes(letter) || letter.codePointAt(0) < 32 ? '_' : letter))
    .join('')
    .trim()
    .replace(/[. ]+$/, '')
    .slice(-120)
  return cleaned || 'download'
}

function freePath(name) {
  const { name: stem, ext } = path.parse(safeName(name))
  for (let count = 1; ; count += 1) {
    const candidate = path.join(takenFolder, count === 1 ? `${stem}${ext}` : `${stem} (${count})${ext}`)
    if (!fs.existsSync(candidate) && !fs.existsSync(`${candidate}.part`)) return candidate
  }
}

/** Saves a response's body beside its place, then moves it there once it's whole. */
async function save(response, offer, total) {
  const file = freePath(offer.name)
  const part = `${file}.part`
  const hash = crypto.createHash('sha256')
  let bytes = 0
  try {
    await pipeline(
      response,
      async function* (source) {
        for await (const chunk of source) {
          hash.update(chunk)
          bytes += chunk.length
          yield chunk
        }
      },
      fs.createWriteStream(part),
    )
    if (bytes !== total) throw new Error(`stopped at ${bytes} of ${total} bytes`)
    fs.renameSync(part, file)
    return { file, bytes, sha256: hash.digest('hex') }
  } catch (error) {
    fs.rmSync(part, { force: true })
    throw error
  }
}

/** The extension's word on an offer: whether it cancelled the browser's copy. Nothing in time counts as no. */
function decisionFor(state) {
  if (state.decision) return Promise.resolve(state.decision)
  return new Promise((resolve) => {
    const timer = setTimeout(() => resolve(null), DECISION_WAIT_MS)
    state.decided = (decision) => {
      clearTimeout(timer)
      resolve(decision)
    }
  })
}

async function onOffer(message) {
  const { offer, mode } = message
  const state = { decision: null, decided: null }
  offers.set(offer.id, state)
  const sentHeaders = offer.headers ?? []
  log('offer', {
    offerId: offer.id,
    via: offer.via,
    mode,
    url: offer.url,
    firstUrl: offer.firstUrl,
    page: offer.page,
    name: offer.name,
    size: offer.size,
    type: offer.kind,
    why: offer.why,
    frame: offer.frame,
    storeId: offer.storeId,
    headerNames: sentHeaders.map((header) => String(header.name).toLowerCase()),
    cookieNames: cookieNames(sentHeaders.find((header) => String(header.name).toLowerCase() === 'cookie')?.value),
  })
  if (delayMs > 0) await pause(delayMs)

  const started = Date.now()
  let response
  try {
    response = await open(offer)
  } catch (error) {
    const reason = `no answer (${error.code ?? error.message})`
    log('probe', { offerId: offer.id, match: false, reason, ms: Date.now() - started })
    offers.delete(offer.id)
    return { match: false, reason }
  }
  const verdict = judge(response, offer.size)
  const ms = Date.now() - started
  log('probe', {
    offerId: offer.id,
    match: verdict.match,
    reason: verdict.reason,
    status: response.statusCode,
    total: verdict.total ?? null,
    type: response.headers['content-type'] ?? null,
    ms,
  })
  const answer = { match: verdict.match, reason: verdict.reason, status: response.statusCode, ms }
  // Only looking, a response that isn't the file, or the extension let go of it meanwhile: nothing to save.
  if (!verdict.match || mode !== 'take' || state.decision) {
    response.destroy()
    offers.delete(offer.id)
    return answer
  }
  // The response waits, unread, until the extension says the browser's copy is cancelled.
  void finish(offer, state, response, verdict.total)
  return answer
}

async function finish(offer, state, response, total) {
  const decision = await decisionFor(state)
  offers.delete(offer.id)
  if (decision?.cancelled !== true) {
    response.destroy()
    log('released', { offerId: offer.id, reason: decision?.reason ?? 'no decision in time' })
    return
  }
  const started = Date.now()
  const work = save(response, offer, total)
  saving.add(work)
  try {
    const saved = await work
    log('taken', { offerId: offer.id, name: offer.name, ...saved, ms: Date.now() - started })
    send({ type: 'taken', offerId: offer.id, ok: true, bytes: saved.bytes })
  } catch (error) {
    // The browser's copy is cancelled already: in the app this download would be in Downloads, failed, with Retry.
    log('takeFailed', { offerId: offer.id, name: offer.name, error: error.message })
    send({ type: 'taken', offerId: offer.id, ok: false, error: error.message })
  } finally {
    saving.delete(work)
    if (closing && saving.size === 0) leave('the browser closed the connection')
  }
}

function onDecision(message) {
  const state = offers.get(message.offerId)
  const decision = { cancelled: message.cancelled === true, reason: message.reason ?? null }
  log('decision', { offerId: message.offerId, ...decision, ms: message.ms ?? null, known: Boolean(state) })
  if (!state) return
  state.decision = decision
  state.decided?.(decision)
}

/** Asks the extension something, as the app would ask for a waiting download's cookies when it starts. */
function question(type, payload) {
  return new Promise((resolve) => {
    const id = `h${nextQuestion}`
    nextQuestion += 1
    const timer = setTimeout(() => {
      answers.delete(id)
      resolve(null)
    }, COOKIES_WAIT_MS)
    answers.set(id, (answer) => {
      clearTimeout(timer)
      resolve(answer)
    })
    send({ id, type, ...payload })
  })
}

/** The self-test's check of the way back: the helper asks the extension for a site's cookies, then uses them. */
async function onAskCookies(message) {
  const answer = await question('getCookies', { url: message.url, storeId: message.storeId ?? null })
  const cookies = answer?.cookies ?? []
  log('cookiesAnswer', {
    url: message.url,
    storeId: message.storeId ?? null,
    answered: answer !== null,
    refused: answer?.refused ?? null,
    names: cookies.map((cookie) => cookie.name),
  })
  if (cookies.length === 0) return { status: null, names: [], refused: answer?.refused ?? 'no answer' }
  const header = cookies.map((cookie) => `${cookie.name}=${cookie.value}`).join('; ')
  try {
    const response = await get(new URL(message.url), { cookie: header, 'accept-encoding': 'identity' })
    response.destroy()
    return { status: response.statusCode, names: cookies.map((cookie) => cookie.name) }
  } catch (error) {
    return { status: null, names: cookies.map((cookie) => cookie.name), refused: error.message }
  }
}

const handlers = new Map([
  [
    'hello',
    (message) => {
      log('hello', { extension: message.extension, browser: message.browser, mode: message.mode, starts: message.starts })
      return { helper: VERSION, node: process.version, pid: process.pid, selftest: Boolean(selftest), folder: runFolder }
    },
  ],
  ['offer', onOffer],
  ['decision', onDecision],
  [
    'browserFinished',
    (message) => {
      // In the app, this is where a file the browser finished is filed by the rules.
      log('browserFinished', {
        offerId: message.offerId ?? null,
        downloadId: message.downloadId,
        url: message.url,
        path: message.path,
        bytes: message.bytes,
      })
    },
  ],
  [
    'event',
    (message) => {
      log('event', { name: message.name, data: message.data ?? {} })
      return { ok: true }
    },
  ],
  ['selftestCheck', (message) => ({ ok: selftest !== null && message.token === selftest.token && message.base === selftest.base })],
  [
    'selftestSet',
    (message) => {
      if (!selftest) return { ok: false }
      delayMs = Number(message.delayMs) || 0
      return { ok: true }
    },
  ],
  ['selftestAskCookies', (message) => (selftest ? onAskCookies(message) : { status: null, names: [], refused: 'not testing' })],
  [
    'selftestExit',
    () => {
      if (!selftest) return { ok: false }
      setTimeout(() => leave('the self-test asked'), 100)
      return { ok: true }
    },
  ],
  [
    'selftestDone',
    (message) => {
      log('selftestDone', { results: message.results ?? [] })
      return { ok: true }
    },
  ],
])

async function handle(message) {
  if (typeof message.replyTo === 'string') {
    const answer = answers.get(message.replyTo)
    answers.delete(message.replyTo)
    answer?.(message)
    return
  }
  const handler = handlers.get(message.type)
  let answer
  try {
    answer = handler ? await handler(message) : { error: `unknown message: ${message.type}` }
  } catch (error) {
    log('error', { type: message.type, error: error.message })
    answer = { error: error.message }
  }
  if (message.id !== undefined && answer !== undefined) send({ replyTo: message.id, ...answer })
}

function leave(reason) {
  log('exit', { reason })
  process.exit(0)
}

let unread = Buffer.alloc(0)
process.stdin.on('data', (chunk) => {
  unread = Buffer.concat([unread, chunk])
  while (unread.length >= 4) {
    const length = unread.readUInt32LE(0)
    if (unread.length < 4 + length) break
    const body = unread.subarray(4, 4 + length).toString('utf8')
    unread = unread.subarray(4 + length)
    let message
    try {
      message = JSON.parse(body)
    } catch {
      log('error', { error: 'a message that is not JSON' })
      continue
    }
    void handle(message)
  }
})
process.stdin.on('end', () => {
  // The extension's side is gone (its page was put to sleep, or the browser closed). Windows' browsers end the helper
  // themselves then, which is why the app, not a helper, must be the one downloading.
  closing = true
  log('stdinClosed', { saving: saving.size })
  if (saving.size === 0) leave('the browser closed the connection')
})

log('start', { helper: VERSION, node: process.version, selftest: Boolean(selftest), startedBy: args.slice(-1)[0] ?? null })
