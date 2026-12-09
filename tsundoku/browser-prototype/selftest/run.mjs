// The prototype's command line (Scripts\Browser-Prototype.cmd):
//
//   setup    registers the helper with Firefox-based browsers for this Windows account
//   remove   takes the registration away
//   test     runs the self-test: a browser of its own (a temporary profile, never the person's), the extension loaded
//            into it, a test server on this PC, and a report of what the hand-over did in each case
//   log      shows the helper's latest lines, after downloads made by hand
//   pack     packs the extension as an .xpi, the file Zen's own ways to load an extension ask for
//
// `test` takes `--browser <program>` (else Zen, else Firefox), `--visible` to show the window, `--quick` to skip the
// idle check, `--report <folder>` for a copy of the report, and `--packed` to install the packed extension to stay, as
// Install Add-on From File does, where it's otherwise loaded from its folder as a temporary add-on.

import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import crypto from 'node:crypto'
import { spawn, spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { EXTENSION_ID, HOST_NAME, dataFolder } from '../helper/shared.mjs'
import { control, freePort } from './marionette.mjs'
import { FILES, fileBytes, sha256, startServer } from './server.mjs'

const WINDOWS = process.platform === 'win32'
const here = path.dirname(fileURLToPath(import.meta.url))
const prototype = path.dirname(here)
const helperScript = path.join(prototype, 'helper', 'helper.mjs')
const extensionFolder = path.join(prototype, 'extension')
const folder = dataFolder()
const hostFolder = path.join(folder, 'host')
const manifestPath = path.join(hostFolder, `${HOST_NAME}.json`)
const REGISTRY_HOSTS = 'HKCU\\Software\\Mozilla\\NativeMessagingHosts'
const REGISTRY_KEY = `${REGISTRY_HOSTS}\\${HOST_NAME}`
const WEB_EXT = 'web-ext@8'

const HELLO_WAIT_MS = 90_000
const RUN_WAIT_MS = 180_000
const IDLE_MS = 45_000
const WAKE_WAIT_MS = 25_000
const REMOTE_WAIT_MS = 60_000
/** What a packed extension's own browser gets besides the test's settings. */
const PACKED_PREFS = {
  // An extension Mozilla hasn't signed only installs to stay with this off, as it is in a browser that runs one.
  'xpinstall.signatures.required': false,
  'browser.startup.homepage_override.mstone': 'ignore',
  'startup.homepage_welcome_url': 'about:blank',
  'startup.homepage_welcome_url.additional': '',
  'datareporting.policy.dataSubmissionEnabled': false,
  'app.update.auto': false,
}

function say(text = '') {
  process.stdout.write(`${text}\n`)
}

function pause(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

function option(name) {
  const at = process.argv.indexOf(name)
  return at === -1 ? null : (process.argv[at + 1] ?? null)
}

// The helper's registration -------------------------------------------------------------------------------------------

/** Where Firefox-based browsers look for a helper's manifest when there's no registry. */
function manifestFolders() {
  const home = os.homedir()
  if (process.platform === 'darwin') {
    return [path.join(home, 'Library', 'Application Support', 'Mozilla', 'NativeMessagingHosts')]
  }
  return [path.join(home, '.mozilla', 'native-messaging-hosts'), path.join(home, '.zen', 'native-messaging-hosts')]
}

function setup() {
  fs.mkdirSync(hostFolder, { recursive: true })
  // The browser starts a program, not a script: a small launcher runs the helper with this Node.
  const launcher = path.join(hostFolder, WINDOWS ? 'helper.bat' : 'helper.sh')
  if (WINDOWS) {
    fs.writeFileSync(launcher, `@echo off\r\n"${process.execPath}" "${helperScript}" --data "${folder}" %*\r\n`)
  } else {
    fs.writeFileSync(launcher, `#!/bin/sh\nexec "${process.execPath}" "${helperScript}" --data "${folder}" "$@"\n`)
    fs.chmodSync(launcher, 0o755)
  }
  const manifest = {
    name: HOST_NAME,
    description: "Tsundoku's browser prototype helper",
    path: launcher,
    type: 'stdio',
    allowed_extensions: [EXTENSION_ID],
  }
  fs.writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`)
  if (WINDOWS) {
    const added = spawnSync('reg', ['add', REGISTRY_KEY, '/ve', '/t', 'REG_SZ', '/d', manifestPath, '/f'], {
      encoding: 'utf8',
    })
    if (added.status !== 0) throw new Error(`The registry entry couldn't be written: ${added.stderr || added.stdout}`)
    return { launcher, registered: [REGISTRY_KEY] }
  }
  const registered = []
  for (const target of manifestFolders()) {
    fs.mkdirSync(target, { recursive: true })
    const copy = path.join(target, `${HOST_NAME}.json`)
    fs.writeFileSync(copy, `${JSON.stringify(manifest, null, 2)}\n`)
    registered.push(copy)
  }
  return { launcher, registered }
}

function remove() {
  if (WINDOWS) spawnSync('reg', ['delete', REGISTRY_KEY, '/f'], { encoding: 'utf8' })
  else for (const target of manifestFolders()) fs.rmSync(path.join(target, `${HOST_NAME}.json`), { force: true })
  fs.rmSync(hostFolder, { recursive: true, force: true })
}

/** The helpers registered with Firefox-based browsers for this account, by name only. */
function registeredHelpers() {
  if (WINDOWS) {
    const listed = spawnSync('reg', ['query', REGISTRY_HOSTS], { encoding: 'utf8' })
    if (listed.status !== 0) return []
    return listed.stdout
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line.toLowerCase().startsWith('hkey_current_user\\') && line.length > 'HKEY_CURRENT_USER\\Software\\Mozilla\\NativeMessagingHosts'.length)
      .map((line) => line.split('\\').at(-1))
  }
  const names = new Set()
  for (const target of manifestFolders()) {
    if (!fs.existsSync(target)) continue
    for (const file of fs.readdirSync(target)) if (file.endsWith('.json')) names.add(file.slice(0, -'.json'.length))
  }
  return [...names]
}

