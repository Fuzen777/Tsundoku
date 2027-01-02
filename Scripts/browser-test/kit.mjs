// What the browser hand-over's end-to-end tests share, whichever browser they run (`run.mjs` with Zen, `chromium.mjs` with
// a Chromium-based one): the debug test copy with a data folder of its own, a site to download from, and what they ask
// the app.

import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import http from 'node:http'
import crypto from 'node:crypto'
import { spawn, spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { freePort } from './marionette.mjs'

const here = path.dirname(fileURLToPath(import.meta.url))
export const repoRoot = path.resolve(here, '..', '..')

export function flag(name) {
  const index = process.argv.indexOf(name)
  return index >= 0 ? (process.argv[index + 1] ?? null) : null
}
export const hasFlag = (name) => process.argv.includes(name)

export function firstExisting(paths) {
  return paths.find((candidate) => candidate && fs.existsSync(candidate)) ?? null
}

export const exe =
  flag('--exe') ??
  firstExisting([
    'D:\\Dev\\tsundoku\\arrange-test\\Tsundoku-arrange.exe',
    'D:\\Dev\\tsundoku\\target\\debug\\tsundoku.exe',
    path.join(repoRoot, 'tsundoku', 'target', 'debug', 'tsundoku.exe'),
  ])
if (!exe || !fs.existsSync(exe)) {
  throw new Error('Could not find Tsundoku debug test exe. Pass --exe <path> or build it first.')
}
export const exeName = path.basename(exe)

const manifestPath = path.join(repoRoot, 'tsundoku', 'browser-extension', 'manifest.json')
export const expectedExtensionVersion = JSON.parse(fs.readFileSync(manifestPath, 'utf8')).version
export const screenshotsDir = flag('--screenshots')
export const keepFiles = hasFlag('--keep')
/** Keeps the toolbar icon's pictures (by size, as PNG data addresses) beside the screenshots. */
export function snapIcons(browser, icons) {
  if (!screenshotsDir) return
  fs.mkdirSync(screenshotsDir, { recursive: true })
  for (const [size, url] of Object.entries(icons ?? {})) {
    if (!url.startsWith('data:image/png')) continue
    fs.writeFileSync(path.join(screenshotsDir, `toolbar-icon-${browser}-${size}.png`), Buffer.from(url.split(',')[1], 'base64'))
  }
}
/** The title of a file host's page past its check, as Buzzheavier's own are: the file's name alone. */
export const FILE_PAGE_TITLE = 'garden-sampler.meadows.demo.evergreen.iso'
/** The path of the file page given with --file-page, which the test server answers as it does its own. */
const FILE_PAGE = flag('--file-page') ? new URL(flag('--file-page')).pathname : null
export const workRoot = flag('--dir') ?? fs.mkdtempSync(path.join(os.tmpdir(), 'tsundoku-browser-test-'))
export const dataFolder = path.join(workRoot, 'data')
export const extensionFolder = path.join(dataFolder, 'browser-extension')
export const tsundokuDownloads = path.join(workRoot, 'tsundoku-downloads')
export const runFolder = path.join(workRoot, 'run')
export const browserDownloads = path.join(runFolder, 'browser-downloads')
export const pickedDownloads = path.join(runFolder, 'picked')
/** A debug build adds `.dev` to its identifier (Tsundoku Dev), and so to its helper's name. */
export const host = 'io.github.fuzen777.tsundoku.browsertest.dev'
/** Where Firefox-based browsers find its helper, and where Chromium-based ones do. */
export const registryKey = `HKCU\\Software\\Mozilla\\NativeMessagingHosts\\${host}`
const chromiumRegistryKey = `HKCU\\Software\\Google\\Chrome\\NativeMessagingHosts\\${host}`
const aumidRegistryKey = `HKCU\\Software\\Classes\\AppUserModelId\\${host}`
export const results = []

export const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
export function say(text) {
  console.log(text)
}
export function check(name, ok, detail = '') {
  results.push({ name, ok, detail })
  say(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? `  (${detail})` : ''}`)
}
export function sha256(bytes) {
  return crypto.createHash('sha256').update(bytes).digest('hex')
}
export function fileBytes(name, size) {
  const chunks = []
  let made = 0
  for (let counter = 0; made < size; counter += 1) {
    const block = crypto.createHash('sha256').update(`${name}:${counter}`).digest()
    chunks.push(block)
    made += block.length
  }
  return Buffer.concat(chunks).subarray(0, size)
}

export function makeStoreZip(entryName, content) {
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

/** A second of video, made with the test copy's own FFmpeg. */
function makeVideo() {
  const file = path.join(runFolder, 'members.mp4')
  const ffmpeg = fs.globSync('tools/**/ffmpeg.exe', { cwd: dataFolder })[0]
  if (!ffmpeg) return Buffer.alloc(0)
  fs.mkdirSync(runFolder, { recursive: true })
  spawnSync(path.join(dataFolder, ffmpeg), ['-y', '-f', 'lavfi', '-i', 'color=c=blue:s=320x240:d=1', '-pix_fmt', 'yuv420p', file], { timeout: 30_000 })
  return fs.existsSync(file) ? fs.readFileSync(file) : Buffer.alloc(0)
}

/** Runs a Windows command, again when it freezes: a stalling PC sometimes leaves one hanging before it starts. */
export function runCommand(command, args) {
  let ran = null
  for (let attempt = 0; attempt < 4; attempt += 1) {
    ran = spawnSync(command, args, { encoding: 'utf8', timeout: 8_000 })
    if (ran.error?.code !== 'ETIMEDOUT') break
  }
  return ran
}

// Data & registry setup ------------------------------------------------------------------------------------------------

export function readRegistryDefault(key) {
  const queried = runCommand('reg', ['query', key, '/ve'])
  if (queried.status !== 0) return null
  const match = /\(Default\)\s+REG_SZ\s+(.*)$/m.exec(queried.stdout)
  return match ? match[1].trim() : null
}

export function writeRegistryDefault(key, value) {
  runCommand('reg', ['add', key, '/ve', '/t', 'REG_SZ', '/d', value, '/f'])
}

function deleteRegistryKey(key) {
  runCommand('reg', ['delete', key, '/f'])
}

/** Deletes what the test copy writes to the registry. */
export function clearRegistry() {
  for (const key of [registryKey, chromiumRegistryKey, aumidRegistryKey]) deleteRegistryKey(key)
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

export function killPidTree(pid) {
  if (pid) runCommand('taskkill', ['/PID', String(pid), '/T', '/F'])
}

function appPids() {
  const listed = runCommand('tasklist', ['/FI', `IMAGENAME eq ${exeName}`, '/FO', 'CSV', '/NH'])
  return listed.stdout
    .split(/\r?\n/)
    .filter((line) => line.startsWith(`"${exeName}"`))
    .map((line) => Number(line.split('","')[1]))
}

export function stopApp() {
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

export async function withCdp(devtools, fn, waitMs = 30_000) {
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

export function startTestServer() {
  const requests = []
  const usedOnce = new Set()
  const tinyHits = { count: 0 }
  const waitCookieHits = { browserOrProbe: 0 }
  const zipPayload = makeStoreZip('hello-from-zip.txt', 'zipped-take-payload-ok')
  const chunkedTorrent = makeTorrentFile('Tracker Chunked Release', 'chunked-torrent-payload', 'http://127.0.0.1:9/announce')
  const adoptedTorrent = makeTorrentFile('Adopted OneTime Torrent', 'adopted-torrent-payload', 'http://127.0.0.1:9/announce')
  const pickedTorrent = makeTorrentFile('Picked Manual Torrent', 'picked-torrent-payload', 'http://127.0.0.1:9/announce')
  const tinyRuleTorrent = makeTorrentFile('Small Rule Bypass Torrent', 'small-rule-torrent', 'http://127.0.0.1:9/announce')

  const memberVideo = makeVideo()
  const files = {
    'plain.bin': fileBytes('plain.bin', 128 * 1024),
    'take-plain.bin': fileBytes('take-plain.bin', 256 * 1024),
    'nameless.exe': fileBytes('nameless.exe', 16 * 1024),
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
    'icon-slow.bin': fileBytes('icon-slow.bin', 1024 * 1024),
    'marks-waiting.zip': makeStoreZip('marks-waiting.txt', 'marks-waiting-ok'),
    'marks-taken.zip': makeStoreZip('marks-taken.txt', 'marks-taken-ok'),
    'marks-moved.bin': fileBytes('marks-moved.bin', 24 * 1024),
    'marks-front.bin': fileBytes('marks-front.bin', 24 * 1024),
    'wait-cookie.bin': fileBytes('wait-cookie.bin', 64 * 1024),
    'small-rule.bin': fileBytes('small-rule.bin', 32 * 1024),
    'tab0start0file.bin': fileBytes('tab0start0file.bin', 48 * 1024),
    'tab0click0file.bin': fileBytes('tab0click0file.bin', 48 * 1024),
    'host-page.bin': fileBytes('host-page.bin', 48 * 1024),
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
        // With `keep`, it's still there once the browser was closed and opened again.
        const age = url.searchParams.has('keep') ? '; Max-Age=86400' : ''
        res.setHeader('Set-Cookie', `session=${value}; Path=/; HttpOnly${age}`)
        return sendHtml(res, 200, `<p>Cookie=${value}</p>`)
      }
      case '/page/marks.html':
        return sendHtml(res, 200, `<p style="width:400px">Before <a id="done" href="/file/pasted-direct.zip">a file I have</a> and after.
          <a id="none" href="/file/never-seen.bin">One I don't</a></p>
          <div><a id="pic" href="/file/pasted-direct.zip"><img src="/page/pic.svg" width="160" height="120" alt=""></a>
          <a id="title" href="/file/pasted-direct.zip?from=title">Its title</a></div>
          <p><a id="waiting" href="/file/marks-waiting.zip">One waiting in Pending</a></p>
          <p><a id="unread" href="/page/send-me.html">A page that couldn't be read</a></p>
          <p><a id="slow" href="/file/marks-slow.bin">A slow one</a></p>
          <p><a id="post" href="https://www.pixiv.net/en/artworks/424242">A post of 12 images</a></p>
          <p><a id="artist" href="https://www.pixiv.net/en/users/11">An artist</a></p>`)
      case '/':
        return sendHtml(res, 200, '<p>The front page.</p>')
      // Links to files the browser hands over: one with a private query, one that redirects to another address, two that
      // only differ by their query, and links to this page and to the front page, which files came from too.
      case '/page/files.html':
        return sendHtml(res, 200, `<p><a id="taken" href="/file/marks-taken.zip?token=one">A file</a></p>
          <p><a id="moved" href="/redirect/marks?id=7">One that redirects</a></p>
          <p><a id="fifth" href="/attachment?id=5">Attachment 5</a></p>
          <p><a id="sixth" href="/attachment?id=6">Attachment 6</a></p>
          <p><a id="here" href="/page/files.html">This page</a></p>
          <p><a id="front" href="/">The front page</a></p>`)
      // A file host's page, which the test's browser opens under the host's own name: its check first, then the file's.
      case '/tab0named0file':
      case FILE_PAGE:
        return sendHtml(res, 200, `<script>document.title = 'Just a moment...'; setTimeout(() => { document.title = '${FILE_PAGE_TITLE}' }, 700)</script>`)
      // Another one, whose file the page gives.
      case '/tab0sent0file':
        return sendHtml(res, 200, `<script>document.title = 'host-page.bin'</script><a id="get" href="http://127.0.0.1:${server.address().port}/file/host-page.bin">Download</a>`)
      // Shaped as Buzzheavier's: its check first, then the file's page, whose button asks where the file is. The second
      // one's only answers to its button.
      case '/tab0start0file':
      case '/tab0click0file': {
        const id = url.pathname.slice(1)
        if (!requests.some((known) => known !== entry && known.path === url.pathname)) {
          return sendHtml(res, 403, `<script>document.title = 'Just a moment...'; setTimeout(() => location.reload(), 1500)</script>`)
        }
        return sendHtml(res, 200, `<script>document.title = '${id}.bin'</script>
          <a class="advert" href="/file/leave-me.bin">Download File</a>
          <a id="get" hx-get="/${id}/download?t=once">Download File <span>48KB</span></a>
          <a hx-get="/${id}/download?t=once&amp;alt=true">Slow? Try mirror 2</a>
          <script>document.getElementById('get').onclick = () => { location.href = 'http://127.0.0.1:${server.address().port}/file/${id}.bin' }</script>`)
      }
      case '/tab0start0file/download':
        res.writeHead(204, req.headers['hx-request'] === 'true' ? { 'HX-Redirect': `http://127.0.0.1:${server.address().port}/file/tab0start0file.bin` } : {})
        return res.end()
      case '/file/copied0key01/Copied.zip/file':
        return sendHtml(res, 200, `<script>document.title = 'Copied.zip'</script><a id="downloadButton" href="https://download1.mediafire.com/x/copied0key01/Copied.zip">Download</a>`)
      case '/redirect/marks':
        res.writeHead(302, { Location: '/file/marks-moved.bin?sig=marks-secret' })
        return res.end()
      case '/attachment': {
        const name = `attachment-${url.searchParams.get('id')}.bin`
        return sendAttachment(res, name, fileBytes(name, 24 * 1024))
      }
      case '/page/members.html':
      case '/page/members-too.html':
        if (cookies.get('session') !== 'members-secret') return sendHtml(res, 403, 'Members only')
        return sendHtml(res, 200, `<h1>For members</h1><video src="/video/${path.basename(url.pathname, '.html')}.mp4" controls></video>`)
      case '/page/members-feed.xml': {
        if (cookies.get('session') !== 'members-secret') return sendHtml(res, 403, 'Members only')
        const items = [1, 2].map((number) => `<item><title>Part ${number}</title><link>http://${req.headers.host}/page/members.html?part=${number}</link></item>`)
        res.writeHead(200, { 'content-type': 'application/rss+xml' })
        return res.end(`<?xml version="1.0"?><rss version="2.0"><channel><title>Members' Feed</title>${items.join('')}</channel></rss>`)
      }
      case '/video/members.mp4':
      case '/video/members-too.mp4':
        if (cookies.get('session') !== 'members-secret') return sendHtml(res, 403, 'Members only')
        res.writeHead(200, { 'content-type': 'video/mp4', 'content-length': memberVideo.length })
        return res.end(req.method === 'HEAD' ? undefined : memberVideo)
      case '/video/master.m3u8':
        res.writeHead(200, { 'content-type': 'application/vnd.apple.mpegurl' })
        return res.end(`#EXTM3U
#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360
low.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080
high.m3u8
`)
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
      // Its site sends an empty name, so the browser names it after its address.
      case '/file/nameless.exe':
        return sendAttachment(res, '', files['nameless.exe'], 'application/x-msdownload')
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
      case '/file/icon-slow.bin':
        return sendSlowFile(res, files['icon-slow.bin'], { name: 'icon-slow.bin', chunkDelayMs: 400, chunkSize: 64 * 1024 })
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
      case '/file/marks-waiting.zip':
      case '/file/marks-taken.zip':
      case '/file/marks-moved.bin':
      case '/file/marks-front.bin':
      case '/file/take-plain.bin':
      case '/file/small-rule.bin':
      case '/file/leave-me.bin':
      case '/file/rule-take.bin':
      case '/file/look-still.bin':
      case '/file/host-page.bin':
      case '/file/tab0start0file.bin':
      case '/file/tab0click0file.bin':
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
// The app ------------------------------------------------------------------------------------------------------------------

/** The test copy with new data, not started yet, and what the tests ask it. `env` goes with its environment. */
export async function prepareApp(env = {}) {
  const devtools = await freePort()
  const torrentPort = await freePort()
  makeTestData(torrentPort)

  const appEnv = {
    ...process.env,
    TSUNDOKU_DATA_DIR: dataFolder,
    ...env,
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

  /** Starts it, and answers its hand-over's status once it does. */
  const start = () => {
    startApp(appEnv, devtools)
    say(`App started (${spawnedAppPid}) on CDP ${devtools}.`)
    // A busy PC can take a while to start it.
    return invoke('browser_status', {}, 120_000)
  }

  return {
    appEnv,
    devtools,
    start,
    cdpEvaluate,
    invoke,
    seen,
    status,
    queueItems,
    allTorrents,
    historyPage,
    browserFile,
    waitForSeen,
    waitForQueue,
    waitForTorrent,
    snap,
  }
}
