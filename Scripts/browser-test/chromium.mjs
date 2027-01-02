// The browser hand-over's end-to-end test in a Chromium-based browser (Scripts\Test-Browser-Chromium.cmd): the debug test
// copy with headless Edge, which loads the folder the app wrote for such browsers (`extension::write_unpacked`) into a new
// profile. What only Zen does (containers, an answer held at its headers) is `run.mjs`'s.
//
// Usage: node chromium.mjs [--exe <path>] [--browser <path>] [--dir <workDir>] [--screenshots <dir>] [--online] [--keep]
// --online also has Feeds check a real YouTube channel, signed out.

import fs from 'node:fs'
import path from 'node:path'
import { spawn } from 'node:child_process'
import {
  browserDownloads,
  check,
  clearRegistry,
  dataFolder,
  exe,
  expectedExtensionVersion,
  firstExisting,
  flag,
  hasFlag,
  keepFiles,
  killPidTree,
  pause,
  pickedDownloads,
  prepareApp,
  results,
  runFolder,
  say,
  screenshotsDir,
  sha256,
  snapIcons,
  startTestServer,
  stopApp,
  tsundokuDownloads,
  workRoot,
} from './kit.mjs'

const browserExe =
  flag('--browser') ??
  firstExisting([
    'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
    'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
  ])
if (!browserExe) throw new Error('Could not find Edge. Pass --browser <path>.')

/** Tsundoku Dev's ID in Chromium-based browsers (`DEV_CHROMIUM_EXTENSION_ID`), as a debug build ships its extension. */
const extensionId = 'lfkinibhmbmmpmjplfgopfdjnnhbakfk'
const profile = path.join(runFolder, 'chromium-profile')
const online = hasFlag('--online')
let browserPid = null

/** The browser, told what to do through its DevTools pipe: the one way that may load an extension's folder. */
async function openBrowser(env) {
  fs.mkdirSync(path.join(profile, 'Default'), { recursive: true })
  fs.writeFileSync(
    path.join(profile, 'Default', 'Preferences'),
    JSON.stringify({
      download: { default_directory: browserDownloads, prompt_for_download: false },
      // Several downloads from one page, which nobody clicks for real here.
      profile: { default_content_setting_values: { automatic_downloads: 1 } },
    }),
  )
  const browser = spawn(
    browserExe,
    [
      '--headless=new',
      '--remote-debugging-pipe',
      '--enable-unsafe-extension-debugging',
      `--user-data-dir=${profile}`,
      '--window-size=1280,900',
      '--no-first-run',
      // The file host's page of test 6g-2 is the test server's: nothing is asked of the real one.
      '--host-resolver-rules=MAP buzzheavier.com 127.0.0.1',
      'about:blank',
    ],
    { env, stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe'] },
  )
  browserPid = browser.pid
  const [, , , toBrowser, fromBrowser] = browser.stdio
  const waiting = new Map()
  let nextId = 0
  let read = ''
  fromBrowser.setEncoding('utf8')
  fromBrowser.on('data', (part) => {
    const messages = (read + part).split('\0')
    read = messages.pop()
    for (const text of messages) {
      const message = JSON.parse(text)
      const asked = waiting.get(message.id)
      waiting.delete(message.id)
      if (message.error) asked?.reject(new Error(message.error.message))
      else asked?.resolve(message.result)
    }
  })
  const command = (method, params = {}, sessionId = undefined, ms = 30_000) =>
    new Promise((resolve, reject) => {
      const id = (nextId += 1)
      const timer = setTimeout(() => reject(new Error(`No answer from the browser to ${method}`)), ms)
      const done = (settle) => (value) => {
        clearTimeout(timer)
        settle(value)
      }
      waiting.set(id, { resolve: done(resolve), reject: done(reject) })
      toBrowser.write(`${JSON.stringify({ id, method, params, sessionId })}\0`)
    })

  /** A page or worker, to run scripts in. */
  const attach = async (targetId) => {
    const { sessionId } = await command('Target.attachToTarget', { targetId, flatten: true })
    const send = (method, params, ms) => command(method, params, sessionId, ms)
    const evaluate = async (expression, ms) => {
      const answer = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true }, ms)
      if (answer.exceptionDetails) {
        throw new Error(answer.exceptionDetails.exception?.description ?? answer.exceptionDetails.text)
      }
      return answer.result.value
    }
    return { targetId, send, evaluate }
  }
  const targets = async () => (await command('Target.getTargets')).targetInfos
  const open = async (url) => attach((await command('Target.createTarget', { url })).targetId)
  /** The extension's background, started if it sleeps. */
  const background = async () => {
    const until = Date.now() + 15_000
    while (Date.now() < until) {
      const worker = (await targets()).find(({ type, url }) => type === 'service_worker' && url.includes(extensionId))
      if (worker) return attach(worker.targetId)
      await pause(200)
    }
    throw new Error("The extension's background never started.")
  }
  return { command, targets, open, background }
}