/**
 * The packaged app (MSIX) this run is inside, or null. Windows keeps what a packaged app's processes write to `HKCU`
 * and `AppData` in a copy of its own (`AppData\Local\Packages\<family>\LocalCache`, and a registry hive of its own) that
 * programs started elsewhere never see, and every program it starts inherits that view: Claude's desktop app is one.
 * A file with a new random name written to LocalAppData shows where this run's writes land, so a copy an earlier run
 * left there doesn't count. It's LocalAppData's own folder rather than the data folder, as the registry entry is
 * private whenever the run is, wherever `TSUNDOKU_PROTOTYPE_DIR` puts the data folder. Answers the package's family and
 * its copy of LocalAppData.
 */
function packagedApp() {
  if (!WINDOWS) return null
  const local = process.env.LOCALAPPDATA ?? path.join(os.homedir(), 'AppData', 'Local')
  const name = `tsundoku-package-check-${crypto.randomBytes(8).toString('hex')}`
  const marker = path.join(local, name)
  try {
    fs.writeFileSync(marker, '')
    const packages = path.join(local, 'Packages')
    for (const family of fs.readdirSync(packages)) {
      const copy = path.join(packages, family, 'LocalCache', 'Local')
      if (fs.existsSync(path.join(copy, name))) return { family, local: copy, of: local }
    }
    return null
  } catch {
    return null
  } finally {
    fs.rmSync(marker, { force: true })
  }
}

/** Where a file this run wrote really is for programs started elsewhere: in its packaged app's copy, if it's there. */
function realPlace(file, packaged) {
  if (!packaged) return file
  const inside = path.relative(packaged.of, file)
  if (inside.startsWith('..') || path.isAbsolute(inside)) return file
  const copy = path.join(packaged.local, inside)
  return fs.existsSync(copy) ? copy : file
}

// The browser ---------------------------------------------------------------------------------------------------------

function appPath(program) {
  for (const hive of ['HKCU', 'HKLM']) {
    const key = `${hive}\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\${program}`
    const found = spawnSync('reg', ['query', key, '/ve'], { encoding: 'utf8' })
    const value = /REG_SZ\s+(.+)/.exec(found.stdout ?? '')?.[1]?.trim().replace(/^"|"$/g, '')
    if (found.status === 0 && value && fs.existsSync(value)) return value
  }
  return null
}

/** The browser to test in: the one named, else Zen, else Firefox. */
function findBrowser() {
  const named = option('--browser') ?? process.env.TSUNDOKU_PROTOTYPE_BROWSER
  if (named) {
    if (!fs.existsSync(named)) throw new Error(`There's no browser at ${named}.`)
    return named
  }
  const candidates = []
  if (WINDOWS) {
    const programs = [process.env.ProgramFiles, process.env['ProgramFiles(x86)'], process.env.LOCALAPPDATA].filter(Boolean)
    candidates.push(appPath('zen.exe'))
    for (const base of programs) candidates.push(path.join(base, 'Zen Browser', 'zen.exe'))
    candidates.push(appPath('firefox.exe'))
    for (const base of programs) candidates.push(path.join(base, 'Mozilla Firefox', 'firefox.exe'))
  } else {
    for (const name of ['zen', 'zen-browser', 'firefox']) {
      const found = spawnSync('which', [name], { encoding: 'utf8' })
      if (found.status === 0) candidates.push(found.stdout.trim())
    }
  }
  const browser = candidates.find((candidate) => candidate && fs.existsSync(candidate))
  if (!browser) throw new Error('No Zen or Firefox was found. Name one with --browser.')
  return browser
}

