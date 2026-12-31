// App-level browser hand-over end-to-end self-test (Scripts\Test-Browser.cmd):
// Runs the debug test copy (identifier io.github.fuzen777.tsundoku.browsertest) + headless Zen on a fresh isolated
// profile & data directory, verifying Steps 1–4, Rules, Downloaded Before, Alt+click / Shift+Alt+click, Send Link,
// live OtherCopy / Repair Connection, Clear Seen, pasted direct HTTP file links, privacy, and light/dark UI screenshots.
//
// Usage: node run.mjs [--exe <path>] [--zen <path>] [--screenshots <dir>] [--dir <workDir>] [--keep]

import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import http from 'node:http'
import crypto from 'node:crypto'
import { spawn, spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { control, freePort } from './marionette.mjs'

const here = path.dirname(fileURLToPath(import.meta.url))
const repoRoot = path.resolve(here, '..', '..')

function flag(name) {
  const index = process.argv.indexOf(name)
  return index >= 0 ? (process.argv[index + 1] ?? null) : null
}
const hasFlag = (name) => process.argv.includes(name)

function firstExisting(paths) {
  return paths.find((candidate) => candidate && fs.existsSync(candidate)) ?? null
}

const exe =
  flag('--exe') ??
  firstExisting([
    'D:\\Dev\\tsundoku\\arrange-test\\Tsundoku-arrange.exe',
    'D:\\Dev\\tsundoku\\target\\debug\\tsundoku.exe',
    path.join(repoRoot, 'tsundoku', 'target', 'debug', 'tsundoku.exe'),
  ])
if (!exe || !fs.existsSync(exe)) {
  throw new Error('Could not find Tsundoku debug test exe. Pass --exe <path> or build it first.')
}
const exeName = path.basename(exe)

const zenExe =
  flag('--zen') ??
  firstExisting([
    'D:\\Apps\\Zen Browser\\zen.exe',
    'C:\\Program Files\\Zen Browser\\zen.exe',
    path.join(os.homedir(), 'AppData', 'Local', 'Zen Browser', 'zen.exe'),
  ])
if (!zenExe || !fs.existsSync(zenExe)) {
  throw new Error('Could not find Zen Browser exe. Pass --zen <path>.')
}

const manifestPath = path.join(repoRoot, 'tsundoku', 'browser-extension', 'manifest.json')
const expectedExtensionVersion = JSON.parse(fs.readFileSync(manifestPath, 'utf8')).version
const screenshotsDir = flag('--screenshots')
const keepFiles = hasFlag('--keep')
const workRoot = flag('--dir') ?? fs.mkdtempSync(path.join(os.tmpdir(), 'tsundoku-browser-test-'))
const dataFolder = path.join(workRoot, 'data')
const extensionFolder = path.join(dataFolder, 'browser-extension')
const tsundokuDownloads = path.join(workRoot, 'tsundoku-downloads')
const runFolder = path.join(workRoot, 'run')
const browserDownloads = path.join(runFolder, 'browser-downloads')
const pickedDownloads = path.join(runFolder, 'picked')
const profile = path.join(runFolder, 'profile')
/** A debug build adds `.dev` to its identifier (Tsundoku Dev), and so to its helper's name. */
const host = 'io.github.fuzen777.tsundoku.browsertest.dev'
/** A debug build ships Tsundoku Dev's extension (`DEV_EXTENSION_ID`). */
const extensionId = 'tsundoku-dev@fuzen777'
const registryKey = `HKCU\\Software\\Mozilla\\NativeMessagingHosts\\${host}`
const aumidRegistryKey = `HKCU\\Software\\Classes\\AppUserModelId\\${host}`
const results = []

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
function say(text) {
  console.log(text)
}
function check(name, ok, detail = '') {
  results.push({ name, ok, detail })
  say(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? `  (${detail})` : ''}`)
}
function sha256(bytes) {
  return crypto.createHash('sha256').update(bytes).digest('hex')
}
function fileBytes(name, size) {
  const chunks = []
  let made = 0
  for (let counter = 0; made < size; counter += 1) {
    const block = crypto.createHash('sha256').update(`${name}:${counter}`).digest()
    chunks.push(block)
    made += block.length
  }
  return Buffer.concat(chunks).subarray(0, size)
}

function makeStoreZip(entryName, content) {
  const nameBuf = Buffer.from(entryName, 'utf8')
  const dataBuf = Buffer.from(content, 'utf8')
  let crc = 0xffffffff
  for (const b of dataBuf) {
    crc ^= b
    for (let i = 0; i < 8; i += 1) crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0)
  }
  crc = (crc ^ 0xffffffff) >>> 0

  const local = Buffer.alloc(30 + nameBuf.length)
  local.writeUInt32LE(0x04034b50, 0)
  local.writeUInt16LE(20, 4)
  local.writeUInt16LE(0, 6)
  local.writeUInt16LE(0, 8)
  local.writeUInt16LE(0, 10)
  local.writeUInt16LE(0, 12)
  local.writeUInt32LE(crc, 14)
  local.writeUInt32LE(dataBuf.length, 18)
  local.writeUInt32LE(dataBuf.length, 22)
  local.writeUInt16LE(nameBuf.length, 26)
  local.writeUInt16LE(0, 28)
  nameBuf.copy(local, 30)

  const cdOffset = local.length + dataBuf.length
  const central = Buffer.alloc(46 + nameBuf.length)
  central.writeUInt32LE(0x02014b50, 0)
  central.writeUInt16LE(20, 4)
  central.writeUInt16LE(20, 6)
  central.writeUInt16LE(0, 8)
  central.writeUInt16LE(0, 10)
  central.writeUInt16LE(0, 12)
  central.writeUInt16LE(0, 14)
  central.writeUInt32LE(crc, 16)
  central.writeUInt32LE(dataBuf.length, 20)
  central.writeUInt32LE(dataBuf.length, 24)
  central.writeUInt16LE(nameBuf.length, 28)
  central.writeUInt16LE(0, 30)
  central.writeUInt16LE(0, 32)
  central.writeUInt16LE(0, 34)
  central.writeUInt16LE(0, 36)
  central.writeUInt32LE(0, 38)
  central.writeUInt32LE(0, 42)
  nameBuf.copy(central, 46)

  const eocd = Buffer.alloc(22)
  eocd.writeUInt32LE(0x06054b50, 0)
  eocd.writeUInt16LE(0, 4)
  eocd.writeUInt16LE(0, 6)
  eocd.writeUInt16LE(1, 8)
  eocd.writeUInt16LE(1, 10)
  eocd.writeUInt32LE(central.length, 12)
  eocd.writeUInt32LE(cdOffset, 16)
  eocd.writeUInt16LE(0, 20)

  return Buffer.concat([local, dataBuf, central, eocd])
}

function makeTorrentFile(name, payloadText, announceUrl) {
  const bStr = (value) => {
    const buf = Buffer.isBuffer(value) ? value : Buffer.from(value, 'utf8')
    return Buffer.concat([Buffer.from(`${buf.length}:`, 'ascii'), buf])
  }
  const data = Buffer.from(payloadText, 'utf8')
  const pieces = crypto.createHash('sha1').update(data).digest()
  const info = Buffer.concat([
    Buffer.from('d'),
    bStr('length'),
    Buffer.from(`i${data.length}e`),
    bStr('name'),
    bStr(name),
    bStr('piece length'),
    Buffer.from('i16384e'),
    bStr('pieces'),
    bStr(pieces),
    Buffer.from('e'),
  ])
  return Buffer.concat([Buffer.from('d'), bStr('announce'), bStr(announceUrl), bStr('info'), info, Buffer.from('e')])
}

/** Runs a Windows command, again when it freezes: a stalling PC sometimes leaves one hanging before it starts. */
function runCommand(command, args) {
  let ran = null
  for (let attempt = 0; attempt < 4; attempt += 1) {
    ran = spawnSync(command, args, { encoding: 'utf8', timeout: 8_000 })
    if (ran.error?.code !== 'ETIMEDOUT') break
  }
  return ran
}

// Data & registry setup ------------------------------------------------------------------------------------------------

function readRegistryDefault(key) {
  const queried = runCommand('reg', ['query', key, '/ve'])
  if (queried.status !== 0) return null
  const match = /\(Default\)\s+REG_SZ\s+(.*)$/m.exec(queried.stdout)
  return match ? match[1].trim() : null
}

function writeRegistryDefault(key, value) {
  runCommand('reg', ['add', key, '/ve', '/t', 'REG_SZ', '/d', value, '/f'])
}

function deleteRegistryKey(key) {
  runCommand('reg', ['delete', key, '/f'])
}

function makeTestData(torrentPort) {
  fs.mkdirSync(dataFolder, { recursive: true })
  fs.mkdirSync(tsundokuDownloads, { recursive: true })
  const sourceData = 'D:\\Dev\\tsundoku\\data'
  const sourceTools = path.join(sourceData, 'tools')
  const sourceSettingsPath = path.join(sourceData, 'settings.json')
  let tools = { ytDlp: null, ffmpeg: null, deno: null, galleryDl: null, folder: null, caches: null }
  if (fs.existsSync(sourceTools) && fs.existsSync(sourceSettingsPath)) {
    fs.cpSync(sourceTools, path.join(dataFolder, 'tools'), { recursive: true })
    const srcSettings = JSON.parse(fs.readFileSync(sourceSettingsPath, 'utf8'))
    tools = srcSettings.tools ?? tools
  } else {
    // Fallback so first-run setup does not block if developer tools folder isn't present.
    tools = {
      ytDlp: { kind: 'external', path: 'C:\\Windows\\System32\\cmd.exe' },
      ffmpeg: { kind: 'external', path: 'C:\\Windows\\System32\\cmd.exe' },
      deno: null,
      galleryDl: null,
      folder: null,
      caches: null,
    }
  }
  const today = new Date().toISOString().slice(0, 10)
  const settings = {
    downloads: {
      folder: tsundokuDownloads,
      atOnce: 2,
      siteAtOnce: 0,
      cookiesBrowser: null,
      unpack: { enabled: true, place: 'smart', after: 'keep', passwords: [] },
    },
    adding: {
      watchClipboard: false,
      notify: false,
      downloadRightAway: false,
      clickNLoad: false,
      clipboardShortcut: null,
    },
    background: { keepInTray: true, startWithWindows: false },
    torrents: {
      port: torrentPort,
      dht: false,
      localDiscovery: false,
      portForwarding: false,
      unfinished: { on: false, folder: null },
    },
    debugLog: { mode: 'on', began: today },
    lastRunVersion: '0.2.111',
    tools,
  }
  fs.writeFileSync(path.join(dataFolder, 'settings.json'), JSON.stringify(settings, null, 2))
}

// App & CDP helpers ----------------------------------------------------------------------------------------------------

let spawnedAppPid = null
let spawnedZenPid = null

function killPidTree(pid) {
  if (pid) runCommand('taskkill', ['/PID', String(pid), '/T', '/F'])
}

function appPids() {
  const listed = runCommand('tasklist', ['/FI', `IMAGENAME eq ${exeName}`, '/FO', 'CSV', '/NH'])
  return listed.stdout
    .split(/\r?\n/)
    .filter((line) => line.startsWith(`"${exeName}"`))
    .map((line) => Number(line.split('","')[1]))
}

function stopApp() {
  if (spawnedAppPid) {
    killPidTree(spawnedAppPid)
    spawnedAppPid = null
  }
  for (const pid of appPids()) killPidTree(pid)
}

function startApp(appEnv, devtools) {
  const out = fs.openSync(path.join(workRoot, 'app-out.log'), 'a')
  const err = fs.openSync(path.join(workRoot, 'app-err.log'), 'a')
  const child = spawn(exe, ['--in-tray'], { env: appEnv, stdio: ['ignore', out, err], detached: true })
  child.unref()
  spawnedAppPid = child.pid
  return devtools
}

async function withCdp(devtools, fn, waitMs = 30_000) {
  const until = Date.now() + waitMs
  let lastError = null
  while (Date.now() < until) {
    try {
      // The main window, not the notifications' own (`?window=…`), which shows once something is downloaded.
      const pages = (await (await fetch(`http://127.0.0.1:${devtools}/json`)).json()).filter((entry) => !entry.url.includes('window='))
      const page =
        pages.find(
          (entry) =>
            (entry.type === 'page' && entry.url.includes('localhost')) ||
            entry.url.startsWith('tauri:') ||
            entry.url.startsWith('http://tauri'),
        ) ?? pages.find((entry) => entry.type === 'page')
      if (!page) throw new Error('no page yet')
      const socket = new WebSocket(page.webSocketDebuggerUrl)
      await new Promise((resolve, reject) => {
        socket.onopen = resolve
        socket.onerror = () => reject(new Error('DevTools socket failed'))
      })
      const sendCdp = (method, params = {}) =>
        new Promise((resolve, reject) => {
          const id = Math.floor(Math.random() * 1_000_000) + 1
          const timer = setTimeout(() => reject(new Error(`CDP timeout: ${method}`)), waitMs)
          const onMessage = (event) => {
            const msg = JSON.parse(event.data)
            if (msg.id !== id) return
            socket.removeEventListener('message', onMessage)
            clearTimeout(timer)
            if (msg.error) reject(new Error(msg.error.message))
            else resolve(msg.result)
          }
          socket.addEventListener('message', onMessage)
          socket.send(JSON.stringify({ id, method, params }))
        })
      try {
        return await fn(sendCdp)
      } finally {
        socket.close()
      }
    } catch (error) {
      lastError = error
      if (String(error?.message).includes('CDP timeout:')) break
      await pause(500)
    }
  }
  throw new Error(`DevTools: ${lastError?.message}`)
}