async function main() {
  const hardTimer = setTimeout(() => {
    console.error('HARD TIMEOUT EXCEEDED (8 min)')
    cleanUp()
    process.exit(3)
  }, 8 * 60_000)
  hardTimer.unref()

  stopApp()
  clearRegistry()
  fs.mkdirSync(browserDownloads, { recursive: true })
  fs.mkdirSync(pickedDownloads, { recursive: true })
  const app = await prepareApp({ TSUNDOKU_BROWSER_PROFILE: path.join(profile, 'Default') })
  const { invoke, seen, status, queueItems, historyPage, browserFile, waitForSeen, waitForQueue, waitForTorrent } = app
  // Two browsers it knows from before, whose programs are only notes of how they were opened: the PC's own never open.
  const opened = path.join(runFolder, 'opened.txt')
  const known = ['Dia', 'Zen'].map((name) => {
    const opener = path.join(runFolder, `${name}.cmd`)
    fs.writeFileSync(opener, `@echo ${name} %*>> "${opened}"\r\n`)
    return { browser: name, engine: name === 'Dia' ? 'Chromium 159' : 'Firefox 162', extension: '0.6.0', mode: 'on', opener, at: Date.now() - 7_200_000 }
  })
  fs.mkdirSync(path.join(dataFolder, 'browser-extension'), { recursive: true })
  fs.writeFileSync(path.join(dataFolder, 'browser-extension', 'last-connection.json'), JSON.stringify(known))
  const started = await app.start()
  check('1a. The helper is registered and the folder is written', started.helper.kind === 'registered' && fs.existsSync(path.join(started.extension.folder ?? '', 'manifest.json')), JSON.stringify(started.helper))

  // The rows of Settings → Browser ------------------------------------------------------------------------------------

  const inApp = app.cdpEvaluate
  /** Opens it, once the window has drawn itself. Its button says more while an extension is out of date. */
  const showSettings = async () => {
    for (const end = Date.now() + 30_000; Date.now() < end; await pause(300)) {
      for (const button of ['Close', 'Settings', 'Browser & Capture']) {
        await inApp(`[...document.querySelectorAll('button')].find((candidate) => candidate.textContent.trim().startsWith(${JSON.stringify(button)}))?.click()`)
        await pause(400)
      }
      if (await inApp(`Boolean(document.querySelector('#settings-browser ul > li'))`)) break
    }
    await inApp(`document.querySelector('#settings-browser ul')?.scrollIntoView({ block: 'center' })`)
  }
  /** A browser's row, and what a script does with it. */
  const inRow = (name, script) =>
    inApp(`(() => {
      const row = [...document.querySelectorAll('#settings-browser ul > li')].find((candidate) => candidate.querySelector('.font-medium')?.textContent === ${JSON.stringify(name)})
      const press = (says) => { const button = [...row.querySelectorAll('button')].find((candidate) => candidate.textContent.trim() === says); button?.click(); return Boolean(button) }
      ${script}
    })()`)
  /** How the noted browsers were opened, once there are `count` notes. */
  const openings = async (count) => {
    const read = () => (fs.existsSync(opened) ? fs.readFileSync(opened, 'utf8').split(/\r?\n/).map((line) => line.trim()).filter(Boolean) : [])
    for (const end = Date.now() + 8000; Date.now() < end && read().length < count; ) await pause(200)
    return read()
  }
  await showSettings()
  const edgeRow = await inRow('Edge', 'return row?.innerText')
  const zenRow = await inRow('Zen', 'return row?.innerText')
  const diaRow = await inRow('Dia', 'return row?.innerText')
  check(
    '1c. Settings has a row for each browser, with where it stands',
    /Not set up yet[^]*Set Up/.test(edgeRow) && /last connected 2 hours ago/i.test(zenRow) && /install the new file/.test(zenRow) && !/install the new file/.test(diaRow),
    JSON.stringify([edgeRow, zenRow, diaRow]),
  )
  await inRow('Edge', `press('Set Up')`)
  await pause(500)
  await app.snap('rows-set-up')
  const steps = await inRow('Edge', 'return row.innerText')
  check(
    '1d. Set Up unfolds its steps, with its own page and the folder',
    ['edge://extensions', 'Load Unpacked', started.extension.folder, 'Hide Steps', 'Copy Address and Open Edge'].every((part) => steps.includes(part)),
    JSON.stringify(steps),
  )

  // Its clipboard is the PC's: what's put there is only noted.
  await inApp(`navigator.clipboard.writeText = async (text) => { window.copiedText = text }`)
  await inRow('Zen', `row.querySelector('button').click()`)
  await pause(500)
  const edgeAfter = await inRow('Edge', 'return row.innerText')
  const pressedZen = await inRow('Zen', `return press('Open Add-ons Page')`)
  const zenOpened = await openings(1)
  check("1e. Zen's button opens it on its add-ons page, and only one row is unfolded", pressedZen && zenOpened.at(-1) === 'Zen about:addons' && !edgeAfter.includes('Hide Steps'), JSON.stringify(zenOpened))
  await app.snap('rows-zen')
  await inRow('Dia', `row.querySelector('button').click()`)
  await pause(500)
  const pressedDia = await inRow('Dia', `return press('Copy Address and Open Dia')`)
  const diaOpened = await openings(2)
  await pause(300)
  const diaSays = await inRow('Dia', 'return row.innerText')
  const copiedText = await inApp('window.copiedText')
  check(
    "1f. Dia's copies its address and opens it, and says so",
    pressedDia && copiedText === 'dia://extensions' && diaOpened.at(-1) === 'Dia' && diaSays.includes('Address Copied') && diaSays.includes("Paste it in Dia's address bar"),
    JSON.stringify([copiedText, diaOpened, diaSays]),
  )
  const taken = await invoke('links_in_copy', { text: copiedText })
  check("1g. That address isn't a link the clipboard watcher takes", taken.links.length === 0 && taken.magnets.length === 0, JSON.stringify(taken))
  await app.snap('rows-dia')

  const { server, base, files, requests } = await startTestServer()
  const browser = await openBrowser(app.appEnv)
  const loaded = await browser.command('Extensions.loadUnpacked', { path: started.extension.folder })
  check('1b. It loads with the ID the helper knows', loaded.id === extensionId, loaded.id)
  const settings = await browser.open('chrome://extensions/')
  await pause(500)
  await settings.evaluate('chrome.developerPrivate.updateProfileConfiguration({ inDeveloperMode: true })')
  const problems = () =>
    settings.evaluate(`chrome.developerPrivate.getExtensionInfo('${extensionId}').then((info) => JSON.stringify([...info.manifestErrors, ...info.runtimeErrors].map(({ message }) => message)))`)

  const page = await browser.open(`${base}/page/plain.html`)
  await pause(800)
  const go = async (url) => {
    await page.send('Page.navigate', { url })
    await pause(500)
  }
  const click = (url) =>
    page.evaluate(`(() => { const link = document.createElement('a'); link.href = ${JSON.stringify(url)}; document.body.append(link); link.click() })()`)
  const inBackground = async (script) => (await browser.background()).evaluate(script)
  const browserList = async () => JSON.parse(await inBackground(`chrome.downloads.search({}).then((list) => JSON.stringify(list.map(({ filename, state }) => [filename.split('\\\\').pop(), state])))`))
  const saved = (name) => path.join(tsundokuDownloads, '127.0.0.1', name)
  const isSaved = (name) => fs.existsSync(saved(name)) && sha256(fs.readFileSync(saved(name))) === sha256(files[name])
  /** What became of a download, once Tsundoku and the browser are done with it. */
  const outcome = async (name, verdict, state = 'done') => {
    const entry = await waitForSeen(name, (candidate) => candidate.verdict.kind === verdict)
    const item = state ? await waitForQueue(name, (candidate) => candidate.state === state) : null
    return { verdict: entry?.verdict, browser: entry?.browser, state: item?.state ?? null }
  }
  /** Runs a script in the open page beside the extension's own, which can see into its closed layer. */
  const besidePage = (script) =>
    inBackground(`chrome.tabs.query({ url: '${base}/*' }).then(([tab]) =>
      chrome.scripting.executeScript({ target: { tabId: tab.id }, func: () => { ${script} } })).then(([{ result }]) => result)`)

  // Taking downloads -------------------------------------------------------------------------------------------------

  await click(`${base}/file/take-plain.bin`)
  const plain = await outcome('take-plain.bin', 'taken')
  const edge = async () => (await status()).browsers.find(({ name }) => name === 'Edge')
  const connected = await edge()
  check(
    '2a. The browser is connected, by its own name',
    connected.connected && /^Chromium \d+$/.test(connected.last?.engine) && connected.last.extension === expectedExtensionVersion && connected.last.opener === browserExe,
    JSON.stringify(connected),
  )
  check('2b. A download is taken whole', plain.state === 'done' && isSaved('take-plain.bin'), JSON.stringify(plain))
  check("2c. The browser's own is gone, from its folder and its list", (await browserFile('take-plain.bin', false, 3000)) && (await browserList()).length === 0, JSON.stringify(await browserList()))
  const tabStays = await page.evaluate('location.href')
  check('2d. The page stays where it was', tabStays === `${base}/page/plain.html`, tabStays)

  await go(`${base}/set-cookie?value=s3cr3t-session`)
  await click(`${base}/file/take-cookie.bin?expect=s3cr3t-session`)
  const cookie = await outcome('take-cookie.bin', 'taken')
  check("3a. One that needs the browser's sign-in", cookie.state === 'done' && isSaved('take-cookie.bin'), JSON.stringify(cookie))

  await click(`${base}/redirect/slow`)
  const redirected = await outcome('take-redirect.bin', 'taken')
  check('3b. One the site answers late, after a redirect, while the browser holds it', redirected.state === 'done' && isSaved('take-redirect.bin') && !fs.existsSync(path.join(browserDownloads, 'take-redirect.bin')), JSON.stringify(redirected))
  await click(`${base}/file/slow-direct.bin`)
  const late = await outcome('slow-direct.bin', 'taken')
  check('3c. One answered later still, taken from the browser as it downloads', late.state === 'done' && isSaved('slow-direct.bin') && (await browserFile('slow-direct.bin', false, 3000)), JSON.stringify(late))

  await go(`${base}/page/tiny-download.html`)
  const tiny = await outcome('tiny-race.txt', 'adopted')
  check('3d. A link with the download attribute, over before Tsundoku answers, is adopted', tiny.state === 'done' && isSaved('tiny-race.txt') && !fs.existsSync(path.join(browserDownloads, 'tiny-race.txt')), JSON.stringify(tiny))
  await go(`${base}/page/plain.html`)
  await click(`${base}/file/once.bin?once=only-once`)
  const once = await outcome('once.bin', 'adopted')
  check('3e. A link that works once is finished by the browser, then adopted', once.state === 'done' && isSaved('once.bin') && !fs.existsSync(path.join(browserDownloads, 'once.bin')), JSON.stringify(once))
  await click(`${base}/file/swap.zip`)
  const swap = await outcome('swap.zip', 'adopted')
  check('3f. So is one the site shows Tsundoku a check for', swap.state === 'done' && isSaved('swap.zip'), JSON.stringify(swap))

  await browser.command('Browser.setDownloadBehavior', { behavior: 'allow', downloadPath: pickedDownloads })
  await page.evaluate(`(() => { const link = document.createElement('a'); link.href = '/file/picked-attr.txt'; link.download = ''; document.body.append(link); link.click() })()`)
  const picked = await outcome('picked-attr.txt', 'left', null)
  await pause(500)
  check('3g. One saved to a folder picked by hand stays there', picked.verdict?.reason?.kind === 'pickedFolder' && fs.existsSync(path.join(pickedDownloads, 'picked-attr.txt')), JSON.stringify(picked))
  await browser.command('Browser.setDownloadBehavior', { behavior: 'default' })

  await go(`${base}/page/post.html`)
  const post = await outcome('post.bin', 'left', null)
  check('3h. A form is left to the browser', post.verdict?.reason?.kind === 'form' && (await browserFile('post.bin')), JSON.stringify(post))

  // A waiting download asks for the sign-in again when it starts
  const options = await invoke('download_options')
  await invoke('save_download_options', { options: { ...options, atOnce: 1 } })
  await go(`${base}/set-cookie?value=initial-secret`)
  await click(`${base}/file/slow-slot.bin`)
  await pause(400)
  await click(`${base}/file/wait-cookie.bin`)
  await waitForSeen('wait-cookie.bin', (entry) => entry.verdict.kind === 'taken')
  await go(`${base}/set-cookie?value=fresh-rotated`)
  const waited = await outcome('wait-cookie.bin', 'taken')
  check('3i. A waiting one starts with the sign-in as it is then', waited.state === 'done' && isSaved('wait-cookie.bin'), JSON.stringify(waited))

  // The toolbar icon isn't on any page: what the extension gives the browser for it is noted on its way.
  await inBackground(`(() => {
    const setIcon = chrome.action.setIcon.bind(chrome.action)
    globalThis.iconsSet = []
    chrome.action.setIcon = (details) => { globalThis.iconsSet.push(details); return setIcon(details) }
  })()`)
  await click(`${base}/file/icon-slow.bin`)
  await waitForQueue('icon-slow.bin', (item) => item.state === 'downloading' && (item.progress?.percent ?? item.progress?.downloadedBytes ?? 0) > 0)
  await pause(3000)
  const drawnIcons = await inBackground(`(async () => {
    const { imageData } = globalThis.iconsSet.findLast((details) => details.imageData) ?? {}
    const pictures = {}
    for (const [size, data] of Object.entries(imageData ?? {})) {
      const canvas = new OffscreenCanvas(data.width, data.height)
      canvas.getContext('2d').putImageData(data, 0, 0)
      const bytes = new Uint8Array(await (await canvas.convertToBlob()).arrayBuffer())
      pictures[size] = 'data:image/png;base64,' + btoa(String.fromCharCode(...bytes))
    }
    // Just right of the top's middle, where the ring starts to fill.
    const top = imageData?.[32] ? [...imageData[32].data.slice((32 + 17) * 4, (32 + 17) * 4 + 3)] : null
    return { pictures, top }
  })()`)
  snapIcons('chromium', drawnIcons.pictures)
  check("3j. The toolbar icon's ring fills while it downloads, drawn at each size", Object.keys(drawnIcons.pictures).join() === '16,20,24,32,40,48' && drawnIcons.top?.join() === '121,180,218', JSON.stringify([Object.keys(drawnIcons.pictures), drawnIcons.top]))
  await waitForQueue('icon-slow.bin', (item) => item.state === 'done')
  await pause(800)
  const iconAfter = await inBackground(`globalThis.iconsSet.at(-1)?.path ?? null`)
  check('3k. Its own icon is back once nothing downloads', iconAfter?.['32'] === 'icon-32.png', JSON.stringify(iconAfter))
  await invoke('save_download_options', { options })

  // Torrents ---------------------------------------------------------------------------------------------------------

  await click(`${base}/download.php?id=42&expect=fresh-rotated`)
  check('4a. A torrent goes to Torrents', Boolean(await waitForTorrent(({ name }) => name === 'Tracker Chunked Release')))
  await click(`${base}/file/once.torrent?once=torrent-once`)
  check('4b. One the browser had to finish too, and its file is gone', Boolean(await waitForTorrent(({ name }) => name === 'Adopted OneTime Torrent')) && (await browserFile('once.torrent', false)))
  await go(`${base}/page/magnet.html`)
  await page.evaluate(`document.getElementById('mag').click()`)
  check('4c. A magnet link too', Boolean(await waitForTorrent(({ name }) => name === 'Clicked Magnet')))

  // Rules, Leave and Alt+click ---------------------------------------------------------------------------------------

  const rules = await invoke('folder_rules')
  const pageRule = (name, takeBrowser) => ({
    id: '',
    name: `${name} Test Page`,
    enabled: true,
    manual: false,
    conditions: [{ field: 'page', operator: 'contains', value: `/page/${name}-by-rule.html`, caseSensitive: false, join: 'all' }],
    folder: '',
    fileName: '',
    missingValues: 'standIn',
    presetId: null,
    downloadRightAway: null,
    unpack: null,
    takeBrowser,
  })
  await invoke('save_folder_rules', { rules: [...rules, pageRule('leave', false)] })
  await go(`${base}/page/leave-by-rule.html`)
  await click(`${base}/file/leave-me.bin`)
  const left = await outcome('leave-me.bin', 'left', null)
  check('5a. A rule on the page it came from leaves it to the browser', left.verdict?.reason?.kind === 'rule' && (await browserFile('leave-me.bin')), JSON.stringify(left))
  await page.evaluate(`(() => { const link = document.createElement('a'); link.href = '/file/rule-take.bin'; link.target = '_blank'; document.body.append(link); link.click() })()`)
  const newTab = await outcome('rule-take.bin', 'left', null)
  check('5b. So does it when the link opens a tab of its own', newTab.verdict?.reason?.kind === 'rule' && (await browserFile('rule-take.bin')), JSON.stringify(newTab))
  await invoke('save_folder_rules', { rules })

  await go(`${base}/page/plain.html`)
  const altClick = (url, shiftKey) =>
    page.evaluate(`(() => {
      const link = document.createElement('a')
      link.href = ${JSON.stringify(url)}
      document.body.append(link)
      link.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, altKey: true, shiftKey: ${shiftKey} }))
      link.click()
    })()`)
  await altClick(`${base}/file/alt-bypass.bin`, false)
  const bypassed = await outcome('alt-bypass.bin', 'left', null)
  check('5c. Alt+click leaves one to the browser', bypassed.verdict?.reason?.kind === 'bypassed' && (await browserFile('alt-bypass.bin')), JSON.stringify(bypassed))
  await click(`${base}/file/take-plain.bin`)
  const again = await outcome('take-plain.bin', 'duplicate', null)
  check('5d. One downloaded before waits in Pending', again.verdict?.kind === 'duplicate', JSON.stringify(again))

  const chooseTake = async (label) => {
    await showSettings()
    await app.cdpEvaluate(`[...document.querySelectorAll('#settings-browser label')].find((row) => row.querySelector('.font-medium')?.textContent === ${JSON.stringify(label)})?.querySelector('input[type="radio"]').click()`)
    await pause(500)
  }
  await chooseTake('Leave')
  await click(`${base}/file/plain.bin`)
  const looked = await outcome('plain.bin', 'wouldTake', null)
  check('5e. With Leave chosen, it only looks', (await status()).take === 'leave' && looked.verdict?.kind === 'wouldTake' && (await browserFile('plain.bin')), JSON.stringify(looked))
  await chooseTake('Take')

  // Sending and marks ------------------------------------------------------------------------------------------------

  await go(`${base}/page/send-me.html`)
  /** The extension's popup in a tab of its own, with the page still the one in front. */
  const openPopup = async () => {
    const popup = await browser.open(`chrome-extension://${extensionId}/popup.html`)
    await pause(1500)
    await browser.command('Target.activateTarget', { targetId: page.targetId })
    return popup
  }
  const popup = await openPopup()
  const popupShows = await popup.evaluate(`document.body.innerText`)
  check('6a. The popup opens and is connected', !/isn't running|didn't answer/i.test(popupShows) && popupShows.length > 40, JSON.stringify(popupShows.slice(0, 160)))
  // The gear opens the options page from any tab of the popup, here from Downloads.
  await popup.evaluate(`(document.getElementById('tab-downloads').click(), document.getElementById('open-options').click())`)
  let openedOptions = null
  for (const until = Date.now() + 10_000; Date.now() < until && !openedOptions; await pause(200)) {
    openedOptions = (await browser.targets()).find(({ type, url }) => type === 'page' && url.includes(`${extensionId}/options.html`))
  }
  check('6a-2. The gear opens the options from the Downloads tab', Boolean(openedOptions), openedOptions?.url)
  if (openedOptions) await browser.command('Target.closeTarget', { targetId: openedOptions.targetId })
  await browser.command('Target.activateTarget', { targetId: page.targetId })
  const sent = await popup.evaluate(`browser.runtime.sendMessage({ type: 'sendPage' })`)
  await waitForSeen('send-me.html', (entry) => entry.verdict.kind === 'sent')
  const listed = await invoke('look_for_page_files', { link: `${base}/page/send-me.html` }).catch(String)
  check('6b. Send This Page brings what the page shows', sent?.outcome === 'pending' && listed?.fromBrowser === true && listed.items.map(({ name }) => name).join() === 'listed.zip,late.7z', JSON.stringify([sent, listed?.items]))
  await browser.command('Target.closeTarget', { targetId: popup.targetId })

  const optionsPage = await browser.open(`chrome-extension://${extensionId}/options.html`)
  await pause(600)
  await optionsPage.evaluate(`(async () => {
    document.getElementById('restyle-enabled').click()
    document.querySelector('input[name="restyleLinks"][value="tint"]').click()
    await new Promise((resolve) => setTimeout(resolve, 500))
  })()`)
  await browser.command('Target.closeTarget', { targetId: optionsPage.targetId })
  await click(`${base}/file/pasted-direct.zip`)
  await outcome('pasted-direct.zip', 'taken')
  await invoke('add_pending_links', { links: [`${base}/file/marks-waiting.zip`], packageId: null })
  await go(`${base}/page/marks.html`)
  const marksOnPage = () =>
    besidePage(`
      const layer = chrome.dom.openOrClosedShadowRoot(document.querySelector('[data-tsundoku-restyle-overlay-host]') ?? document.body)
      return {
        layers: document.querySelectorAll('[data-tsundoku-restyle-overlay-host]').length,
        shown: layer ? layer.querySelectorAll('.item[data-visible="1"]').length : 0,
        added: document.getElementById('added')?.getAttribute('data-tsundoku-state') ?? null,
        states: Object.fromEntries(['done', 'waiting', 'none'].map((id) => [id, document.getElementById(id).getAttribute('data-tsundoku-state')])),
      }`)
  const waitForMarks = async (holds) => {
    let read = null
    for (const until = Date.now() + 15_000; Date.now() < until; await pause(300)) {
      read = await marksOnPage().catch(String)
      if (holds(read)) break
    }
    return read
  }
  const marked = await waitForMarks((read) => read.states?.waiting === 'pending' && read.shown > 0)
  check(
    '6c. The page marks what Tsundoku has, a file taken from the browser too',
    marked.states?.waiting === 'pending' && marked.states.done === 'downloaded' && marked.shown > 0 && marked.states.none === null,
    JSON.stringify(marked),
  )

  const shownOnPage = async (expected) => {
    let read = null
    for (const until = Date.now() + 10_000; Date.now() < until && read !== expected; await pause(250)) {
      read = await page.evaluate(`['none', 'pic', 'waiting', 'unread'].filter((id) => document.getElementById(id)?.getClientRects().length > 0).join()`)
    }
    return read
  }
  // What the browser downloads is known by its own link and by the page it came from, and this one links to both.
  const popupCounts = await openPopup()
  // Opened again with the page in front, as it asks about the tab that is.
  await popupCounts.evaluate(`location.reload()`)
  let counted = ''
  for (const until = Date.now() + 10_000; Date.now() < until && !counted; await pause(250)) {
    counted = await popupCounts
      .evaluate(`document.getElementById('restyle-hide-row').hidden ? '' : document.getElementById('restyle-work-count').textContent`)
      .catch(() => '')
  }
  check('6d. The popup counts the works of the page that are downloaded', counted === '2 of 4 Already Downloaded', counted)
  await popupCounts.evaluate(`document.getElementById('restyle-hide-site').click()`)
  const hidden = await shownOnPage('none,waiting')
  check('6e. Its switch hides those, and only those', hidden === 'none,waiting', hidden)
  await go('about:blank')
  await go(`${base}/page/marks.html`)
  const nextTime = await shownOnPage('none,waiting')
  await pause(1500)
  const recounted = await popupCounts.evaluate(`document.getElementById('restyle-work-count').textContent`)
  check('6f. It stays on for the site, and what is hidden still counts', nextTime === 'none,waiting' && recounted === counted, JSON.stringify([nextTime, recounted]))
  await browser.command('Target.closeTarget', { targetId: popupCounts.targetId })
  const sitesPage = await browser.open(`chrome-extension://${extensionId}/options.html`)
  await pause(600)
  const sites = await sitesPage.evaluate(`(() => { const list = document.getElementById('hide-sites-list'); const says = list.innerText; list.querySelector('button')?.click(); return says })()`)
  await pause(400)
  const back = await shownOnPage('none,pic,waiting,unread')
  check('6g. The options list the site, and Show brings everything back', /127\.0\.0\.1/.test(sites) && back === 'none,pic,waiting,unread', JSON.stringify([sites, back]))

  // The blacklist has sites of its own, and hides everywhere else.
  const choose = (mode) => sitesPage.evaluate(`document.querySelector('input[name="restyleHideMode"][value="${mode}"]').click()`)
  const sitesListed = async () => {
    await pause(400)
    return sitesPage.evaluate(`document.getElementById('hide-sites-list').innerText + ' | ' + document.getElementById('add-hide-site').innerText`)
  }
  const addSite = () =>
    sitesPage.evaluate(`(() => { document.getElementById('hide-site-input').value = '127.0.0.1'; document.getElementById('add-hide-site').click() })()`)
  await choose('blacklist')
  const everywhere = await shownOnPage('none,waiting')
  const emptyBlacklist = await sitesListed()
  check('6g1. The blacklist starts empty and hides everywhere', everywhere === 'none,waiting' && emptyBlacklist === 'Hidden on every site. | Show on Site', JSON.stringify([everywhere, emptyBlacklist]))
  await addSite()
  const excepted = await shownOnPage('none,pic,waiting,unread')
  const blacklisted = await sitesListed()
  check('6g2. Its sites show everything', excepted === 'none,pic,waiting,unread' && /127\.0\.0\.1/.test(blacklisted), JSON.stringify([excepted, blacklisted]))
  const switchPage = await openPopup()
  await switchPage.evaluate(`location.reload()`)
  await pause(2000)
  const switchedOff = await switchPage.evaluate(`document.getElementById('restyle-hide-site').checked`)
  await switchPage.evaluate(`document.getElementById('restyle-hide-site').click()`)
  const hiddenAgain = await shownOnPage('none,waiting')
  await browser.command('Target.closeTarget', { targetId: switchPage.targetId })
  const emptied = await sitesListed()
  check("6g3. The popup's switch takes the site off the blacklist", switchedOff === false && hiddenAgain === 'none,waiting' && emptied === emptyBlacklist, JSON.stringify([switchedOff, hiddenAgain, emptied]))
  await addSite()
  await choose('whitelist')
  const whitelisted = await sitesListed()
  const siteCounts = await sitesPage.evaluate(`['whitelist', 'blacklist'].map((mode) => document.getElementById('hide-' + mode + '-count').textContent).join()`)
  const shownAgain = await shownOnPage('none,pic,waiting,unread')
  check('6g4. The whitelist never took its sites', whitelisted === 'Nothing is hidden anywhere. | Hide on Site' && siteCounts === '0,1' && shownAgain === 'none,pic,waiting,unread', JSON.stringify([whitelisted, siteCounts, shownAgain]))
  await browser.command('Target.closeTarget', { targetId: sitesPage.targetId })

  // A file host's page, turned on in the options. Copy Link isn't tried: the clipboard here may be the PC's.
  const hostsPage = await browser.open(`chrome-extension://${extensionId}/options.html`)
  await pause(600)
  await hostsPage.evaluate(`document.getElementById('host-pages-on').click()`)
  await pause(400)
  await browser.command('Target.closeTarget', { targetId: hostsPage.targetId })
  const sentLinks = async () => (await invoke('pending_links')).filter((link) => link.link.includes('tab0sent0file'))
  await go(`http://buzzheavier.com:${new URL(base).port}/tab0sent0file`)
  for (const until = Date.now() + 10_000; Date.now() < until && (await sentLinks()).length === 0; ) await pause(300)
  const sentFromPage = (await sentLinks()).length
  await pause(1000)
  await page.evaluate(`document.getElementById('get').click()`)
  const joined = await waitForQueue('host-page.bin', (item) => item.state === 'done')
  check("6g-2. A file host's page sends its link, and its download takes that link's place", sentFromPage === 1 && joined?.state === 'done' && (await sentLinks()).length === 0, JSON.stringify([sentFromPage, joined?.state, (await sentLinks()).length]))

  const startsPage = await browser.open(`chrome-extension://${extensionId}/options.html`)
  await pause(600)
  await startsPage.evaluate(`document.querySelector('#host-pages-form input[data-start="buzzheavier"]').click()`)
  await pause(400)
  await browser.command('Target.closeTarget', { targetId: startsPage.targetId })
  for (const id of ['tab0start0file', 'tab0click0file']) {
    await go(`http://buzzheavier.com:${new URL(base).port}/${id}`)
    const startedAlone = await waitForQueue(`${id}.bin`, (item) => item.state === 'done', 25_000)
    await pause(1000)
    const left = (await invoke('pending_links')).filter((link) => link.link.includes(id)).length
    check(`6g-3. Past its check, a page's download starts by itself (${id})`, startedAlone?.state === 'done' && left === 0, JSON.stringify([startedAlone?.state, left]))
  }

  // Files whose links stay marked once their page is opened again.
  await go(`${base}/page/files.html`)
  for (const [id, name] of [['taken', 'marks-taken.zip'], ['moved', 'marks-moved.bin']]) {
    await page.evaluate(`document.getElementById('${id}').click()`)
    await outcome(name, 'taken')
  }
  // Not through about:blank: the extension closes an empty tab a download leaves.
  await go(`${base}/page/plain.html`)
  await go(`${base}/page/files.html`)
  let fileMarks = null
  for (const until = Date.now() + 10_000; Date.now() < until && !(fileMarks?.taken && fileMarks.moved); await pause(300)) {
    fileMarks = await page.evaluate(`Object.fromEntries(['taken', 'moved', 'fifth', 'front'].map((id) => [id, document.getElementById(id)?.getAttribute('data-tsundoku-state') ?? null]))`)
  }
  check(
    "6h. Once its page is opened again, a file's link is marked, also one that redirects, and not the front page",
    fileMarks?.taken === 'downloaded' && fileMarks.moved === 'downloaded' && fileMarks.fifth === null && fileMarks.front === null,
    JSON.stringify(fileMarks),
  )

  // Videos -----------------------------------------------------------------------------------------------------------

  await go(`${base}/page/plain.html`)
  await page.evaluate(`fetch('/video/master.m3u8').then((answer) => answer.text())`)
  await pause(1200)
  const popupAgain = await openPopup()
  const videos = async () => (await popupAgain.evaluate(`browser.runtime.sendMessage({ type: 'state' })`)).streams
  const found = await videos()
  check('7a. A video of the page is found, with its best quality', found.length === 1 && found[0].kind === 'hls' && found[0].resolution === '1080p', JSON.stringify(found))
  await browser.command('Target.closeTarget', { targetId: popupAgain.targetId })

  // The background asleep, then a newer version ----------------------------------------------------------------------

  const sleep = async () => {
    const worker = (await browser.targets()).find(({ type, url }) => type === 'service_worker' && url.includes(extensionId))
    if (worker) await browser.command('Target.closeTarget', { targetId: worker.targetId })
    await pause(1000)
  }
  await sleep()
  const asleep = !(await browser.targets()).some(({ type, url }) => type === 'service_worker' && url.includes(extensionId))
  await click(`${base}/file/small-rule.bin`)
  const woken = await outcome('small-rule.bin', 'taken')
  check('8a. A download wakes it', asleep && woken.state === 'done' && isSaved('small-rule.bin'), JSON.stringify([asleep, woken]))
  await sleep()
  const popupLast = await openPopup()
  const kept = (await popupLast.evaluate(`browser.runtime.sendMessage({ type: 'state' })`)).streams
  check('8b. It still knows the videos it found before', kept.length === 1 && kept[0].resolution === '1080p', JSON.stringify(kept))
  await browser.command('Target.closeTarget', { targetId: popupLast.targetId })

  check('8z. The extension has nothing to report', (await problems()) === '[]', await problems())

  // An older one is loaded, then the folder has the newer: as when Tsundoku is updated while the browser is open.
  const manifestFile = path.join(started.extension.folder, 'manifest.json')
  const newer = fs.readFileSync(manifestFile, 'utf8')
  await go('about:blank')
  fs.writeFileSync(manifestFile, newer.replace(`"version": "${expectedExtensionVersion}"`, '"version": "0.0.1"'))
  await inBackground('chrome.runtime.reload()').catch(() => null)
  await pause(2000)
  const version = () => inBackground('chrome.runtime.getManifest().version').catch(() => null)
  const older = await version()
  fs.writeFileSync(manifestFile, newer)
  await go(`${base}/page/marks.html`)
  let now = older
  for (const until = Date.now() + 20_000; Date.now() < until && now !== expectedExtensionVersion; await pause(300)) now = await version()
  await waitForMarks((read) => read.shown > 0)
  await page.evaluate(`document.body.insertAdjacentHTML('beforeend', '<p><a id="added" href="/file/marks-waiting.zip">Added since</a></p>')`)
  const goesOn = await waitForMarks((read) => read.added === 'pending')
  check('8c. Once its folder has a newer version it loads it, and the open pages go on', older === '0.0.1' && now === expectedExtensionVersion && goesOn.added === 'pending' && goesOn.layers === 1, JSON.stringify([older, now, goesOn]))

  stopApp()
  await pause(1500)
  await go(`${base}/page/plain.html`)
  await click(`${base}/file/bundle.zip`)
  const restarted = await outcome('bundle.zip', 'taken')
  check('8d. With Tsundoku closed, a download starts it', restarted.state === 'done' && fs.existsSync(saved('hello-from-zip.txt')), JSON.stringify(restarted))

  // Its sign-ins -----------------------------------------------------------------------------------------------------

  await go(`${base}/set-cookie?value=members-secret&keep`)
  const members = `${base}/page/members.html`
  const preview = () => invoke('fetch_preview', { link: members, onProgress: '__CHANNEL__:0' }, 60_000).catch((error) => error.message)
  const unsigned = await preview()
  const beforeAsked = requests.filter(({ path: asked, session }) => asked === '/page/members.html' && session === 'members-secret').length
  await invoke('save_download_options', { options: { ...options, cookiesBrowser: 'edge' } })
  const signedIn = await preview()
  check("9a. Picked in Settings, its sign-in opens a members' page, which nothing else does", unsigned?.kind !== 'video' && beforeAsked === 0 && signedIn?.kind === 'video', JSON.stringify([unsigned?.kind ?? 'refused', signedIn?.kind ?? signedIn]))
  await invoke('save_download_options', { options })

  await go(members)
  const sender = await openPopup()
  await sender.evaluate(`browser.runtime.sendMessage({ type: 'sendPage' })`)
  await browser.command('Target.closeTarget', { targetId: sender.targetId })
  let sentLink = null
  for (const until = Date.now() + 40_000; Date.now() < until && !['ready', 'failed'].includes(sentLink?.state); await pause(400)) {
    sentLink = (await invoke('pending_links')).find(({ link }) => link === members) ?? null
  }
  check('9b. A page sent from it brings that sign-in, for that link only', sentLink?.state === 'ready' && sentLink.cookieSource?.browser === 'edge' && (await invoke('download_options')).cookiesBrowser !== 'edge', JSON.stringify([sentLink?.state, sentLink?.cookieSource, sentLink?.error]))

  // A creator followed with that sign-in, and the browser picked for the whole site
  const feed = `${base}/page/members-feed.xml`
  const follow = async (url, kind, name, siteName) => {
    const { id } = await invoke('add_watched_source', {
      source: {
        url,
        kind,
        name,
        customName: null,
        siteName,
        thumbnailUrl: null,
        items: [],
        first: { kind: 'fromNow' },
        folder: null,
        presetId: null,
        cookieSource: { browser: 'edge' },
        resolvedCookies: null,
      },
    })
    return id
  }
  const followed = await follow(feed, 'playlist', "Members' Feed", '127.0.0.1')
  const channel = online ? await follow('https://www.youtube.com/@NASA/videos', 'channel', 'NASA', 'YouTube') : null
  await invoke('save_download_options', { options: { ...options, siteCookieSources: { '127.0.0.1': { browser: 'edge' } } } })

  await browser.command('Browser.close').catch(() => null)
  await pause(2000)
  const closed = await edge()
  await invoke('add_to_queue', { video: signedIn?.video, presetId: (await invoke('presets_overview')).presets[0].id, overwrite: false, options: { folder: null, ruleId: null, password: null, cookieSource: { browser: 'edge' } } }).catch((error) => say(`   ${error.message}`))
  const isMembers = (item) => item.video.url.includes('/page/members.html') || item.video.url.includes('/video/members.mp4')
  const membersItem = async (ready, ms = 40_000) => {
    let item = null
    for (const until = Date.now() + ms; Date.now() < until; await pause(300)) {
      item = (await queueItems()).find(isMembers) ?? null
      if (item && ready(item)) break
    }
    return item
  }
  const waitsForIt = await membersItem((item) => item.hold?.kind === 'browserClosed')
  check('9c. With the browser closed, a download that uses its sign-in waits for it', closed.connected === false && waitsForIt?.state === 'waiting' && waitsForIt.hold?.kind === 'browserClosed' && waitsForIt.hold.browser === 'Edge', JSON.stringify([closed.connected, waitsForIt?.state, waitsForIt?.hold, waitsForIt?.error]))
  const later = `${base}/page/members-too.html`
  const until = async (read, holds, ms = 40_000) => {
    let value = null
    for (const end = Date.now() + ms; Date.now() < end; await pause(300)) {
      value = (await read()) ?? null
      if (value && holds(value)) break
    }
    return value
  }
  const laterLink = async () => (await invoke('pending_links')).find(({ link }) => link === later)
  const source = async (wanted = followed) => (await invoke('watched_sources')).find(({ id }) => id === wanted)
  const isClosed = (error) => error?.kind === 'browserClosed' && error.browser === 'Edge'
  await invoke('add_pending_links', { links: [later], packageId: null })
  const { lastCheckedAt: checkedBefore } = await source()
  await pause(1100)
  await invoke('check_watched_source', { id: followed })
  if (online) await invoke('check_watched_source', { id: channel })
  const channelWaits = online ? await until(() => source(channel), ({ lastError }) => lastError !== null) : null
  const linkWaits = await until(laterLink, ({ error }) => error !== null)
  const checkWaits = await until(source, ({ lastError }) => lastError !== null)
  const askedMeanwhile = requests.filter(({ path: asked }) => asked === '/page/members-too.html' || asked === '/page/members-feed.xml').length
  check('9d. So does a link in Pending, without trying the site', isClosed(linkWaits?.error) && askedMeanwhile === 0, JSON.stringify([linkWaits?.state, linkWaits?.error, askedMeanwhile]))
  check("9e. And a check in Feeds, which doesn't count as made", isClosed(checkWaits?.lastError) && checkWaits.lastCheckedAt === checkedBefore, JSON.stringify([checkWaits?.lastError, checkedBefore, checkWaits?.lastCheckedAt]))
  // One for Dia too, whose program is only a note here
  const siteFrom = (browser) => invoke('save_download_options', { options: { ...options, siteCookieSources: { '127.0.0.1': { browser } } } })
  await siteFrom('dia')
  const fromDia = `${base}/page/plain.html?from-dia`
  await invoke('add_pending_links', { links: [fromDia], packageId: null })
  await until(async () => (await invoke('pending_links')).find(({ link }) => link === fromDia), ({ error }) => error !== null)
  const showView = async (name) => {
    await inApp(`[...document.querySelectorAll('header button, nav button')].find((button) => button.textContent.trim().startsWith(${JSON.stringify(name)}))?.click()`)
    await pause(700)
  }
  /** What a view says something waits for, with its button. */
  const waitingMessages = () => inApp(`[...document.querySelectorAll('main .fui-status-message')].map((message) => message.innerText.split(/\\s+/).join(' ').trim())`)
  const says = {}
  for (const view of ['Downloads', 'Pending', 'Feeds']) {
    await showView(view)
    // In a list, as a picture only says it in its hover text and its menu
    if (view === 'Downloads') await inApp(`document.querySelector('[role="radio"][aria-label="List"]')?.click()`)
    await pause(500)
    says[view] = [...(await waitingMessages()), ...(await inApp(`[...document.querySelectorAll('main .fui-badge')].map((badge) => badge.textContent)`))]
  }
  check(
    '9e-2. Each says why it waits, with a button that opens the browser',
    says.Pending.includes('Open Dia to read this link: it uses your sign-in there. Open Dia') &&
      says.Pending.includes('Open Edge to read this link: it uses your sign-in there. Open Edge') &&
      says.Feeds.includes('Open Edge to check this source: it uses your sign-in there. Open Edge') &&
      says.Downloads.includes('Open Edge to continue this download: it uses your sign-in there. Open Edge') &&
      Object.values(says).every((parts) => parts.includes('Waiting for Edge')),
    JSON.stringify(says),
  )
  await showView('Pending')
  const openingsBefore = (await openings(2)).length
  await inApp(`[...document.querySelectorAll('main .fui-status-message button')].find((button) => button.textContent.trim() === 'Open Dia')?.click()`)
  const openedForLink = await openings(openingsBefore + 1)
  check('9e-3. Open Dia opens it', openedForLink.length === openingsBefore + 1 && openedForLink.at(-1) === 'Dia', JSON.stringify(openedForLink))
  await siteFrom('edge')
  if (screenshotsDir) {
    for (const [tab, name] of [['Downloads', 'waiting-downloads'], ['Pending', 'waiting-pending'], ['Feeds', 'waiting-feeds']]) {
      await app.cdpEvaluate(`[...document.querySelectorAll('header button, nav button')].find((button) => button.textContent.trim().startsWith(${JSON.stringify(tab)}))?.click()`)
      await pause(700)
      await app.snap(name)
    }
  }

  const reopened = await openBrowser(app.appEnv)
  const goesOnAlone = await membersItem((item) => item.state === 'done', 60_000)
  check('9f. Once the browser is open, the download goes on by itself', goesOnAlone?.state === 'done', JSON.stringify([goesOnAlone?.state, goesOnAlone?.hold, goesOnAlone?.error, (await reopened.targets()).map(({ type }) => type)]))

  const linkGoesOn = await until(laterLink, ({ state }) => state === 'ready')
  check('9g. The link too', linkGoesOn?.state === 'ready' && linkGoesOn.error === null, JSON.stringify([linkGoesOn?.state, linkGoesOn?.error]))
  // Tsundoku can't follow a feed of the test's own, only a few real sites: it goes as far as reading it.
  const checkGoesOn = await until(source, ({ lastError, checking }) => !checking && !isClosed(lastError))
  const feedRead = requests.filter(({ path: asked, session, status: answered }) => asked === '/page/members-feed.xml' && session === 'members-secret' && answered === 200).length
  check('9h. And the check in Feeds, with the sign-in', !isClosed(checkGoesOn?.lastError) && checkGoesOn.lastCheckedAt > checkedBefore && feedRead > 0, JSON.stringify([checkGoesOn?.lastError, checkGoesOn?.lastCheckedAt, feedRead]))

  if (online) {
    const channelRead = await until(() => source(channel), ({ lastError, newItems }) => lastError === null && newItems.length > 0, 90_000)
    check('9i. A real channel too, whose new videos it finds', isClosed(channelWaits?.lastError) && channelRead?.lastError === null && channelRead.newItems.length > 0, JSON.stringify([channelWaits?.lastError, channelRead?.lastError, channelRead?.newItems?.length]))
  }

  say(`   (${(await queueItems()).length} downloads, ${(await historyPage()).videos.length} in History, ${(await seen()).length} seen)`)
  server.closeAllConnections()
  server.close()
  stopApp()

  const written = [path.join(dataFolder, 'settings.json'), ...fs.globSync(path.join(dataFolder, '{logs/**/*,*.db*,accounts/**/*}'))].filter((file) => fs.statSync(file).isFile())
  const leaks = written.filter((file) => fs.readFileSync(file).includes('members-secret'))
  check('9j. Tsundoku keeps no sign-in: not in its settings, database, logs or accounts', written.length > 3 && leaks.length === 0, `${written.length} files; ${leaks.map((file) => path.basename(file)).join()}`)
}

function cleanUp() {
  killPidTree(browserPid)
  stopApp()
  clearRegistry()
  if (!keepFiles) fs.rmSync(workRoot, { recursive: true, force: true, maxRetries: 5, retryDelay: 250 })
}

say(`Testing ${path.basename(exe)} with ${path.basename(browserExe)}.`)
main()
  .catch((error) => {
    console.error(error)
    process.exitCode = 2
  })
  .finally(() => {
    cleanUp()
    const failed = results.filter(({ ok }) => !ok)
    say(`\n${results.length - failed.length} of ${results.length} passed.`)
    process.exitCode ||= failed.length ? 1 : 0
    process.exit()
  })