/** web-ext, Mozilla's tool that loads an extension into a browser with a temporary profile: installed once, here. */
function webExt() {
  const tools = path.join(folder, 'tools')
  const program = path.join(tools, 'node_modules', 'web-ext', 'bin', 'web-ext.js')
  if (fs.existsSync(program)) return program
  say(`Installing ${WEB_EXT} into ${tools} (once)…`)
  fs.mkdirSync(tools, { recursive: true })
  const installed = spawnSync(`npm install --no-audit --no-fund --loglevel=error --prefix "${tools}" ${WEB_EXT}`, {
    shell: true,
    encoding: 'utf8',
    timeout: 240_000,
  })
  if (installed.status !== 0 || !fs.existsSync(program)) {
    throw new Error(`web-ext couldn't be installed: ${installed.stderr || installed.stdout || installed.error?.message}`)
  }
  return program
}

/**
 * Ends the test's browser, and answers how many of its processes had got away from the tool that started them (on
 * Windows a browser can hand over to a second process): those are found by the test's own profile folder, which no
 * other browser uses, so the person's own browser is never touched.
 */
/**
 * Packs the extension as `tsundoku-browser-prototype.xpi` in the data folder (web-ext's own packer, so the browser
 * reads it): Zen's file pickers take an .xpi, a .jar or a .zip, never a folder's manifest.
 */
function pack() {
  const program = webExt()
  const name = 'tsundoku-browser-prototype.xpi'
  fs.mkdirSync(folder, { recursive: true })
  const built = spawnSync(
    process.execPath,
    [program, 'build', '--source-dir', extensionFolder, '--artifacts-dir', folder, '--filename', name, '--overwrite-dest'],
    { encoding: 'utf8' },
  )
  const file = path.join(folder, name)
  if (built.status !== 0 || !fs.existsSync(file)) {
    throw new Error(`The extension couldn't be packed: ${built.stderr || built.stdout || built.error?.message}`)
  }
  return file
}

function stopBrowser(child, profile) {
  if (child.exitCode === null) {
    if (WINDOWS) spawnSync('taskkill', ['/pid', String(child.pid), '/T', '/F'], { encoding: 'utf8' })
    else {
      try {
        process.kill(-child.pid, 'SIGTERM')
      } catch {
        child.kill('SIGTERM')
      }
    }
  }
  if (!WINDOWS) return 0
  const script =
    `$left = @(Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -and $_.CommandLine.Contains('${profile.replaceAll("'", "''")}') }); ` +
    'foreach ($one in $left) { Stop-Process -Id $one.ProcessId -Force -ErrorAction SilentlyContinue }; $left.Count'
  const left = spawnSync('powershell', ['-NoProfile', '-NonInteractive', '-Command', script], { encoding: 'utf8', timeout: 30_000 })
  return Number.parseInt((left.stdout ?? '').trim(), 10) || 0
}

// The run -------------------------------------------------------------------------------------------------------------

function readEvents(file) {
  if (!fs.existsSync(file)) return []
  const events = []
  for (const line of fs.readFileSync(file, 'utf8').split('\n')) {
    if (!line.trim()) continue
    try {
      events.push(JSON.parse(line))
    } catch {
      // A line still being written.
    }
  }
  return events
}

/** Waits until `test` accepts the log's events, and answers them; null when it never did in time. */
async function eventsOnce(file, test, ms, stillRunning = () => true) {
  const until = Date.now() + ms
  while (Date.now() < until) {
    const events = readEvents(file)
    if (test(events)) return events
    if (!stillRunning()) return null
    await pause(400)
  }
  return null
}

function hashOfFile(file) {
  try {
    return sha256(fs.readFileSync(file))
  } catch {
    return null
  }
}

/**
 * Installs the packed extension to stay, as about:addons' Install Add-on From File does. Answers why the browser
 * refused it (an unsigned one, where the browser insists on Mozilla's signature), or null.
 */
async function installPacked(remote, xpi) {
  try {
    await remote.send('Addon:Install', { path: xpi, temporary: false })
    return null
  } catch (error) {
    return `The browser didn't take the packed extension: ${error.message}`
  }
}