// Local test server ----------------------------------------------------------------------------------------------------

function startTestServer() {
  const requests = []
  const usedOnce = new Set()
  const tinyHits = { count: 0 }
  const waitCookieHits = { browserOrProbe: 0 }
  const zipPayload = makeStoreZip('hello-from-zip.txt', 'zipped-take-payload-ok')
  const chunkedTorrent = makeTorrentFile('Tracker Chunked Release', 'chunked-torrent-payload', 'http://127.0.0.1:9/announce')
  const adoptedTorrent = makeTorrentFile('Adopted OneTime Torrent', 'adopted-torrent-payload', 'http://127.0.0.1:9/announce')
  const pickedTorrent = makeTorrentFile('Picked Manual Torrent', 'picked-torrent-payload', 'http://127.0.0.1:9/announce')
  const tinyRuleTorrent = makeTorrentFile('Small Rule Bypass Torrent', 'small-rule-torrent', 'http://127.0.0.1:9/announce')

  const files = {
    'plain.bin': fileBytes('plain.bin', 128 * 1024),
    'take-plain.bin': fileBytes('take-plain.bin', 256 * 1024),
    'take-cookie.bin': fileBytes('take-cookie.bin', 64 * 1024),
    'take-redirect.bin': fileBytes('take-redirect.bin', 64 * 1024),
    'tiny-race.txt': Buffer.from('tiny-adopt-payload-v1', 'utf8'),
    'once.bin': fileBytes('once.bin', 512 * 1024),
    'swap.zip': makeStoreZip('swap-content.txt', 'swap-payload-ok'),
    'bundle.zip': zipPayload,
    'picked-attr.txt': Buffer.from('picked-folder-untouched-content', 'utf8'),
    'post.bin': fileBytes('post.bin', 64 * 1024),
    'slow-slot.bin': fileBytes('slow-slot.bin', 512 * 1024),
    'slow-direct.bin': fileBytes('slow-direct.bin', 512 * 1024),
    'marks-slow.bin': fileBytes('marks-slow.bin', 2 * 1024 * 1024),
    'wait-cookie.bin': fileBytes('wait-cookie.bin', 64 * 1024),
    'small-rule.bin': fileBytes('small-rule.bin', 32 * 1024),
    'leave-me.bin': fileBytes('leave-me.bin', 48 * 1024),
    'rule-take.bin': fileBytes('rule-take.bin', 48 * 1024),
    'look-still.bin': fileBytes('look-still.bin', 48 * 1024),
    'alt-bypass.bin': fileBytes('alt-bypass.bin', 40 * 1024),
    'pasted-direct.zip': makeStoreZip('pasted.txt', 'pasted-direct-http-ok'),
  }

  function cookiesOf(req) {
    const map = new Map()
    for (const part of (req.headers.cookie ?? '').split(';')) {
      const [k, ...v] = part.trim().split('=')
      if (k) map.set(k, v.join('='))
    }
    return map
  }

  function sendHtml(res, statusCode, body) {
    const html = `<!doctype html><meta charset="utf-8"><title>Tsundoku Browser Test</title>${body}`
    res.writeHead(statusCode, { 'Content-Type': 'text/html; charset=utf-8', 'Content-Length': Buffer.byteLength(html) })
    res.end(html)
  }

  function sendAttachment(res, name, buf, kind = 'application/octet-stream') {
    res.writeHead(200, {
      'Content-Type': kind,
      'Content-Length': buf.length,
      'Content-Disposition': `attachment; filename="${name}"`,
    })
    res.end(buf)
  }

  function sendSlowFile(res, bytes, { kind = 'application/octet-stream', attachment = true, name, chunkDelayMs = 150, chunkSize = 128 * 1024 }) {
    const headers = { 'Content-Type': kind, 'Content-Length': bytes.length }
    if (attachment) headers['Content-Disposition'] = `attachment; filename="${name}"`
    res.writeHead(200, headers)
    let offset = 0
    const timer = setInterval(() => {
      if (res.destroyed) {
        clearInterval(timer)
        return
      }
      const next = bytes.subarray(offset, offset + chunkSize)
      res.write(next)
      offset += next.length
      if (offset >= bytes.length) {
        clearInterval(timer)
        res.end()
      }
    }, chunkDelayMs)
  }

  const server = http.createServer((req, res) => {
    const url = new URL(req.url, 'http://127.0.0.1')
    const cookies = cookiesOf(req)
    const fromApp = req.headers['accept-encoding'] === 'identity'
    const entry = {
      path: url.pathname + url.search,
      method: req.method,
      fromApp,
      session: cookies.get('session') ?? null,
      status: 0,
    }
    requests.push(entry)
    res.on('finish', () => {
      entry.status = res.statusCode
    })

    switch (url.pathname) {
      case '/page/plain.html':
        return sendHtml(res, 200, '<p>Ready.</p>')
      case '/page/leave-by-rule.html':
        return sendHtml(res, 200, '<p>Leave by rule.</p>')
      case '/page/take-by-rule.html':
        return sendHtml(res, 200, '<p>Take by rule.</p>')
      case '/page/send-me.html':
        // Its second file is only there once the page's own script has run, which Tsundoku reading the page wouldn't see.
        return sendHtml(res, 200, `<p>Send this page.</p>
          <a href="/file/listed.zip">Listed</a><a href="/page/plain.html">Another page</a>
          <script>document.body.insertAdjacentHTML('beforeend', '<a href="/file/late.7z">Late</a>')</script>`)
      case '/set-cookie': {
        const value = url.searchParams.get('value') ?? ''
        res.setHeader('Set-Cookie', `session=${value}; Path=/; HttpOnly`)
        return sendHtml(res, 200, `<p>Cookie=${value}</p>`)
      }
      case '/page/marks.html':
        return sendHtml(res, 200, `<p style="width:400px">Before <a id="done" href="/file/pasted-direct.zip">a file I have</a> and after.
          <a id="none" href="/file/never-seen.bin">One I don't</a></p>
          <div><a id="pic" href="/file/pasted-direct.zip"><img src="/page/pic.svg" width="160" height="120" alt=""></a>
          <a id="title" href="/file/pasted-direct.zip?from=title">Its title</a></div>
          <p><a id="waiting" href="/file/take-plain.bin">One waiting in Pending</a></p>
          <p><a id="unread" href="/page/send-me.html">A page that couldn't be read</a></p>
          <p><a id="slow" href="/file/marks-slow.bin">A slow one</a></p>
          <p><a id="post" href="https://www.pixiv.net/en/artworks/424242">A post of 12 images</a></p>
          <p><a id="artist" href="https://www.pixiv.net/en/users/11">An artist</a></p>`)
      case '/page/pic.svg':
        res.writeHead(200, { 'content-type': 'image/svg+xml' })
        return res.end('<svg xmlns="http://www.w3.org/2000/svg" width="160" height="120"><rect width="160" height="120" fill="#f7b27a"/></svg>')
      case '/page/tiny-download.html':
        return sendHtml(
          res,
          200,
          '<a id="tiny" download="tiny-race.txt" href="/file/tiny-race.txt">Save</a>' +
            '<script>document.getElementById("tiny").click()</script>',
        )
      case '/page/post.html':
        return sendHtml(
          res,
          200,
          '<form method="post" action="/file/post.bin"><input name="x" value="1"></form>' +
            '<script>document.forms[0].submit()</script>',
        )
      case '/page/magnet.html':
        return sendHtml(
          res,
          200,
          '<a id="mag" href="magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Clicked%20Magnet&tr=https://tracker.example/passkey-secret">Magnet</a>',
        )
      case '/redirect/magnet':
        res.writeHead(302, {
          Location: 'magnet:?xt=urn:btih:fedcba9876543210fedcba9876543210fedcba98&dn=Redirect%20Magnet',
        })
        return res.end()
      case '/download.php': {
        if (cookies.get('session') !== url.searchParams.get('expect')) return sendHtml(res, 403, 'Need cookie')
        res.writeHead(200, { 'Content-Type': 'application/x-bittorrent' })
        res.write(chunkedTorrent.subarray(0, 20))
        setTimeout(() => res.end(chunkedTorrent.subarray(20)), 50)
        return
      }
      case '/file/once.torrent': {
        const once = url.searchParams.get('once') ?? ''
        if (usedOnce.has(once)) return sendHtml(res, 410, 'Gone')
        usedOnce.add(once)
        return sendSlowFile(res, adoptedTorrent, {
          kind: 'application/x-bittorrent',
          name: 'once.torrent',
          chunkDelayMs: 60,
          chunkSize: 64,
        })
      }
      case '/file/picked-manual.torrent':
        res.writeHead(200, { 'Content-Type': 'application/x-bittorrent', 'Content-Length': pickedTorrent.length })
        return res.end(pickedTorrent)
      case '/file/small.torrent':
        res.writeHead(200, { 'Content-Type': 'application/x-bittorrent', 'Content-Length': tinyRuleTorrent.length })
        return res.end(tinyRuleTorrent)
      case '/redirect/slow':
        res.writeHead(302, { Location: '/file/take-redirect.bin' })
        return res.end()
      case '/file/take-redirect.bin': {
        const send = () => sendAttachment(res, 'take-redirect.bin', files['take-redirect.bin'])
        if (fromApp) return setTimeout(send, 3800)
        return send()
      }
      case '/file/tiny-race.txt': {
        tinyHits.count += 1
        const send = () => {
          const buf = files['tiny-race.txt']
          res.writeHead(200, { 'Content-Type': 'text/plain; charset=utf-8', 'Content-Length': buf.length })
          res.end(buf)
        }
        if (fromApp) return setTimeout(send, 700)
        return send()
      }
      case '/file/take-cookie.bin': {
        if (cookies.get('session') !== url.searchParams.get('expect')) return sendHtml(res, 403, 'Need cookie')
        return sendAttachment(res, 'take-cookie.bin', files['take-cookie.bin'], 'application/zip')
      }
      case '/file/once.bin': {
        const once = url.searchParams.get('once') ?? ''
        if (usedOnce.has(once)) return sendHtml(res, 410, 'Gone')
        usedOnce.add(once)
        return sendSlowFile(res, files['once.bin'], { name: 'once.bin', chunkDelayMs: 120, chunkSize: 128 * 1024 })
      }
      case '/file/swap.zip': {
        if (fromApp) return sendHtml(res, 200, '<!doctype html><title>Check</title><p>Bot check</p>')
        return sendAttachment(res, 'swap.zip', files['swap.zip'], 'application/zip')
      }
      case '/file/picked-attr.txt': {
        const buf = files['picked-attr.txt']
        res.writeHead(200, { 'Content-Type': 'text/plain; charset=utf-8', 'Content-Length': buf.length })
        return res.end(buf)
      }
      case '/file/post.bin': {
        if (req.method !== 'POST') return sendHtml(res, 405, 'POST only')
        req.resume()
        return sendAttachment(res, 'post.bin', files['post.bin'])
      }
      case '/file/slow-slot.bin': {
        if (fromApp) {
          return sendSlowFile(res, files['slow-slot.bin'], { name: 'slow-slot.bin', chunkDelayMs: 400, chunkSize: 64 * 1024 })
        }
        return sendAttachment(res, 'slow-slot.bin', files['slow-slot.bin'])
      }
      case '/file/marks-slow.bin':
        return sendSlowFile(res, files['marks-slow.bin'], { name: 'marks-slow.bin', chunkDelayMs: 400, chunkSize: 64 * 1024 })
      case '/file/slow-direct.bin': {
        if (fromApp) {
          return setTimeout(() => sendAttachment(res, 'slow-direct.bin', files['slow-direct.bin']), 4200)
        }
        return sendSlowFile(res, files['slow-direct.bin'], { name: 'slow-direct.bin', chunkDelayMs: 700, chunkSize: 64 * 1024 })
      }
      case '/file/wait-cookie.bin': {
        if (!fromApp) return sendAttachment(res, 'wait-cookie.bin', files['wait-cookie.bin'])
        waitCookieHits.browserOrProbe += 1
        const expected = waitCookieHits.browserOrProbe === 1 ? 'initial-secret' : 'fresh-rotated'
        if (cookies.get('session') !== expected) return sendHtml(res, 403, `Expected ${expected}`)
        return sendAttachment(res, 'wait-cookie.bin', files['wait-cookie.bin'])
      }
      case '/file/bundle.zip':
      case '/file/pasted-direct.zip': {
        const name = url.pathname.slice('/file/'.length)
        return sendAttachment(res, name, files[name], 'application/zip')
      }
      case '/file/plain.bin':
      case '/file/take-plain.bin':
      case '/file/small-rule.bin':
      case '/file/leave-me.bin':
      case '/file/rule-take.bin':
      case '/file/look-still.bin':
      case '/file/alt-bypass.bin': {
        const name = url.pathname.slice('/file/'.length)
        return sendAttachment(res, name, files[name])
      }
      default:
        return sendHtml(res, 404, 'Not found')
    }
  })

  return new Promise((resolve) =>
    server.listen(0, '127.0.0.1', () =>
      resolve({ server, requests, files, base: `http://127.0.0.1:${server.address().port}` }),
    ),
  )
}

