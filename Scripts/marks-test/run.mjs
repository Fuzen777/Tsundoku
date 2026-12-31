#!/usr/bin/env node
// Tries Page Restyling on a page of its own, in headless Zen and in headless Edge: the extension's real scripts with a
// stand-in for the browser's extension functions and for Tsundoku's answers. Nothing is installed, and Tsundoku isn't
// needed.
//
//   node Scripts/marks-test/run.mjs [--zen <zen.exe>] [--edge <msedge.exe>] [--only zen|edge] [--serve]
//
// --serve only serves the page, to open it by hand: with #look after its address, the cases don't run.

import fs from 'node:fs'
import http from 'node:http'
import os from 'node:os'
import path from 'node:path'
import { spawn, spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { control, freePort } from '../browser-test/marionette.mjs'

const here = path.dirname(fileURLToPath(import.meta.url))
const extension = path.resolve(here, '..', '..', 'tsundoku', 'browser-extension')
const LIMIT = 90_000

function flag(name) {
  const index = process.argv.indexOf(name)
  return index >= 0 ? (process.argv[index + 1] ?? null) : null
}
const firstExisting = (paths) => paths.find((candidate) => candidate && fs.existsSync(candidate)) ?? null
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

const PICTURE =
  '<svg xmlns="http://www.w3.org/2000/svg" width="184" height="184"><rect width="184" height="184" fill="#f7b27a"/><path d="M0 130l60-60 50 50 40-30 34 34v60H0z" fill="#7d5291"/></svg>'

/** What the page has before its own content: the stand-ins, then the extension's scripts as the browser runs them. */
const HEAD = `<script>
  const makeShadow = Element.prototype.attachShadow
  Element.prototype.attachShadow = function (options) { return makeShadow.call(this, { ...options, mode: 'open' }) }
  window.__changed = []
  window.__heard = []
  window.__sent = {}
  window.__done = []
  window.__offers = (url) => ({ ok: true, theme: 'dark', actions: url.includes('/n-') ? ['openInApp', 'retry'] : ['showInFolder', 'openInApp', 'downloadAgain'] })
  window.__followed = new Set(['aoi'])
  window.__running = 0
  window.__style = { images: 'outline', imagesBadge: true, links: 'tint', linksBadge: true }
  window.__config = () => window.__restyle.then(({ buildStyleCss }) => window.__style
    ? { active: true, style: window.__style, styleCss: buildStyleCss(window.__style), customCss: '', hideDownloaded: window.__hide === true }
    : { active: false })
  window.browser = {
    runtime: {
      sendMessage: async (message) => {
        if (message.type === 'restyleConfig') return window.__config()
        if (message.type === 'linkActions') return window.__offers(message.url)
        if (message.type === 'linkAction') {
          window.__done.push([message.action, new URL(message.url).pathname])
          return { ok: message.action !== 'retry', error: 'It failed.' }
        }
        if (message.type !== 'checkUrls') return null
        await window.__ready
        const statuses = {}
        const works = {}
        const marks = {}
        const creators = {}
        for (const url of message.urls) {
          const [, creator] = /\\/artist\\/(\\w+)/.exec(url) ?? []
          if (creator) creators[url] = creator
          if (window.__sent[url]) {
            statuses[url] = 'queued'
            marks[url] = window.__sent[url]
            continue
          }
          const [, site, letter] = /\\/(work|post)\\/([dqrnapul])-/.exec(url) ?? []
          if (!letter) continue
          // A site that Tsundoku doesn't know has only addresses to tell works by, and only those it has.
          works[url] = site === 'post' ? url : 'test:' + new URL(url).pathname
          if (letter === 'u') continue
          const known = letter === 'l' ? (window.__finished ? 'd' : 'q') : letter
          statuses[url] = known === 'd' || known === 'p' ? 'downloaded' : 'queued'
          if (known === 'r') {
            // A download that goes on each time it's asked about, then is done.
            window.__running = Math.min(1, window.__running + 0.2)
            if (window.__running === 1) statuses[url] = 'downloaded'
            else marks[url] = { state: 'downloading', progress: window.__running }
          } else if (known === 'p') {
            marks[url] = { state: 'partly', taken: 3, total: 12 }
          } else if (known === 'a') {
            marks[url] = { state: 'downloading' }
          } else {
            marks[url] = { state: { d: 'downloaded', q: 'pending', n: 'needs-you' }[known] }
          }
        }
        return { statuses, works, marks, creators, followed: Array.from(window.__followed) }
      },
      onMessage: { addListener: (listener) => window.__heard.push(listener) },
    },
    storage: {
      local: { get: async () => ({ restyleEnabled: true }) },
      onChanged: { addListener: (listener) => window.__changed.push(listener) },
    },
  }
  window.__restyle = import('/extension/restyle.js')
  window.__ready = new Promise((resolve) => { window.__go = resolve })
</script>
<script src="/extension/restyleOverlay.js"></script>
<script src="/extension/page.js"></script>`

const FOOT = `<script type="module">
  import { run } from '/cases.js'
  const root = document.documentElement
  const measure = () => ({
    scrollWidth: root.scrollWidth,
    scrollHeight: root.scrollHeight,
    widths: Object.fromEntries(['cut', 'cut-outside', 'clamp'].map((id) => [id, document.getElementById(id).getBoundingClientRect().width])),
    heights: { full: document.querySelector('#full a').getBoundingClientRect().height },
  })
  const statusesSeen = new Map()
  new MutationObserver((changes) => {
    for (const { target } of changes) {
      const seen = statusesSeen.get(target.id) ?? new Set()
      statusesSeen.set(target.id, seen.add(target.getAttribute('data-tsundoku-kind') ?? 'none'))
    }
  }).observe(document.body, { subtree: true, attributes: true, attributeFilter: ['data-tsundoku-kind'] })
  const layoutBefore = measure()
  window.__go()
  const setStyle = async (style) => {
    window.__style = style
    for (const listener of window.__changed) listener({ restyleImages: {} }, 'local')
  }
  if (location.hash === '#look') throw new Error('Only shown, to look at it')
  try {
    window.__results = await run({ setStyle, layoutBefore, statusesSeen })
  } catch (error) {
    window.__results = [{ name: 'The cases ran to their end', ok: false, detail: error?.stack ?? String(error) }]
  }
</script>`

function serve() {
  /** What each browser still waits for. */
  const late = new Map()
  const server = http.createServer((request, response) => {
    const { pathname } = new URL(request.url, 'http://127.0.0.1')
    const answer = (type, body, status = 200) => {
      response.writeHead(status, { 'content-type': type, 'cache-control': 'no-store' })
      response.end(body)
    }
    if (pathname === '/' || pathname === '/work/d-g6') {
      const page = fs.readFileSync(path.join(here, 'page.html'), 'utf8')
      return answer('text/html; charset=utf-8', page.replace('<head>', `<head>${HEAD}`).replace('</body>', `${FOOT}</body>`))
    }
    if (pathname === '/cases.js') return answer('text/javascript', fs.readFileSync(path.join(here, 'cases.js')))
    if (pathname.startsWith('/extension/')) {
      return answer('text/javascript', fs.readFileSync(path.join(extension, path.basename(pathname))))
    }
    if (pathname === '/pic.svg') return answer('image/svg+xml', PICTURE)
    // A picture on its way until the cases ask for it.
    const browser = request.headers['user-agent']
    if (pathname === '/slow.svg') return void late.set(browser, () => answer('image/svg+xml', PICTURE))
    if (pathname === '/release') {
      late.get(browser)?.()
      return answer('text/plain', '')
    }
    return answer('text/plain', 'Not here', 404)
  })
  return new Promise((resolve) => server.listen(Number(flag('--port') ?? 0), '127.0.0.1', () => resolve(server)))
}

function endTree(pid) {
  if (pid) spawnSync('taskkill', ['/PID', String(pid), '/T', '/F'], { stdio: 'ignore', timeout: 10_000 })
}

/** What a case asks the browser itself to do, as the page can't click for real (`act` in cases.js). */
async function doAsked(evaluate, input) {
  const asked = await evaluate('return window.__asked ? JSON.stringify(window.__asked) : null').catch(() => null)
  if (!asked) return
  await input(JSON.parse(asked))
  await evaluate('window.__asked = null; return null')
}

async function resultsOf(evaluate, input) {
  const until = Date.now() + LIMIT
  while (Date.now() < until) {
    await doAsked(evaluate, input)
    const results = await evaluate('return window.__results ? JSON.stringify(window.__results) : null').catch(() => null)
    if (results) return JSON.parse(results)
    await pause(100)
  }
  throw new Error('The page never finished its cases.')
}

async function inZen(exe, address, folder) {
  const port = await freePort()
  const profile = path.join(folder, 'zen')
  fs.mkdirSync(profile)
  const prefs = {
    'marionette.port': port,
    'browser.shell.checkDefaultBrowser': false,
    'browser.startup.homepage_override.mstone': 'ignore',
    'startup.homepage_welcome_url': 'about:blank',
    'datareporting.policy.dataSubmissionEnabled': false,
    'app.update.auto': false,
    'zen.welcome-screen.seen': true,
  }
  const lines = Object.entries(prefs).map(([name, value]) => `user_pref(${JSON.stringify(name)}, ${JSON.stringify(value)});\n`)
  fs.writeFileSync(path.join(profile, 'user.js'), lines.join(''))
  const zen = spawn(exe, ['-wait-for-browser', '-marionette', '-no-remote', '-profile', profile], {
    env: { ...process.env, MOZ_HEADLESS: '1', MOZ_HEADLESS_WIDTH: '1280', MOZ_HEADLESS_HEIGHT: '900' },
    stdio: 'ignore',
  })
  try {
    const remote = await control(port, 60_000)
    await remote.send('WebDriver:NewSession', { capabilities: { alwaysMatch: { pageLoadStrategy: 'none' } } })
    // Answered once the page is whole, which waits for a picture the cases ask for themselves.
    void remote.send('WebDriver:Navigate', { url: address }, LIMIT).catch(() => null)
    const input = async ({ x, y, key, button = 0, hold = null, only = null }) => {
      const pressKey = (value) => [{ type: 'keyDown', value }, { type: 'keyUp', value }]
      const actions = key
        ? [{ type: 'key', id: 'keys', actions: pressKey({ Escape: '\uE00C', ArrowDown: '\uE015', Enter: '\uE007' }[key]) }]
        : [
            ...(hold ? [{ type: 'key', id: 'keys', actions: [{ type: 'keyDown', value: '\uE009' }, { type: 'pause' }, { type: 'pause' }, { type: 'keyUp', value: '\uE009' }] }] : []),
            {
              type: 'pointer',
              id: 'mouse',
              parameters: { pointerType: 'mouse' },
              actions: [
                ...(hold ? [{ type: 'pause' }] : []),
                { type: 'pointerMove', x: Math.round(x), y: Math.round(y) },
                ...(only === 'move' ? [] : [{ type: 'pointerDown', button }, { type: 'pointerUp', button }]),
              ],
            },
          ]
      await remote.send('WebDriver:PerformActions', { actions })
      await remote.send('WebDriver:ReleaseActions')
    }
    const results = await resultsOf(async (script) => (await remote.send('WebDriver:ExecuteScript', { script, args: [] })).value, input)
    remote.close()
    return results
  } finally {
    endTree(zen.pid)
  }
}

async function inEdge(exe, address, folder) {
  const port = await freePort()
  const edge = spawn(
    exe,
    ['--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${path.join(folder, 'edge')}`, '--window-size=1280,900', '--no-first-run', address],
    { stdio: 'ignore' },
  )
  try {
    const until = Date.now() + 30_000
    let page = null
    while (!page && Date.now() < until) {
      const pages = await fetch(`http://127.0.0.1:${port}/json`).then((answer) => answer.json()).catch(() => [])
      page = pages.find((candidate) => candidate.type === 'page' && candidate.url.startsWith(address))
      if (!page) await pause(200)
    }
    if (!page) throw new Error('Edge never opened the page.')
    const socket = new WebSocket(page.webSocketDebuggerUrl)
    await new Promise((resolve, reject) => {
      socket.onopen = resolve
      socket.onerror = reject
    })
    let nextId = 0
    const command = (method, params) =>
      new Promise((resolve) => {
        const id = (nextId += 1)
        const listen = ({ data }) => {
          const message = JSON.parse(data)
          if (message.id !== id) return
          socket.removeEventListener('message', listen)
          resolve(message.result ?? null)
        }
        socket.addEventListener('message', listen)
        socket.send(JSON.stringify({ id, method, params }))
      })
    const evaluate = async (script) => {
      const answer = await command('Runtime.evaluate', { expression: `(() => { ${script} })()`, returnByValue: true })
      return answer?.result?.value ?? null
    }
    const input = async ({ x, y, key, button = 0, hold = null, only = null }) => {
      if (key) {
        const code = { Escape: 27, ArrowDown: 40, Enter: 13 }[key]
        for (const type of ['keyDown', 'keyUp']) await command('Input.dispatchKeyEvent', { type, key, code: key, windowsVirtualKeyCode: code })
        return
      }
      const mouse = (type, more = {}) => command('Input.dispatchMouseEvent', { type, x, y, modifiers: hold ? 2 : 0, ...more })
      await mouse('mouseMoved')
      if (only === 'move') return
      const pressed = { button: button === 1 ? 'middle' : 'left', clickCount: 1 }
      await mouse('mousePressed', pressed)
      await mouse('mouseReleased', pressed)
    }
    const results = await resultsOf(evaluate, input)
    socket.close()
    return results
  } finally {
    endTree(edge.pid)
  }
}

const server = await serve()
const address = `http://127.0.0.1:${server.address().port}/`
if (process.argv.includes('--serve')) {
  console.log(address)
} else {
  const browsers = {
    zen: [
      inZen,
      flag('--zen') ??
        firstExisting([
          'D:\\Apps\\Zen Browser\\zen.exe',
          'C:\\Program Files\\Zen Browser\\zen.exe',
          path.join(os.homedir(), 'AppData', 'Local', 'Zen Browser', 'zen.exe'),
        ]),
    ],
    edge: [
      inEdge,
      flag('--edge') ??
        firstExisting([
          'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
          'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
        ]),
    ],
  }
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'tsundoku-marks-'))
  const only = flag('--only')
  const runs = Object.entries(browsers).filter(([name]) => !only || name === only)
  const outcomes = await Promise.all(
    runs.map(async ([name, [open, exe]]) => {
      if (!exe) return [name, [{ name: 'The browser is installed', ok: false, detail: `Pass --${name} <path>.` }]]
      try {
        return [name, await open(exe, address, folder)]
      } catch (error) {
        return [name, [{ name: 'The browser ran the page', ok: false, detail: error.message }]]
      }
    }),
  )
  let failed = 0
  for (const [name, results] of outcomes) {
    const passed = results.filter((result) => result.ok).length
    failed += results.length - passed
    console.log(`${name}: ${passed} of ${results.length} passed`)
    for (const result of results.filter((candidate) => !candidate.ok)) console.log(`  FAIL  ${result.name}  (${result.detail})`)
  }
  server.close()
  await pause(500)
  fs.rmSync(folder, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 })
  process.exit(failed === 0 ? 0 : 1)
}