async function test() {
  const browser = findBrowser()
  const registration = setup()
  const packaged = packagedApp()
  const packed = process.argv.includes('--packed')
  const xpi = packed ? pack() : null
  const stamp = new Date().toISOString().replace(/[:.]/g, '-')
  const runFolder = path.join(folder, 'selftest', stamp)
  const downloads = path.join(runFolder, 'browser-downloads')
  // The browser's profile for this run only: made here, used by nothing else, deleted afterwards.
  const profile = path.join(runFolder, 'profile')
  fs.mkdirSync(downloads, { recursive: true })
  const token = crypto.randomBytes(16).toString('hex')
  const server = await startServer(token)
  const logFile = path.join(runFolder, 'events.jsonl')
  const marker = path.join(folder, 'selftest.json')
  fs.writeFileSync(marker, JSON.stringify({ token, base: server.base, folder: runFolder, startedAt: Date.now() }))

  const prefs = {
    'browser.download.dir': downloads,
    'browser.download.folderList': 2,
    'browser.download.useDownloadDir': true,
    'browser.download.always_ask_before_handling_new_types': false,
    'browser.download.alwaysOpenPanel': false,
    'browser.download.manager.addToRecentDocs': false,
    'browser.shell.checkDefaultBrowser': false,
    'privacy.userContext.enabled': true,
    'privacy.userContext.ui.enabled': true,
    // Zen's first-run screens, which a test has no use for.
    'zen.welcome-screen.seen': true,
  }
  const startPage = `${server.base}/selftest/start?token=${token}`
  let command
  let port = null
  if (packed) {
    // The browser itself, with its remote control on a port of its own: the packed extension is installed through it.
    port = await freePort()
    const all = { ...prefs, ...PACKED_PREFS, 'marionette.port': port }
    fs.mkdirSync(profile, { recursive: true })
    const lines = Object.entries(all).map(([name, value]) => `user_pref(${JSON.stringify(name)}, ${JSON.stringify(value)});\n`)
    fs.writeFileSync(path.join(profile, 'user.js'), lines.join(''))
    // Without -wait-for-browser, Windows' launcher process hands over to another process and exits.
    command = [browser, ...(WINDOWS ? ['-wait-for-browser'] : []), '-marionette', '-no-remote', '-profile', profile]
  } else {
    command = [process.execPath, webExt(), 'run', '--source-dir', extensionFolder, '--firefox', browser, '--no-reload', '--no-input']
    command.push('--firefox-profile', profile, '--profile-create-if-missing', '--keep-profile-changes')
    command.push('--start-url', startPage)
    for (const [name, value] of Object.entries(prefs)) command.push('--pref', `${name}=${value}`)
  }
  const visible = process.argv.includes('--visible')
  say(`Browser: ${browser}${visible ? '' : ' (no window)'}`)
  say(`Extension: ${packed ? `${xpi}, installed to stay` : `${extensionFolder}, as a temporary add-on`}`)
  say(`Test server: ${server.base}`)
  say(`This run's folder: ${runFolder}`)

  const output = []
  const child = spawn(command[0], command.slice(1), {
    env: { ...process.env, ...(visible ? {} : { MOZ_HEADLESS: '1' }) },
    stdio: ['ignore', 'pipe', 'pipe'],
    detached: !WINDOWS,
  })
  child.stdout.on('data', (chunk) => output.push(chunk.toString()))
  child.stderr.on('data', (chunk) => output.push(chunk.toString()))
  let remote = null
  // The packed extension's browser is the one that holds the remote control's connection: on Windows, the program
  // started may only have launched it.
  const running = () => (remote ? remote.isOpen() : child.exitCode === null)

  let problem = null
  let idle = null
  let leftBehind
  try {
    if (packed) {
      remote = await control(port, REMOTE_WAIT_MS)
      await remote.send('WebDriver:NewSession', { capabilities: { alwaysMatch: { pageLoadStrategy: 'none' } } })
      problem = await installPacked(remote, xpi)
      if (!problem) await remote.send('WebDriver:Navigate', { url: startPage })
    }
    if (!problem) {
      const greeted = await eventsOnce(logFile, (all) => all.some((event) => event.kind === 'hello'), HELLO_WAIT_MS, running)
      if (!greeted) {
        problem = running()
          ? "The helper never heard from the extension: the browser didn't start it, or the extension didn't load."
          : 'The browser closed before the test began.'
      } else {
        say('The browser started the helper. Playing the cases…')
        const done = await eventsOnce(logFile, (all) => all.some((event) => event.kind === 'selftestDone'), RUN_WAIT_MS, running)
        if (!done) problem = "The cases didn't finish in time."
        else if (!process.argv.includes('--quick')) idle = await idleCheck(server, logFile, done.length, running)
      }
    }
  } catch (error) {
    problem = String(error?.message ?? error)
  } finally {
    if (remote) {
      // Asked to quit, the browser lets go of its profile itself; what's left of it is ended below all the same.
      await remote.send('Marionette:Quit', { flags: ['eForceQuit'] }, 10_000).catch(() => {})
      remote.close()
      for (let waited = 0; child.exitCode === null && waited < 5000; waited += 250) await pause(250)
    }
    leftBehind = stopBrowser(child, profile)
    await pause(500)
    await server.close()
    fs.rmSync(marker, { force: true })
    try {
      fs.rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 })
    } catch {
      // Still held by a process on its way out: it's a few megabytes in the run's own folder.
    }
  }

  const events = readEvents(logFile)
  const report = judge({ events, requests: server.requests, base: server.base, idle, problem, browser, registration })
  report.browserOutput = problem ? output.join('').split(/\r?\n/).slice(-40) : []
  report.leftBehind = leftBehind
  report.packed = packed
  report.packagedApp = packaged?.family ?? null
  const text = written(report)
  fs.writeFileSync(path.join(runFolder, 'report.md'), text)
  fs.writeFileSync(path.join(runFolder, 'report.json'), `${JSON.stringify(report, null, 2)}\n`)
  const copyTo = option('--report')
  if (copyTo) {
    fs.mkdirSync(copyTo, { recursive: true })
    fs.writeFileSync(path.join(copyTo, 'report.md'), text)
    fs.writeFileSync(path.join(copyTo, 'report.json'), `${JSON.stringify(report, null, 2)}\n`)
    if (fs.existsSync(logFile)) fs.copyFileSync(logFile, path.join(copyTo, 'events.jsonl'))
  }
  say()
  say(text)
  return report.failed === 0 && !problem ? 0 : 1
}