// Main -----------------------------------------------------------------------------------------------------------------

async function main() {
  const previousRegistry = readRegistryDefault(registryKey)
  let cleaned = false
  const cleanupAll = () => {
    if (cleaned) return
    cleaned = true
    if (spawnedZenPid) {
      killPidTree(spawnedZenPid)
      spawnedZenPid = null
    }
    stopApp()
    if (previousRegistry !== null) writeRegistryDefault(registryKey, previousRegistry)
    else deleteRegistryKey(registryKey)
    deleteRegistryKey(aumidRegistryKey)
    if (!keepFiles) {
      try {
        fs.rmSync(workRoot, { recursive: true, force: true, maxRetries: 5, retryDelay: 250 })
      } catch {
        // ignore best-effort cleanup
      }
    }
  }

  const hardTimer = setTimeout(() => {
    console.error('HARD TIMEOUT EXCEEDED (8 min)')
    cleanupAll()
    process.exit(3)
  }, 8 * 60_000)
  hardTimer.unref()

  try {
  stopApp()
  deleteRegistryKey(registryKey)
  deleteRegistryKey(aumidRegistryKey)

  fs.mkdirSync(browserDownloads, { recursive: true })
  fs.mkdirSync(pickedDownloads, { recursive: true })
  fs.mkdirSync(profile, { recursive: true })
  if (screenshotsDir) fs.mkdirSync(screenshotsDir, { recursive: true })

  const devtools = await freePort()
  const torrentPort = await freePort()
  makeTestData(torrentPort)

  const appEnv = {
    ...process.env,
    TSUNDOKU_DATA_DIR: dataFolder,
    TSUNDOKU_BROWSER_PROFILE: profile,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${devtools}`,
  }

  const cdpEvaluate = (expression, waitMs = 30_000) =>
    withCdp(
      devtools,
      async (sendCdp) => {
        const answer = await sendCdp('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })
        if (answer.exceptionDetails) throw new Error(JSON.stringify(answer.exceptionDetails).slice(0, 400))
        return answer.result.value
      },
      waitMs,
    )
  const invoke = (cmd, args = {}, waitMs = 30_000) =>
    cdpEvaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`, waitMs)
  const seen = () => invoke('browser_seen')
  const status = () => invoke('browser_status')
  const queueItems = () => invoke('queue_items')
  const allTorrents = () => invoke('torrents')
  const historyPage = () =>
    invoke('history_page', {
      query: {
        search: null,
        site: null,
        preset: null,
        kind: null,
        files: null,
        downloadedFrom: null,
        downloadedUntil: null,
        watchedSource: null,
        group: 'none',
        sort: 'downloaded',
        descending: true,
      },
      offset: 0,
      limit: 50,
    })

  /** Whether a file in the browser's downloads folder gets there (or goes, for `present` false) in time. */
  async function browserFile(name, present = true, ms = 10_000) {
    const until = Date.now() + ms
    while (Date.now() < until) {
      if (fs.existsSync(path.join(browserDownloads, name)) === present) return true
      await pause(200)
    }
    return false
  }

  async function waitForSeen(name, ready, ms = 35_000) {
    const until = Date.now() + ms
    let last = null
    while (Date.now() < until) {
      const list = await seen().catch(() => [])
      const byName = list.filter((entry) => entry.name === name)
      const matched = byName.find(ready)
      if (matched) return matched
      last = byName[0] ?? null
      await pause(300)
    }
    return last
  }

  async function waitForQueue(name, ready, ms = 35_000) {
    const until = Date.now() + ms
    let last = null
    while (Date.now() < until) {
      const list = await queueItems().catch(() => [])
      const byName = list.filter((entry) => entry.video.title.includes(name) || entry.fileName?.includes(name))
      const matched = byName.find(ready)
      if (matched) return matched
      last = byName.at(-1) ?? null
      await pause(300)
    }
    return last
  }

  async function waitForTorrent(matchFn, ms = 25_000) {
    const until = Date.now() + ms
    let last = null
    while (Date.now() < until) {
      const list = await allTorrents().catch(() => [])
      last = list.find(matchFn) ?? null
      if (last) return last
      await pause(300)
    }
    return last
  }

  const snap = async (filename) => {
    if (!screenshotsDir) return
    const appOpts = await invoke('appearance_options')
    for (const theme of ['dark', 'light']) {
      await invoke('save_appearance_options', { options: { ...appOpts, theme } })
      await pause(350)
      const shot = await withCdp(devtools, (s) => s('Page.captureScreenshot', { format: 'png' }))
      fs.writeFileSync(path.join(screenshotsDir, `${filename}-${theme}.png`), Buffer.from(shot.data, 'base64'))
    }
    await invoke('save_appearance_options', { options: appOpts })
  }

  startApp(appEnv, devtools)
  say(`App started (${spawnedAppPid}) on CDP ${devtools}.`)
  // A busy PC can take a while to start it.
  const started = await invoke('browser_status', {}, 120_000)
  check(
    `helper registered & shipped extension ${expectedExtensionVersion}`,
    started.helper.kind === 'registered' && started.extension.version === expectedExtensionVersion,
    JSON.stringify({ helper: started.helper, version: started.extension?.version }),
  )
  check('Take is the default', started.take === 'take', String(started.take))

  const initialRules = await invoke('folder_rules')
  const starterRule = initialRules.find((r) => r.id === 'browser-small-files')
  check(
    '20a. Starter rule Small Browser Downloads ships disabled on fresh/upgrade',
    Boolean(starterRule) && starterRule.enabled === false && starterRule.takeBrowser === 'adopt',
    JSON.stringify(starterRule),
  )

  const testServer = await startTestServer()
  const marionettePort = await freePort()
  const prefs = {
    'xpinstall.signatures.required': false,
    'marionette.port': marionettePort,
    'browser.download.dir': browserDownloads,
    'browser.download.folderList': 2,
    'browser.download.useDownloadDir': true,
    'browser.download.always_ask_before_handling_new_types': false,
    'browser.download.alwaysOpenPanel': false,
    'browser.download.manager.addToRecentDocs': false,
    'browser.shell.checkDefaultBrowser': false,
    'browser.startup.homepage_override.mstone': 'ignore',
    'startup.homepage_welcome_url': 'about:blank',
    'datareporting.policy.dataSubmissionEnabled': false,
    'app.update.auto': false,
    'zen.welcome-screen.seen': true,
    'network.security.ports.banned.override': '1-65535',
  }
  fs.writeFileSync(
    path.join(profile, 'user.js'),
    Object.entries(prefs)
      .map(([n, v]) => `user_pref(${JSON.stringify(n)}, ${JSON.stringify(v)});\n`)
      .join(''),
  )

  const zen = spawn(zenExe, ['-wait-for-browser', '-marionette', '-no-remote', '-profile', profile], {
    env: { ...appEnv, MOZ_HEADLESS: '1', MOZ_REMOTE_ALLOW_SYSTEM_ACCESS: '1' },
    stdio: 'ignore',
  })
  spawnedZenPid = zen.pid
  const routedDownloads = path.join(tsundokuDownloads, '127.0.0.1')
  const remote = await control(marionettePort, 60_000)

  let extUuidValue = null
  try {
    await remote.send('WebDriver:NewSession', { capabilities: { alwaysMatch: { pageLoadStrategy: 'none' } } })

    // Wait for AddonManager readiness before installing the extension so Zen's first-run startup never races it.
    await remote.send('Marionette:SetContext', { value: 'chrome' })
    const addonReadyUntil = Date.now() + 15_000
    while (Date.now() < addonReadyUntil) {
      const ready = await remote
        .send('WebDriver:ExecuteScript', {
          script: `return ChromeUtils.importESModule('resource://gre/modules/AddonManager.sys.mjs').AddonManager.isReady`,
          args: [],
        })
        .catch(() => null)
      if (ready?.value === true) break
      await pause(250)
    }

    // Through the add-on manager: Zen 1.28b installs what Marionette's own Addon:Install asks for, but never answers it.
    const installed = await remote.send('WebDriver:ExecuteAsyncScript', {
      script: `
        const done = arguments[arguments.length - 1];
        const { AddonManager } = ChromeUtils.importESModule('resource://gre/modules/AddonManager.sys.mjs');
        const { FileUtils } = ChromeUtils.importESModule('resource://gre/modules/FileUtils.sys.mjs');
        AddonManager.getInstallForFile(new FileUtils.File(arguments[0]), null, { source: 'internal' })
          .then((install) => {
            install.addListener({
              onInstallEnded: () => done('installed'),
              onInstallFailed: () => done('failed: ' + install.error),
              onInstallCancelled: () => done('cancelled'),
            });
            install.install();
          })
          .catch((error) => done('failed: ' + error));
      `,
      args: [started.extension.file],
    })
    if (installed?.value !== 'installed') throw new Error(`Extension install ${installed?.value}`)

    // Wait until the extension gets a WebExtension UUID (up to 15 s) before proceeding.
    const uuidUntil = Date.now() + 15_000
    while (Date.now() < uuidUntil) {
      const uuidRes = await remote
        .send('WebDriver:ExecuteScript', {
          script: `return JSON.parse(Services.prefs.getStringPref('extensions.webextensions.uuids', '{}'))[arguments[0]] ?? null`,
          args: [extensionId],
        })
        .catch(() => null)
      if (uuidRes?.value) {
        extUuidValue = uuidRes.value
        break
      }
      await pause(250)
    }
    await remote.send('Marionette:SetContext', { value: 'content' })
    if (!extUuidValue) throw new Error('Extension did not finish registering within 15s')
    await pause(800)

    const go = (url) => remote.send('WebDriver:Navigate', { url })
    const click = (url) =>
      remote.send('WebDriver:ExecuteScript', {
        script: 'const link = document.createElement("a"); link.href = arguments[0]; document.body.append(link); link.click()',
        args: [url],
      })

    await go(`${testServer.base}/page/plain.html`)
    await pause(800)

    // Opens Settings → Browser & Capture, closing What's New (which opens over the first start) before it.
    const openBrowserSettings = async () => {
      for (const label of ['Close', 'Settings', 'Browser & Capture']) {
        await cdpEvaluate(`[...document.querySelectorAll('button')].find((b) => b.textContent.trim() === ${JSON.stringify(label)})?.click()`)
        await pause(400)
      }
      await cdpEvaluate(`document.getElementById('settings-browser')?.scrollIntoView()`)
    }

    // The names in the browser's own downloads list.
    const browserList = async () => {
      await remote.send('Marionette:SetContext', { value: 'chrome' })
      const listed = await remote.send('WebDriver:ExecuteAsyncScript', {
        script: `
          const done = arguments[arguments.length - 1];
          const { Downloads } = ChromeUtils.importESModule("resource://gre/modules/Downloads.sys.mjs");
          Downloads.getList(Downloads.ALL)
            .then((list) => list.getAll())
            .then((all) => done(all.map((dl) => dl.target.path.split("\\\\").pop())), (e) => done([String(e)]));
        `,
        args: [],
      })
      await remote.send('Marionette:SetContext', { value: 'content' })
      return listed.value
    }

    // 1. Settings' choice: Leave -> Look mode
    const chooseTake = async (label) => {
      await openBrowserSettings()
      return cdpEvaluate(`(() => {
        const row = [...document.querySelectorAll('#settings-browser label')].find((l) => l.querySelector('.font-medium')?.textContent === ${JSON.stringify(label)});
        const radio = row?.querySelector('input[type="radio"]');
        if (!radio) return false;
        radio.click();
        return true;
      })()`)
    }
    await openBrowserSettings()
    await snap('settings-take')
    const toggledOff = await chooseTake('Leave')
    await pause(500)
    const afterOff = await status()
    check('1a. Settings: Leave is saved', toggledOff && afterOff.take === 'leave')

    await click(`${testServer.base}/file/plain.bin`)
    const plainLook = await waitForSeen('plain.bin', (e) => e.answeredIn !== null && e.browser !== null)
    check(
      '1b. Look mode: plain.bin -> Would Take & finished in browser',
      plainLook?.verdict.kind === 'wouldTake' && plainLook?.browser?.kind === 'finished' && fs.existsSync(path.join(browserDownloads, 'plain.bin')),
    )

    // 1c. Adopt as the default, with no rule: the browser downloads it, Tsundoku moves it, its entry stays.
    fs.rmSync(path.join(browserDownloads, 'plain.bin'), { force: true })
    const choseAdopt = await chooseTake('Adopt')
    await pause(500)
    const adoptStatus = await status()
    await click(`${testServer.base}/file/plain.bin`)
    const defaultAdoptSeen = await waitForSeen('plain.bin', (e) => e.verdict.kind === 'adopted')
    const defaultAdoptItem = await waitForQueue('plain.bin', (i) => i.state === 'done')
    await pause(500)
    check(
      '1c. Settings: Adopt moves the finished file without a rule and keeps the browser entry',
      choseAdopt &&
        adoptStatus.take === 'adopt' &&
        defaultAdoptSeen?.verdict.kind === 'adopted' &&
        defaultAdoptItem?.state === 'done' &&
        fs.existsSync(path.join(routedDownloads, 'plain.bin')) &&
        (await browserList()).filter((name) => name === 'plain.bin').length === 2,
      JSON.stringify(await browserList()),
    )

    // 2. Back to Take
    const toggledOn = await chooseTake('Take')
    await pause(500)
    const afterToggle = await status()
    check(
      '2. Settings: Take is saved',
      toggledOn && afterToggle.take === 'take',
      JSON.stringify({ toggledOn, take: afterToggle.take, page: await cdpEvaluate(`document.querySelector('main')?.innerText.slice(0, 200)`) }),
    )

    // 3. Plain Take
    await click(`${testServer.base}/file/take-plain.bin`)
    const plainTakeSeen = await waitForSeen('take-plain.bin', (e) => e.verdict.kind === 'taken')
    const plainTakeItem = await waitForQueue('take-plain.bin', (i) => i.state === 'done')
    const takenPath = path.join(routedDownloads, 'take-plain.bin')
    check(
      '3. Plain Take: Seen=Taken, browser cancelled, queue=done, SHA-256 matches',
      plainTakeSeen?.verdict.kind === 'taken' &&
        plainTakeItem?.state === 'done' &&
        !fs.existsSync(path.join(browserDownloads, 'take-plain.bin')) &&
        fs.existsSync(takenPath) &&
        sha256(fs.readFileSync(takenPath)) === sha256(testServer.files['take-plain.bin']),
    )

    // 4. HttpOnly cookie Take
    await go(`${testServer.base}/set-cookie?value=s3cr3t-session`)
    await pause(400)
    await click(`${testServer.base}/file/take-cookie.bin?expect=s3cr3t-session`)
    const cookieTakeItem = await waitForQueue('take-cookie.bin', (i) => i.state === 'done')
    const cookiePath = path.join(routedDownloads, 'take-cookie.bin')
    check(
      '4. HttpOnly cookie Take: SHA-256 matches',
      cookieTakeItem?.state === 'done' && fs.existsSync(cookiePath) && sha256(fs.readFileSync(cookiePath)) === sha256(testServer.files['take-cookie.bin']),
    )

    // 5. Redirected Take within 6s hold
    await click(`${testServer.base}/redirect/slow`)
    const redirSeen = await waitForSeen('take-redirect.bin', (e) => e.verdict.kind === 'taken', 40_000)
    const redirItem = await waitForQueue('take-redirect.bin', (i) => i.state === 'done', 40_000)
    const redirPath = path.join(routedDownloads, 'take-redirect.bin')
    check(
      '5. Redirected Take (3.8s > 3s, < 6s): Seen=Taken & SHA-256 matches',
      redirSeen?.verdict.kind === 'taken' &&
        redirSeen?.redirected === true &&
        redirItem?.state === 'done' &&
        fs.existsSync(redirPath) &&
        sha256(fs.readFileSync(redirPath)) === sha256(testServer.files['take-redirect.bin']),
    )

    // 5b. Slow direct Late Take (4.2s > 3s Phase 1 hold, < 30s Phase 2 window)
    await click(`${testServer.base}/file/slow-direct.bin`)
    const slowDirectSeen = await waitForSeen('slow-direct.bin', (e) => e.verdict.kind === 'taken', 40_000)
    const slowDirectItem = await waitForQueue('slow-direct.bin', (i) => i.state === 'done', 40_000)
    const slowDirectPath = path.join(routedDownloads, 'slow-direct.bin')
    check(
      '5b. Slow direct Late Take (4.2s > 3s hold): Seen=Taken, browser cancelled & SHA-256 matches',
      slowDirectSeen?.verdict.kind === 'taken' &&
        slowDirectItem?.state === 'done' &&
        !fs.existsSync(path.join(browserDownloads, 'slow-direct.bin')) &&
        fs.existsSync(slowDirectPath) &&
        sha256(fs.readFileSync(slowDirectPath)) === sha256(testServer.files['slow-direct.bin']),
    )

    // 6. <a download> Adopt race
    await go(`${testServer.base}/page/tiny-download.html`)
    const tiny1Seen = await waitForSeen('tiny-race.txt', (e) => e.verdict.kind === 'adopted')
    const tiny1Item = await waitForQueue('tiny-race.txt', (i) => i.state === 'done')
    check(
      '6. <a download> tiny race Adopt: Seen=Adopted, moved out of browser-downloads',
      tiny1Seen?.verdict.kind === 'adopted' && tiny1Item?.state === 'done' && fs.existsSync(path.join(routedDownloads, 'tiny-race.txt')) && !fs.existsSync(path.join(browserDownloads, 'tiny-race.txt')),
    )

    // 7. 410 one-time refusal Adopt
    await click(`${testServer.base}/file/once.bin?once=only-once`)
    const onceSeen = await waitForSeen('once.bin', (e) => e.verdict.kind === 'adopted', 40_000)
    const onceItem = await waitForQueue('once.bin', (i) => i.state === 'done', 40_000)
    const onceDest = path.join(routedDownloads, 'once.bin')
    check(
      '7. 410 one-time refusal Adopt: SHA-256 matches & browser copy gone',
      onceSeen?.verdict.kind === 'adopted' &&
        onceItem?.state === 'done' &&
        !fs.existsSync(path.join(browserDownloads, 'once.bin')) &&
        fs.existsSync(onceDest) &&
        sha256(fs.readFileSync(onceDest)) === sha256(testServer.files['once.bin']),
    )

    await pause(500)
    const listedAfterAdopt = await browserList()
    check(
      '7b. Adopted downloads stay in the browser list, taken ones are erased',
      listedAfterAdopt.includes('tiny-race.txt') &&
        listedAfterAdopt.includes('once.bin') &&
        !listedAfterAdopt.includes('take-plain.bin') &&
        !listedAfterAdopt.includes('slow-direct.bin'),
      JSON.stringify(listedAfterAdopt),
    )

    // 8. HTML bot-check refusal Adopt
    await click(`${testServer.base}/file/swap.zip`)
    const swapSeen = await waitForSeen('swap.zip', (e) => e.verdict.kind === 'adopted', 40_000)
    const swapItem = await waitForQueue('swap.zip', (i) => i.state === 'done', 40_000)
    const swapDest = path.join(routedDownloads, 'swap.zip')
    check(
      '8. HTML bot-check refusal Adopt: zip moved cleanly',
      swapSeen?.verdict.kind === 'adopted' && swapItem?.state === 'done' && fs.existsSync(swapDest) && sha256(fs.readFileSync(swapDest)) === sha256(testServer.files['swap.zip']),
    )

    // 9. Archive Take + automatic unpack
    await click(`${testServer.base}/file/bundle.zip`)
    const bundleItem = await waitForQueue('bundle.zip', (i) => i.state === 'done', 40_000)
    const unpackedFile = path.join(routedDownloads, 'hello-from-zip.txt')
    check(
      '9. Archive Take + unpack: hello-from-zip.txt extracted',
      bundleItem?.state === 'done' && fs.existsSync(unpackedFile) && fs.readFileSync(unpackedFile, 'utf8') === 'zipped-take-payload-ok',
    )

    // 10. Picked folder untouched
    const pickedTarget = path.join(pickedDownloads, 'picked-attr.txt')
    await remote.send('Marionette:SetContext', { value: 'chrome' })
    await remote.send('WebDriver:ExecuteAsyncScript', {
      script: `
        const [sourceUrl, targetPath, done] = arguments;
        const { Downloads } = ChromeUtils.importESModule("resource://gre/modules/Downloads.sys.mjs");
        Downloads.getList(Downloads.ALL).then(async (list) => {
          const dl = await Downloads.createDownload({ source: sourceUrl, target: targetPath });
          await list.add(dl);
          await dl.start();
          done({ succeeded: dl.succeeded });
        }).catch((e) => done({ err: String(e) }));
      `,
      args: [`${testServer.base}/file/picked-attr.txt`, pickedTarget],
    })
    await remote.send('Marionette:SetContext', { value: 'content' })
    const pickedSeen = await waitForSeen('picked-attr.txt', (e) => e.verdict.kind === 'left', 20_000)
    check(
      '10. Picked folder untouched: Seen=Left(pickedFolder)',
      pickedSeen?.verdict.kind === 'left' && pickedSeen?.verdict.reason?.kind === 'pickedFolder' && fs.existsSync(pickedTarget),
    )

    // 11. POST form untouched
    await click(`${testServer.base}/page/post.html`)
    const postSeen = await waitForSeen('post.bin', () => true, 20_000)
    check('11. POST form untouched: Seen=Left(form)', postSeen?.verdict.kind === 'left' && postSeen?.verdict.reason?.kind === 'form')

    // 12. Waiting download getCookies
    const opts = await invoke('download_options')
    await invoke('save_download_options', { options: { ...opts, atOnce: 1 } })
    await go(`${testServer.base}/set-cookie?value=initial-secret`)
    await pause(300)
    await click(`${testServer.base}/file/slow-slot.bin`)
    await pause(400)
    await click(`${testServer.base}/file/wait-cookie.bin`)
    const waitTaken = await waitForSeen('wait-cookie.bin', (e) => e.verdict.kind === 'taken', 20_000)
    await go(`${testServer.base}/set-cookie?value=fresh-rotated`)
    const waitCookieDone = await waitForQueue('wait-cookie.bin', (i) => i.state === 'done', 40_000)
    const waitPath = path.join(routedDownloads, 'wait-cookie.bin')
    check(
      '12. Waiting download getCookies: fetched rotated cookie & finished',
      Boolean(waitTaken) && waitCookieDone?.state === 'done' && fs.existsSync(waitPath) && sha256(fs.readFileSync(waitPath)) === sha256(testServer.files['wait-cookie.bin']),
    )

    // 15. Native .torrent Take (chunked behind cookie)
    await click(`${testServer.base}/download.php?id=42&expect=fresh-rotated`)
    const takenTorrentSeen = await waitForSeen('download.php', (e) => e.verdict.kind === 'taken', 20_000)
    const takenTorrent = await waitForTorrent((t) => t.name === 'Tracker Chunked Release')
    check('15. Chunked .torrent Take: added to Torrents', takenTorrentSeen?.verdict.kind === 'taken' && Boolean(takenTorrent))

    // 16. Native .torrent 410 Adopt
    await click(`${testServer.base}/file/once.torrent?once=torrent-once`)
    const adoptedTorrentSeen = await waitForSeen('once.torrent', (e) => e.verdict.kind === 'adopted', 25_000)
    const adoptedTorrent = await waitForTorrent((t) => t.name === 'Adopted OneTime Torrent')
    // Its file goes to the Recycle Bin after a short delay.
    const adoptedTorrentGone = await browserFile('once.torrent', false)
    check(
      '16. .torrent 410 Adopt: added to Torrents, file deleted from disk',
      adoptedTorrentSeen?.verdict.kind === 'adopted' && Boolean(adoptedTorrent) && adoptedTorrentGone,
    )

    check('16b. An adopted .torrent is erased from the browser list', !(await browserList()).includes('once.torrent'))

    // 18. magnet: click (page.js) + 302 Location: magnet redirect
    await go(`${testServer.base}/page/magnet.html`)
    await pause(600)
    await remote.send('WebDriver:ExecuteScript', { script: 'document.getElementById("mag").click()', args: [] })
    const clickedMagnet = await waitForTorrent((t) => t.name === 'Clicked Magnet')
    check('18a. page.js magnet click intercepted straight into Torrents', Boolean(clickedMagnet))

    await click(`${testServer.base}/redirect/magnet`)
    const redirectMagnet = await waitForTorrent((t) => t.name === 'Redirect Magnet')
    check('18b. 302 Location: magnet redirect intercepted into Torrents', Boolean(redirectMagnet))

    // 20b. Enable Small Browser Downloads starter rule: adopts < 5 MB file, still takes .torrent!
    const withStarterOn = initialRules.map((r) => (r.id === 'browser-small-files' ? { ...r, enabled: true } : r))
    await invoke('save_folder_rules', { rules: withStarterOn })
    await go(`${testServer.base}/page/plain.html`)
    await pause(400)
    await click(`${testServer.base}/file/small-rule.bin`)
    const smallRuleSeen = await waitForSeen('small-rule.bin', (e) => e.verdict.kind === 'adopted', 20_000)
    check(
      '20b. Enabled Small Browser Downloads rule adopts < 5 MB file',
      smallRuleSeen?.verdict.kind === 'adopted' && !fs.existsSync(path.join(browserDownloads, 'small-rule.bin')),
      JSON.stringify(smallRuleSeen),
    )

    await click(`${testServer.base}/file/small.torrent`)
    const smallRuleTorrent = await waitForTorrent((t) => t.name === 'Small Rule Bypass Torrent')
    check('20c. Enabled Small Browser Downloads rule still takes .torrent to Torrents', Boolean(smallRuleTorrent))

    // 21. Page + Source=Browser Leave to Browser rule over global Take=true
    const leaveRule = {
      id: '',
      name: 'Leave Test Page',
      enabled: true,
      manual: false,
      conditions: [
        { field: 'source', operator: 'is', value: 'browser', caseSensitive: false, join: 'all' },
        { field: 'page', operator: 'contains', value: '/page/leave-by-rule.html', caseSensitive: false, join: 'all' },
      ],
      folder: '',
      fileName: '',
      missingValues: 'standIn',
      presetId: null,
      downloadRightAway: null,
      unpack: null,
      takeBrowser: false,
    }
    await invoke('save_folder_rules', { rules: [...initialRules, leaveRule] })
    await go(`${testServer.base}/page/leave-by-rule.html`)
    await pause(400)
    await click(`${testServer.base}/file/leave-me.bin`)
    const leaveRuleSeen = await waitForSeen('leave-me.bin', (e) => e.verdict.kind === 'left', 20_000)
    check(
      '21. Leave to Browser rule (Source=Browser + Page) overrides global Take=true',
      leaveRuleSeen?.verdict.kind === 'left' &&
        leaveRuleSeen?.verdict.reason?.kind === 'rule' &&
        (await browserFile('leave-me.bin')),
      JSON.stringify(leaveRuleSeen),
    )

    // 22. Take rule overrides global Take=false (hold=true)
    await chooseTake('Leave')
    await pause(400)
    const takeRule = {
      ...leaveRule,
      name: 'Take Test Page',
      conditions: [{ field: 'page', operator: 'contains', value: '/page/take-by-rule.html', caseSensitive: false, join: 'all' }],
      takeBrowser: true,
    }
    await invoke('save_folder_rules', { rules: [...initialRules, takeRule] })
    await pause(400)
    await go(`${testServer.base}/page/take-by-rule.html`)
    await pause(400)
    await click(`${testServer.base}/file/rule-take.bin`)
    const ruleTakeSeen = await waitForSeen('rule-take.bin', (e) => e.verdict.kind === 'taken', 25_000)
    const ruleTakeItem = await waitForQueue('rule-take.bin', (i) => i.state === 'done', 25_000)
    check(
      '22a. Take rule overrides global Take=false (hold=true)',
      ruleTakeSeen?.verdict.kind === 'taken' && ruleTakeItem?.state === 'done' && !fs.existsSync(path.join(browserDownloads, 'rule-take.bin')),
    )

    await go(`${testServer.base}/page/plain.html`)
    await pause(400)
    await click(`${testServer.base}/file/look-still.bin`)
    const lookStillSeen = await waitForSeen('look-still.bin', (e) => e.verdict.kind === 'wouldTake', 20_000)
    check('22b. Non-matching page stays Look mode while global Take=false', lookStillSeen?.verdict.kind === 'wouldTake' && (await browserFile('look-still.bin')))

    // Restore default rules & flip Take back ON
    await invoke('save_folder_rules', { rules: initialRules })
    await chooseTake('Take')
    await pause(400)

    // 23. Downloaded Before duplicate detection + Resume All skip + Shift+Alt+click + Alt+click
    await go(`${testServer.base}/page/plain.html`)
    await pause(400)
    await click(`${testServer.base}/file/take-plain.bin`)
    const dupSeen = await waitForSeen('take-plain.bin', (e) => e.verdict.kind === 'duplicate', 25_000)
    const pendingDuplicates = async () => (await invoke('pending_links')).filter((link) => link.link.includes('/file/take-plain.bin'))
    let duplicates = []
    for (const until = Date.now() + 25_000; Date.now() < until && duplicates.length === 0; await pause(300)) {
      duplicates = await pendingDuplicates()
    }
    const plainInQueue = async () => (await queueItems()).filter((i) => i.video.title.includes('take-plain.bin')).length
    const queuedBefore = await plainInQueue()
    check(
      '23a. Downloaded Before: a second download waits in Pending & Seen=duplicate',
      dupSeen?.verdict.kind === 'duplicate' && duplicates.length === 1 && duplicates[0].state === 'ready',
      JSON.stringify({ seen: dupSeen?.verdict, pending: duplicates.map((link) => link.state) }),
    )

    await invoke('resume_all_downloads')
    await pause(800)
    check(
      '23b. Resume All leaves the duplicate in Pending',
      (await pendingDuplicates()).length === 1 && (await plainInQueue()) === queuedBefore,
    )

    if (screenshotsDir) {
      await cdpEvaluate(`(() => { const tab = [...document.querySelectorAll('header button')].find((b) => b.textContent.trim().startsWith('Pending')); tab?.click(); })()`)
      await pause(500)
      await snap('pending-duplicate')
      await cdpEvaluate(`(() => { const tab = [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Rules'); tab?.click(); })()`)
      await pause(500)
      await snap('rules')
      await cdpEvaluate(`(() => { const tab = [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Settings'); tab?.click(); })()`)
      await pause(400)
    }

    // Shift+Alt+click skips duplicate check and downloads directly
    await remote.send('WebDriver:ExecuteScript', {
      script: `
        const a = document.createElement('a');
        a.id = 'shift-alt-dl';
        a.href = arguments[0];
        a.textContent = 'ShiftAlt';
        document.body.append(a);
        const rect = a.getBoundingClientRect();
        a.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, button: 0, altKey: true, shiftKey: true, clientX: rect.left + 2, clientY: rect.top + 2 }));
        a.click();
      `,
      args: [`${testServer.base}/file/take-plain.bin`],
    })
    const takenAfterShiftAlt = await waitForSeen(
      'take-plain.bin',
      (e) => e.id !== dupSeen?.id && e.verdict.kind === 'taken',
      25_000,
    )
    check(
      '23d. Shift+Alt+click bypasses duplicate check -> Seen=taken',
      takenAfterShiftAlt?.verdict.kind === 'taken',
      JSON.stringify(takenAfterShiftAlt?.verdict),
    )

    // Alt+click leaves download to browser & records Left(bypassed)
    await remote.send('WebDriver:ExecuteScript', {
      script: `
        const a = document.createElement('a');
        a.id = 'alt-dl';
        a.href = arguments[0];
        a.textContent = 'AltBypass';
        document.body.append(a);
        const rect = a.getBoundingClientRect();
        a.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, button: 0, altKey: true, shiftKey: false, clientX: rect.left + 2, clientY: rect.top + 2 }));
        a.click();
      `,
      args: [`${testServer.base}/file/alt-bypass.bin`],
    })
    const altSeen = await waitForSeen('alt-bypass.bin', (e) => e.verdict.kind === 'left', 20_000)
    check(
      '23e. Alt+click leaves download to browser -> Seen=Left(bypassed)',
      altSeen?.verdict.kind === 'left' && altSeen?.verdict.reason?.kind === 'bypassed' && (await browserFile('alt-bypass.bin')),
      JSON.stringify(altSeen),
    )

    // 24. Send This Page popup action + Clear Seen
    if (extUuidValue) {
      await go(`moz-extension://${extUuidValue}/popup.html`)
      await pause(500)
      const sendReply = await remote.send('WebDriver:ExecuteAsyncScript', {
        script: `
          const [targetUrl, done] = arguments;
          (async () => {
            const tab = await browser.tabs.create({ url: targetUrl, active: true });
            await new Promise((r) => setTimeout(r, 400));
            const reply = await browser.runtime.sendMessage({ type: 'sendPage' });
            await browser.tabs.remove(tab.id).catch(() => {});
            done(reply);
          })().catch((e) => done({ ok: false, error: String(e) }));
        `,
        args: [`${testServer.base}/page/send-me.html`],
      })
      const sendRes = sendReply?.value ?? sendReply
      const sentSeen = await waitForSeen('send-me.html', (e) => e.verdict.kind === 'sent', 10_000)
      check(
        '24a. Popup Send This Page reached native sendLink handler',
        sendRes?.ok === true && sendRes?.outcome === 'pending' && Boolean(sentSeen),
        JSON.stringify({ sendRes, sentSeen }),
      )
      const listed = await invoke('look_for_page_files', { link: `${testServer.base}/page/send-me.html` }).catch((e) => String(e))
      check(
        '24a-2. The sent page brought its files, as the browser showed them',
        listed?.fromBrowser === true && listed.items.map((item) => item.name).join() === 'listed.zip,late.7z',
        JSON.stringify(listed),
      )
    } else {
      check('24a. Popup UUID lookup', false, 'extension UUID not found')
    }

    await cdpEvaluate(`(() => { const tab = [...document.querySelectorAll('header button')].find((b) => b.textContent.trim() === 'Settings'); tab?.click(); })()`)
    await pause(300)
    await cdpEvaluate(`(() => { document.getElementById('settings-browser')?.scrollIntoView({ behavior: 'instant', block: 'start' }); })()`)
    await pause(300)
    await snap('settings-browser')

    await invoke('clear_browser_seen')
    await pause(300)
    check('24b. Clear Seen empties browser_seen', (await seen()).length === 0)

    // 25. Live OtherCopy detection + Repair Connection
    writeRegistryDefault(registryKey, 'C:\\OtherCopy\\other.json')
    const otherStatus = await status()
    check('25a. Live status detects OtherCopy when registry changed', otherStatus.helper.kind === 'otherCopy' && otherStatus.helper.path === 'C:\\OtherCopy\\other.json', JSON.stringify(otherStatus.helper))
    const repaired = await invoke('repair_browser_connection')
    check('25b. Repair Connection restores Registered & updates registry', repaired.helper.kind === 'registered' && readRegistryDefault(registryKey)?.endsWith(`${host}.json`), JSON.stringify(repaired.helper))

    // 26. Pasted direct HTTP file link from unknown host
    const directPreview = await invoke(
      'fetch_preview',
      {
        link: `${testServer.base}/file/pasted-direct.zip`,
        // A channel nothing listens to: the test doesn't follow the progress.
        onProgress: '__CHANNEL__:0',
      },
      60_000,
    )
    let directDone = false
    let directDetail = JSON.stringify({ kind: directPreview?.kind, direct: directPreview?.video?.direct })
    if (directPreview?.kind === 'video' && directPreview.video?.direct?.fromBrowser === false) {
      const queuedDirect = await invoke('add_post_to_queue', {
        video: directPreview.video,
        options: { folder: null, ruleId: null, password: null },
      })
      const directItem = await waitForQueue(
        'pasted-direct.zip',
        (i) => i.id === queuedDirect.id && (i.state === 'done' || i.state === 'failed'),
        25_000,
      )
      const folderPath = directItem?.folder ?? routedDownloads
      const filesInFolder = fs.existsSync(folderPath) ? fs.readdirSync(folderPath) : null
      directDone = directItem?.state === 'done' && fs.existsSync(path.join(routedDownloads, 'pasted.txt'))
      directDetail = JSON.stringify({ state: directItem?.state, error: directItem?.error, folder: directItem?.folder, filesInFolder })
    }
    check('26. Pasted direct HTTP file link from unknown host previews & downloads', directDone, directDetail)

    // 27. Page Restyling, turned on in the extension's options, marks what this copy of Tsundoku knows
    if (extUuidValue) {
      await go(`moz-extension://${extUuidValue}/options.html`)
      await pause(600)
      const optionsMarked = await remote.send('WebDriver:ExecuteAsyncScript', {
        script: `
          const done = arguments[arguments.length - 1];
          (async () => {
            document.getElementById('restyle-enabled').click();
            document.querySelector('input[name="restyleImages"][value="outline"]').click();
            await new Promise((resolve) => setTimeout(resolve, 300));
            document.querySelector('input[name="restyleLinks"][value="tint"]').click();
            await new Promise((resolve) => setTimeout(resolve, 500));
            done(await browser.storage.local.get(['restyleEnabled', 'restyleImages', 'restyleImagesBadge', 'restyleLinks', 'restyleLinksBadge']));
          })().catch((error) => done(String(error)));
        `,
        args: [],
      })
      check(
        '27a. The options page saves the styles of images and links',
        JSON.stringify(Object.entries(optionsMarked?.value ?? {}).sort()) ===
          JSON.stringify(Object.entries({ restyleEnabled: true, restyleImages: 'outline', restyleImagesBadge: true, restyleLinks: 'tint', restyleLinksBadge: true }).sort()),
        JSON.stringify(optionsMarked?.value),
      )
      // In a tab of its own: Zen hides the empty one it starts with from extensions, so its marks would never change.
      const opened = await remote.send('WebDriver:NewWindow', { type: 'tab', focus: true })
      await remote.send('WebDriver:SwitchToWindow', { handle: opened.handle ?? opened.value?.handle, focus: true })
      await go(`${testServer.base}/page/marks.html`)
      // The marks are in a closed shadow root, which only the browser's own code opens.
      const marksOnPage = async () => {
        const read = await remote.send('WebDriver:ExecuteScript', {
          sandbox: 'system',
          script: `
            const host = document.querySelector('[data-tsundoku-restyle-overlay-host]');
            const items = host ? [...host.openOrClosedShadowRoot.querySelectorAll('.item[data-visible="1"]')] : [];
            const beside = (el) => items.some((item) => item.dataset.kind === 'link' && Math.abs(item.getBoundingClientRect().right - el.getBoundingClientRect().right) < 8);
            const image = document.querySelector('#pic img').getBoundingClientRect();
            const mark = items.find((item) => item.dataset.kind === 'media');
            return {
              items: items.map((item) => [item.dataset.kind, item.dataset.status, item.dataset.highlight].join(' ')),
              link: beside(document.getElementById('done')),
              around: Boolean(mark) && Math.abs(mark.getBoundingClientRect().left - image.left) < 1 && Math.abs(mark.getBoundingClientRect().bottom - image.bottom) < 1,
              none: document.getElementById('none').hasAttribute('data-tsundoku-status'),
              title: document.getElementById('title').hasAttribute('data-tsundoku-status'),
              states: Object.fromEntries(['done', 'waiting', 'unread', 'slow', 'post'].map((id) => [id, document.getElementById(id).getAttribute('data-tsundoku-state')])),
              following: items.some((item) => item.dataset.state === 'following') ? document.getElementById('artist').title : null,
              count: items.find((item) => item.dataset.state === 'partly')?.querySelector('.badge').textContent ?? null,
              ring: Number.parseFloat(items.find((item) => item.dataset.state === 'downloading')?.querySelector('.ring')?.getAttribute('stroke-dasharray') ?? 'NaN'),
              tint: getComputedStyle(document.getElementById('done')).backgroundImage,
            };
          `,
          args: [],
        })
        return read.value
      }
      let marks = null
      for (const until = Date.now() + 15_000; Date.now() < until && (marks?.items.length ?? 0) < 4; await pause(300)) marks = await marksOnPage()
      check(
        "27b. A downloaded file has its link and its picture marked, not the title beside the picture, nor another file's link",
        marks?.items.sort().join() === 'link downloaded tint,link queued tint,link queued tint,media downloaded outline' && marks.link && marks.around && !marks.none && !marks.title && marks.tint.includes('gradient'),
        JSON.stringify(marks),
      )

      // 27c. The states, as a download goes on
      const waitForMarks = async (holds) => {
        let read = null
        for (const until = Date.now() + 15_000; Date.now() < until; await pause(250)) {
          read = await marksOnPage()
          if (holds(read)) return read
        }
        return read
      }
      check(
        "27c. A link in Pending is pending, and one that couldn't be read needs you",
        marks?.states.waiting === 'pending' && marks.states.unread === 'needs-you',
        JSON.stringify(marks?.states),
      )
      await remote.send('WebDriver:ExecuteScript', { script: `document.getElementById('slow').click()`, args: [] })
      const started = await waitForMarks((read) => read.states.slow === 'downloading' && read.ring > 1)
      const further = await waitForMarks((read) => read.ring > started.ring + 4)
      check(
        '27d. A running download fills its ring on the page',
        started?.states.slow === 'downloading' && further?.ring > started.ring + 4,
        JSON.stringify([
          started?.states,
          started?.ring,
          further?.ring,
          (await seen()).find((entry) => entry.name === 'marks-slow.bin'),
          (await queueItems()).filter((item) => item.video.title === 'marks-slow.bin').map((item) => [item.state, item.progress, item.direct?.downloadUrl]),
        ]),
      )
      const slowItem = (await queueItems()).find((item) => item.video.title === 'marks-slow.bin')
      if (slowItem) await invoke('stop_download', { id: slowItem.id })
      const paused = await waitForMarks((read) => read.states.slow === 'needs-you')
      check('27e. Paused, it needs you', paused?.states.slow === 'needs-you', JSON.stringify(paused?.states))

      // 27f. A post in part. Only a site makes one, so its downloads are put in this copy's History by hand.
      const { DatabaseSync } = await import('node:sqlite')
      const recordImages = (download, numbers) => {
        const database = new DatabaseSync(path.join(dataFolder, 'tsundoku.db'))
        try {
          database.exec('PRAGMA busy_timeout = 5000')
          database
            .prepare(
              `INSERT OR IGNORE INTO videos (id, site, site_name, video_id, url, title, first_downloaded_at, post_images, post_videos)
              VALUES (900, 'pixiv', 'Pixiv', '424242', 'https://www.pixiv.net/artworks/424242', 'A Post', 1, 12, 0)`,
            )
            .run()
          database.prepare("INSERT INTO downloads (id, video, preset, file_path, downloaded_at) VALUES (?, 900, '', 'a.jpg', 1)").run(download)
          const file = database.prepare('INSERT INTO download_files (download, position, file_path, post_number) VALUES (?, ?, ?, ?)')
          numbers.forEach((number, at) => file.run(download, at, `${number}.jpg`, number))
        } finally {
          database.close()
        }
      }
      recordImages(900, [1, 2, 5])
      await go(`${testServer.base}/page/marks.html`)
      const partly = await waitForMarks((read) => read.count !== null)
      check('27f. A post in part shows how many of its images were taken', partly?.states.post === 'partly' && partly.count === '3 / 12', JSON.stringify([partly?.states, partly?.count]))
      recordImages(901, [3, 4, 5, 6, 7, 8, 9, 10, 11, 12])
      await go(`${testServer.base}/page/marks.html`)
      const whole = await waitForMarks((read) => read.states.post !== null)
      check('27g. Once a second download took the rest, it has the green check', whole?.states.post === 'downloaded' && whole.count === null, JSON.stringify([whole?.states, whole?.count]))

      // 28. The menu of a badge, opened with a real click, and what it does in the app
      const clickAt = async ({ x, y }) => {
        const actions = [{ type: 'pointerMove', x: Math.round(x), y: Math.round(y) }, { type: 'pointerDown', button: 0 }, { type: 'pointerUp', button: 0 }]
        await remote.send('WebDriver:PerformActions', { actions: [{ type: 'pointer', id: 'mouse', parameters: { pointerType: 'mouse' }, actions }] })
        await remote.send('WebDriver:ReleaseActions')
      }
      const inLayer = async (script, args = []) =>
        (
          await remote.send('WebDriver:ExecuteScript', {
            sandbox: 'system',
            script: `
              const layer = document.querySelector('[data-tsundoku-restyle-overlay-host]')?.openOrClosedShadowRoot;
              const middle = (el) => { const rect = el.getBoundingClientRect(); return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 } };
              ${script}`,
            args,
          })
        ).value
      const openMenuOf = async (id) => {
        const spot = await inLayer(
          `const link = document.getElementById(arguments[0]);
          link.scrollIntoView({ block: 'center' });
          const rect = link.getBoundingClientRect();
          const badge = [...layer.querySelectorAll('.item[data-kind="link"][data-visible="1"]')].find((item) => { const own = item.getBoundingClientRect(); return own.top < rect.bottom && own.bottom > rect.top && Math.abs(own.right - rect.right) < 12 });
          return badge ? middle(badge) : null`,
          [id],
        )
        if (spot) await clickAt(spot)
        let entries = []
        for (const until = Date.now() + 5_000; Date.now() < until && entries.length === 0; await pause(150)) {
          entries = await inLayer(`return [...(layer?.querySelectorAll('.menu-item') ?? [])].map((item) => ({ says: item.textContent, ...middle(item) }))`)
        }
        return entries
      }
      const pick = async (entries, says) => {
        const entry = entries.find((candidate) => candidate.says === says)
        if (entry) await clickAt(entry)
        return Boolean(entry)
      }
      const inApp = async (expression, holds) => {
        let value = null
        for (const until = Date.now() + 10_000; Date.now() < until; await pause(250)) {
          value = await cdpEvaluate(expression)
          if (holds(value)) break
        }
        return value
      }
      await pause(500)
      const offered = await openMenuOf('done')
      check(
        "28a. A click on a downloaded file's badge offers its folder, the app and another download",
        offered.map((entry) => entry.says).join() === 'Show in Folder,Open in Tsundoku,Download Again',
        JSON.stringify(offered),
      )
      await pick(offered, 'Open in Tsundoku')
      const searched = await inApp(`document.querySelector('main input[type="search"]')?.value ?? null`, (value) => value === 'pasted-direct.zip')
      const rows = await inApp(`document.querySelector('main')?.innerText ?? ''`, (value) => value.includes('pasted-direct'))
      check('28b. Open in Tsundoku shows it in the history', searched === 'pasted-direct.zip' && rows.includes('pasted-direct'), JSON.stringify([searched, rows.slice(0, 300)]))
      await pick(await openMenuOf('done'), 'Download Again')
      const previewed = await inApp(
        `[...document.querySelectorAll('button')].some((button) => button.textContent.trim() === 'Download Again') && document.body.innerText.includes('pasted-direct')`,
        (value) => value === true,
      )
      check("28c. Download Again opens its preview in the app, as History's own does", previewed === true, String(previewed))
      const pausedMenu = await openMenuOf('slow')
      await pick(pausedMenu, 'Resume')
      const resumed = await waitForMarks((read) => read.states.slow === 'downloading')
      check(
        "28d. A paused download's badge resumes it",
        pausedMenu.map((entry) => entry.says).join() === 'Open in Tsundoku,Resume' && resumed?.states.slow === 'downloading',
        JSON.stringify([pausedMenu.map((entry) => entry.says), resumed?.states.slow]),
      )

      // 27h. A creator followed, then unfollowed, while the page is open
      const added = await invoke('add_watched_source', {
        source: {
          url: 'https://www.pixiv.net/users/11/artworks',
          kind: 'account',
          name: 'An Artist',
          customName: null,
          siteName: 'pixiv.net',
          thumbnailUrl: null,
          items: [],
          first: { kind: 'fromNow' },
          folder: null,
          presetId: null,
          cookieSource: null,
          resolvedCookies: null,
        },
      })
      const following = await waitForMarks((read) => read.following !== null)
      const sources = await invoke('watched_sources')
      await invoke('remove_watched_source', { id: sources[0]?.id })
      const unfollowed = await waitForMarks((read) => read.following === null)
      check(
        '27h. A creator followed in Feeds is marked on the page, until unfollowed',
        following?.following === 'Following in Tsundoku' && unfollowed?.following === null,
        JSON.stringify([added, following?.following, unfollowed?.following]),
      )
    }

    // 19. Check zero .torrent entries leaked into History
    const histAfter = await historyPage()
    const histTitles = histAfter.videos.map((x) => x.title)
    check(
      '19. Torrents stay out of History; regular taken downloads recorded',
      !histTitles.includes('download.php') && !histTitles.includes('once.torrent') && histTitles.includes('take-plain.bin'),
      JSON.stringify(histTitles.slice(0, 10)),
    )
  } finally {
    await remote.send('Marionette:Quit', { flags: ['eForceQuit'] }, 10_000).catch(() => {})
    remote.close()
    for (let waited = 0; zen.exitCode === null && waited < 5000; waited += 250) await pause(250)
    if (zen.exitCode === null) killPidTree(zen.pid)
    spawnedZenPid = null
    await new Promise((resolve) => {
      testServer.server.closeAllConnections()
      testServer.server.close(resolve)
    })
  }

  stopApp()

  // 13. Privacy audit on debug logs + download logs
  const debugDir = path.join(dataFolder, 'logs', 'debug')
  const debugText = fs.existsSync(debugDir)
    ? fs.readdirSync(debugDir).map((f) => fs.readFileSync(path.join(debugDir, f), 'utf8')).join('\n')
    : ''
  const dlLogsDir = path.join(dataFolder, 'logs', 'downloads')
  const dlText = fs.existsSync(dlLogsDir)
    ? fs.readdirSync(dlLogsDir).map((f) => fs.readFileSync(path.join(dlLogsDir, f), 'utf8')).join('\n')
    : ''
  const allLogs = debugText + '\n' + dlText
  for (const secret of ['s3cr3t-session', 'initial-secret', 'fresh-rotated', 'only-once', 'torrent-once', 'passkey-secret', 'expect=']) {
    check(`13. Privacy: logs never contain ${secret}`, !allLogs.includes(secret))
  }
  } finally {
    cleanupAll()
  }

  const failed = results.filter((r) => !r.ok)
  say(`\n${results.length - failed.length} of ${results.length} passed.`)
  process.exitCode = failed.length ? 1 : 0
}

main().catch((error) => {
  console.error(error)
  killPidTree(spawnedZenPid)
  stopApp()
  deleteRegistryKey(registryKey)
  deleteRegistryKey(aumidRegistryKey)
  process.exitCode = 2
})