/**
 * Leaves the browser alone for a while, then has the start page begin a download in a frame: whether the browser put
 * the extension's page to sleep (the helper is told its connection closed), and whether a download is still caught
 * after it.
 */
async function idleCheck(server, logFile, from, running) {
  say(`Leaving the browser idle for ${IDLE_MS / 1000} seconds…`)
  const idleFrom = Date.now()
  const closed = await eventsOnce(logFile, (all) => all.slice(from).some((event) => event.kind === 'stdinClosed'), IDLE_MS, running)
  const sleptAfterMs = closed ? Date.now() - idleFrom : null
  if (closed) await pause(Math.max(0, 3000 - (Date.now() - idleFrom)))
  server.setPhase('wake')
  const settled = (all) =>
    all.slice(from).some((event) => (event.kind === 'taken' || event.kind === 'browserFinished') && JSON.stringify(event).includes('wake.bin'))
  const after = await eventsOnce(logFile, settled, WAKE_WAIT_MS, running)
  return { from, sleptAfterMs, settled: after !== null }
}

// The verdicts --------------------------------------------------------------------------------------------------------

const EXPECTED = {
  plain: { file: 'plain.bin', by: 'helper', why: 'attachment' },
  cookie: { file: 'cookie.bin', by: 'helper', helperSession: 'main-1' },
  referer: { file: 'referer.bin', by: 'helper', helperReferer: true },
  once: { file: 'once.bin', by: 'browser', probe: 'status 410' },
  octet: { file: 'octet.bin', by: 'helper', why: 'type' },
  redirect: { file: 'redirected.bin', by: 'helper', firstUrl: '/redirect/file' },
  post: { file: 'post.bin', by: 'browser', notOffered: 'a POST request' },
  page: { by: 'nobody' },
  'download-attribute': { file: 'inline.txt', by: 'helper', via: 'downloads' },
  'slow-helper': { file: 'slow-helper.bin', by: 'browser', reason: 'no answer in time' },
  'helper-missing': { file: 'no-helper.bin', by: 'browser', reason: 'no answer in time' },
  'helper-restart': { file: 'restart.bin', by: 'helper', newHelper: true },
  container: { file: 'cookie.bin', by: 'helper', helperSession: 'container-1' },
  observe: { file: 'observe.bin', by: 'browser', wouldTake: true },
  off: { file: 'off.bin', by: 'browser', offers: 0 },
}

const TOLD = {
  plain: 'A file sent as an attachment',
  cookie: 'A file only a signed-in browser gets (a cookie the page itself can\'t read)',
  referer: 'A file only given to its own page (Referer)',
  once: 'A link that works once: the helper is refused, so the browser must keep its download',
  octet: 'A file with no "attachment", only a download type',
  redirect: 'A link that redirects to its file',
  post: 'A file that answers a form: never asked for twice',
  page: 'An ordinary page: nothing should look at it',
  'download-attribute': 'A link with the download attribute, caught once the browser started it',
  'slow-helper': 'A helper that answers too late: the hold must end by itself',
  'helper-missing': 'No helper at all: the browser must download as usual',
  'helper-restart': 'A helper that was closed: the next download starts it again',
  container: 'A file behind a cookie that only one container has',
  observe: 'Observe mode: the helper only says what it could take',
  off: 'Off: nothing is offered',
}

function hashOf(name) {
  return sha256(fileBytes(name, FILES[name]))
}

function judgeScenario(name, slice, end, requests) {
  const expected = EXPECTED[name]
  const problems = []
  const facts = {}
  const records = end.records ?? []
  const of = (kind) => slice.filter((event) => event.kind === kind)
  const mine = (kind) => records.filter((record) => record.kind === kind)
  const offers = of('offer')
  const probes = of('probe')
  const taken = of('taken')
  const decisions = mine('decision')
  const finished = mine('browserFinished').filter((record) => !expected.file || String(record.path).length > 0)
  const fileRequests = expected.file ? requests.filter((request) => request.path.includes(`/file/${expected.file}`)) : []

  if (end.skipped) return { name, told: TOLD[name], outcome: 'skipped', problems: [end.skipped], facts }
  if (end.error) problems.push(`the extension reported: ${end.error}`)
  if (!end.settled) problems.push('it never settled')
  if (decisions[0]) {
    facts.answeredMs = decisions[0].ms
    // Only these waited: the others were asked about while the browser was already downloading.
    facts.held = decisions[0].via === 'headers' && decisions[0].mode === 'take'
  }
  if (probes[0]) facts.helperRequestMs = probes[0].ms
  facts.requestTypes = [...new Set((end.seen ?? []).map((seen) => `${seen.method} ${seen.path} as ${seen.type}`))]
  if (expected.file) {
    // The tab opened for the download: closed by the extension, closed by the browser, or left open.
    facts.tab = mine('tabClosed').length ? 'closed by the extension' : (end.tabsLeft ?? []).length ? `left on ${end.tabsLeft[0]}` : 'closed by the browser'
  }

  if (expected.by === 'helper') {
    const saved = taken.find((event) => event.name === (name === 'download-attribute' ? 'named.txt' : expected.file))
    if (!decisions.some((decision) => decision.cancelled)) problems.push("the browser's copy wasn't cancelled")
    if (!saved) problems.push("the helper didn't save the file")
    else if (saved.sha256 !== hashOf(expected.file)) problems.push("the helper's file isn't the server's")
    else facts.bytes = saved.bytes
    if (finished.length) problems.push('the browser finished a copy too')
  }
  if (expected.by === 'browser') {
    const theirs = finished.find((record) => String(record.url).includes(expected.file))
    if (!theirs) problems.push("the browser didn't finish its download")
    else if (hashOfFile(theirs.path) !== hashOf(expected.file)) problems.push("the browser's file isn't the server's")
    else facts.bytes = theirs.bytes
    if (decisions.some((decision) => decision.cancelled)) problems.push("the browser's copy was cancelled")
    if (taken.length) problems.push('the helper kept a copy too')
  }
  if (expected.by === 'nobody') {
    if (offers.length || mine('notOffered').length) problems.push('a page was treated as a download')
    if (mine('downloadCreated').length) problems.push('the browser started a download')
  }
  if (expected.why && offers[0]?.why !== expected.why) problems.push(`offered as "${offers[0]?.why}", not "${expected.why}"`)
  if (expected.via && offers[0]?.via !== expected.via) problems.push(`offered by "${offers[0]?.via}", not "${expected.via}"`)
  if (expected.firstUrl && !String(offers[0]?.firstUrl).endsWith(expected.firstUrl)) problems.push('the first address was lost')
  if (expected.probe && probes[0]?.reason !== expected.probe) problems.push(`the helper's request: ${probes[0]?.reason}`)
  if (expected.reason && decisions[0]?.reason !== expected.reason) problems.push(`decided for: ${decisions[0]?.reason}`)
  if (expected.notOffered && !mine('notOffered').some((record) => record.why === expected.notOffered)) {
    problems.push('it should have been left out as a form')
  }
  if (expected.notOffered && offers.length) problems.push('it was offered')
  if (expected.offers === 0 && offers.length) problems.push('it was offered')
  if (expected.wouldTake && probes[0]?.match !== true) problems.push("the helper's request didn't get the file")
  if (expected.helperSession) {
    const asked = fileRequests.filter((request) => request.by === 'helper' && request.status === 200)
    if (!asked.some((request) => request.session === expected.helperSession)) {
      problems.push(`the helper's request didn't carry the "${expected.helperSession}" cookie`)
    }
    if (!offers[0]?.cookieNames?.includes('session')) problems.push("the offer didn't have the cookie")
  }
  if (expected.helperReferer) {
    const asked = fileRequests.find((request) => request.by === 'helper')
    if (!asked?.referer) problems.push("the helper's request had no Referer")
  }
  if (expected.newHelper) {
    const startedHere = of('start')
    if (!startedHere.length) problems.push('no new helper was started')
    else facts.newHelperPid = startedHere[0].pid
  }
  if (name === 'slow-helper') {
    if (decisions[0] && (decisions[0].ms < 2500 || decisions[0].ms > 5000)) problems.push(`the hold lasted ${decisions[0].ms} ms`)
    facts.lateAnswer = of('released').length ? 'let go by the helper' : probes.length ? 'answered late' : 'not seen'
  }
  if (name === 'helper-missing') {
    facts.error = mine('helperGone').find((record) => record.error)?.error ?? null
    if (decisions[0] && decisions[0].ms > 1500) problems.push(`the browser waited ${decisions[0].ms} ms for a helper that isn't there`)
  }
  if (name === 'container') {
    const { askedInContainer, askedInDefault, storeId } = end.extra ?? {}
    facts.container = storeId ?? null
    if (offers[0]?.storeId !== storeId) problems.push("the offer didn't name the container")
    if (askedInContainer?.status !== 200) problems.push("asked later, the container's cookies didn't open the file")
    if (askedInDefault?.status !== 200) problems.push("asked later, the default cookies didn't open the file")
  }
  return { name, told: TOLD[name], outcome: problems.length ? 'failed' : 'passed', problems, facts }
}

function judge({ events, requests, base, idle, problem, browser, registration }) {
  const hello = events.find((event) => event.kind === 'hello')
  const first = events.find((event) => event.kind === 'start')
  const scenarios = []
  for (const name of Object.keys(EXPECTED)) {
    const marks = (which) =>
      events.findIndex((event) => event.kind === 'event' && event.name === which && event.data?.scenario === name)
    const from = marks('scenarioStart')
    const to = marks('scenarioEnd')
    if (from === -1 || to === -1) {
      scenarios.push({ name, told: TOLD[name], outcome: 'failed', problems: ["it didn't run"], facts: {} })
      continue
    }
    scenarios.push(judgeScenario(name, events.slice(from, to + 1), events[to].data, requests))
  }

  let idleResult = null
  if (idle) {
    const after = events.slice(idle.from)
    const took = after.find((event) => event.kind === 'taken' && event.name === 'wake.bin')
    const offer = after.find((event) => event.kind === 'offer' && event.name === 'wake.bin')
    const decision = after.find((event) => event.kind === 'decision' && event.offerId === offer?.offerId)
    const hellos = after.filter((event) => event.kind === 'hello')
    idleResult = {
      sleptAfterMs: idle.sleptAfterMs,
      taken: Boolean(took) && took.sha256 === hashOf('wake.bin'),
      frame: offer?.frame ?? null,
      answeredMs: decision?.ms ?? null,
      pageStarts: hellos.at(-1)?.starts ?? null,
    }
  }

  const holds = scenarios
    .filter((scenario) => scenario.facts.held && scenario.facts.answeredMs < 2500)
    .map((scenario) => scenario.facts.answeredMs)
  return {
    at: new Date().toISOString(),
    problem,
    base,
    browser: { program: browser, ...(hello?.browser ?? {}) },
    platform: `${os.type()} ${os.release()}`,
    node: process.version,
    extension: hello?.extension ?? null,
    helper: { started: Boolean(first), startedBy: first?.startedBy ?? null, launcher: registration.launcher },
    registered: registration.registered,
    otherHelpers: registeredHelpers().filter((name) => name !== HOST_NAME),
    scenarios,
    idle: idleResult,
    passed: scenarios.filter((scenario) => scenario.outcome === 'passed').length,
    failed: scenarios.filter((scenario) => scenario.outcome === 'failed').length,
    skipped: scenarios.filter((scenario) => scenario.outcome === 'skipped').length,
    holdMs: holds.length ? { least: Math.min(...holds), most: Math.max(...holds) } : null,
  }
}

function written(report) {
  const lines = ['# Browser prototype: self-test', '']
  lines.push(`- When: ${report.at}`)
  lines.push(`- Browser: ${report.browser.name ?? 'unknown'} ${report.browser.version ?? ''} (${report.browser.program})`)
  lines.push(`- System: ${report.platform}, Node ${report.node}`)
  lines.push(`- Extension: ${report.packed ? 'packed, installed to stay (as Install Add-on From File does)' : 'loaded from its folder as a temporary add-on'}`)
  lines.push(`- Helper started by the browser: ${report.helper.started ? `yes, for ${report.helper.startedBy}` : 'no'}`)
  lines.push(`- Registered at: ${report.registered.join(', ')}`)
  lines.push(`- Other helpers registered for this account: ${report.otherHelpers.join(', ') || 'none'}`)
  if (report.packagedApp) {
    lines.push(
      `- Ran inside a packaged app (${report.packagedApp}), whose registry and AppData writes other programs never see: a pass covers the code, not the registration a browser you start yourself uses`,
    )
  }
  if (report.holdMs) lines.push(`- A held download waited ${report.holdMs.least} to ${report.holdMs.most} ms for the helper's answer`)
  if (report.leftBehind) lines.push(`- ${report.leftBehind} of the test browser's processes outlived its tool and were ended by the profile's folder`)
  lines.push('')
  if (report.problem) lines.push(`**The run stopped: ${report.problem}**`, '')
  lines.push(`**${report.passed} passed, ${report.failed} failed, ${report.skipped} skipped.**`, '')
  for (const scenario of report.scenarios) {
    const mark = { passed: 'PASS', failed: 'FAIL', skipped: 'SKIP' }[scenario.outcome]
    const facts = []
    if (typeof scenario.facts.answeredMs === 'number') facts.push(`answered in ${scenario.facts.answeredMs} ms`)
    if (typeof scenario.facts.bytes === 'number') facts.push(`${scenario.facts.bytes} bytes checked`)
    if (scenario.facts.lateAnswer) facts.push(`late answer: ${scenario.facts.lateAnswer}`)
    if (scenario.facts.error) facts.push(`the browser said: ${scenario.facts.error}`)
    if (scenario.facts.tab) facts.push(`its tab: ${scenario.facts.tab}`)
    lines.push(`- ${mark} ${scenario.name}: ${scenario.told}${facts.length ? ` (${facts.join(', ')})` : ''}`)
    for (const found of scenario.problems) lines.push(`  - ${found}`)
  }
  lines.push('')
  if (report.idle) {
    const slept =
      report.idle.sleptAfterMs === null
        ? `The browser kept the extension's page (and the helper) running through ${IDLE_MS / 1000} idle seconds.`
        : `The browser closed the helper's connection after ${Math.round(report.idle.sleptAfterMs / 1000)} idle seconds.`
    const caught = report.idle.taken
      ? `A download started in a frame afterwards was taken (answered in ${report.idle.answeredMs} ms).`
      : 'A download started in a frame afterwards was NOT taken.'
    lines.push(`Idle check: ${slept} ${caught}`, '')
  }
  const types = report.scenarios.flatMap((scenario) => scenario.facts.requestTypes ?? [])
  if (types.length) lines.push('What the browser called each request:', ...[...new Set(types)].map((type) => `- ${type}`), '')
  if (report.browserOutput?.length) lines.push("The browser tool's last lines:", '```', ...report.browserOutput, '```', '')
  return lines.join('\n')
}

// The log -------------------------------------------------------------------------------------------------------------

function showLog() {
  const count = Number(process.argv[3]) || 40
  const events = readEvents(path.join(folder, 'events.jsonl'))
  if (!events.length) {
    say(`Nothing in ${path.join(folder, 'events.jsonl')} yet.`)
    return
  }
  for (const event of events.slice(-count)) {
    const { at, pid, kind, ...rest } = event
    say(`${at.slice(0, 19).replace('T', ' ')}  ${String(pid).padStart(6)}  ${kind.padEnd(16)} ${JSON.stringify(rest)}`)
  }
}

const command = process.argv[2]
try {
  if (command === 'setup') {
    const done = setup()
    const packaged = packagedApp()
    if (packaged) {
      say(`Careful: the helper is registered only for programs started from the packaged app ${packaged.family}.`)
      say("Windows keeps what such an app writes to the registry and AppData private to it, so a browser started normally won't")
      say("find the helper. Run setup again from a normal terminal (Windows Terminal or cmd, not one inside Claude's app).")
    } else {
      say(`The helper is registered: ${done.registered.join(', ')}`)
    }
    say(`It starts through ${done.launcher}`)
    say(`Its log and the files it takes are in ${folder}`)
    say('Then run "pack" for the file to load in the browser.')
  } else if (command === 'remove') {
    remove()
    const packaged = packagedApp()
    if (packaged) {
      say(`Careful: this only removed the helper's registration private to the packaged app ${packaged.family}.`)
      say('Windows keeps what such an app writes to the registry and AppData private to it, so a registration made from a normal')
      say("terminal is untouched. To remove that one, run remove from a normal terminal (Windows Terminal or cmd, not one inside Claude's app).")
      say('Its folder of taken files and logs is still there:')
    } else {
      say('The helper is no longer registered. Its folder of taken files and logs is still there:')
    }
    say(folder)
  } else if (command === 'test') {
    process.exitCode = await test()
  } else if (command === 'log') {
    showLog()
  } else if (command === 'pack') {
    const file = pack()
    const packaged = packagedApp()
    const real = realPlace(file, packaged)
    say(`The extension is packed: ${real}`)
    if (real !== file) {
      say(`That's its real place: this ran inside the packaged app ${packaged.family}, whose AppData writes Windows keeps apart.`)
    }
    say('In the browser, load it from about:debugging (This Firefox, Load Temporary Add-on: gone at the next restart)')
    say('or install it from about:addons (the gear, Install Add-on From File: it stays).')
  } else {
    say('Use: Browser-Prototype.cmd setup | pack | remove | test [--browser <program>] [--packed] [--visible] [--quick] [--report <folder>] | log [lines]')
    process.exitCode = 2
  }
} catch (error) {
  say(`It didn't work: ${error.message}`)
  process.exitCode = 1
}
