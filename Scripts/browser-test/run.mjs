// App-level browser hand-over end-to-end self-test (Scripts\Test-Browser.cmd):
// Runs the debug test copy (identifier io.github.fuzen777.tsundoku.browsertest) + headless Zen on a fresh isolated
// profile & data directory, verifying Steps 1–4, Rules, Downloaded Before, Alt+click / Shift+Alt+click, Send Link,
// live OtherCopy / Repair Connection, Clear Seen, pasted direct HTTP file links, privacy, and light/dark UI screenshots.
//
// Usage: node run.mjs [--exe <path>] [--zen <path>] [--screenshots <dir>] [--dir <workDir>] [--keep]
//   [--file-page <a Buzzheavier file's link, which Tsundoku asks the site for once>]

import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { spawn } from 'node:child_process'
import { control, freePort } from './marionette.mjs'
import {
  FILE_PAGE_TITLE,
  browserDownloads,
  check,
  clearRegistry,
  dataFolder,
  expectedExtensionVersion,
  firstExisting,
  flag,
  host,
  keepFiles,
  killPidTree,
  pause,
  pickedDownloads,
  prepareApp,
  readRegistryDefault,
  registryKey,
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
  writeRegistryDefault,
} from './kit.mjs'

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

const profile = path.join(runFolder, 'profile')
/** A debug build ships Tsundoku Dev's extension (`DEV_EXTENSION_ID`). */
const extensionId = 'tsundoku-dev@fuzen777'

let spawnedZenPid = null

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
    clearRegistry()
    if (previousRegistry !== null) writeRegistryDefault(registryKey, previousRegistry)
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
  clearRegistry()

  fs.mkdirSync(browserDownloads, { recursive: true })
  fs.mkdirSync(pickedDownloads, { recursive: true })
  fs.mkdirSync(profile, { recursive: true })
  if (screenshotsDir) fs.mkdirSync(screenshotsDir, { recursive: true })

  const {
    appEnv,
    start,
    cdpEvaluate,
    invoke,
    seen,
    status,
    queueItems,
    historyPage,
    browserFile,
    waitForSeen,
    waitForQueue,
    waitForTorrent,
    snap,
  } = await prepareApp({ TSUNDOKU_BROWSER_PROFILE: profile })

  const started = await start()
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
    // The file host's page of test 30 is the test server's: nothing is asked of the real one.
    'network.dns.localDomains': 'buzzheavier.com,www.mediafire.com',
    // Copy Link's permission is given without the browser's question, which a headless one can't show.
    'extensions.webextOptionalPermissionPrompts': false,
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

    // 3b. A site that sends an empty name: the end of its address, as the browser names it
    await click(`${testServer.base}/file/nameless.exe`)
    const namelessSeen = await waitForSeen('nameless.exe', (e) => e.verdict.kind === 'taken')
    const namelessItem = await waitForQueue('nameless.exe', (i) => i.state === 'done')
    check(
      '3b. An empty name from the site: named after its address',
      namelessSeen?.verdict.kind === 'taken' && path.basename(namelessItem?.result?.filePath ?? '') === 'nameless.exe',
      JSON.stringify(namelessItem?.result),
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
      const gearReply = await remote.send('WebDriver:ExecuteAsyncScript', {
        script: `
          const [done] = arguments;
          (async () => {
            const before = new Set((await browser.tabs.query({})).map((tab) => tab.id));
            document.getElementById('tab-downloads').click();
            document.getElementById('open-options').click();
            for (let tries = 0; tries < 50; tries++) {
              const opened = (await browser.tabs.query({})).find((tab) => !before.has(tab.id) && tab.url.endsWith('/options.html'));
              if (opened) {
                await browser.tabs.remove(opened.id);
                return done(opened.url);
              }
              await new Promise((r) => setTimeout(r, 200));
            }
            done(null);
          })().catch((e) => done(String(e)));
        `,
        args: [],
      })
      const gearOpened = gearReply?.value ?? gearReply
      check('24a-0. The gear opens the options from the Downloads tab', String(gearOpened).endsWith('/options.html'), JSON.stringify(gearOpened))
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
      await invoke('add_pending_links', { links: [`${testServer.base}/file/marks-waiting.zip`], packageId: null })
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
      /** The extension's icon in the toolbar, by size, as the browser holds it. */
      const toolbarIcon = async () => {
        await remote.send('Marionette:SetContext', { value: 'chrome' })
        const icon = await remote.send('WebDriver:ExecuteScript', {
          script: `
            const { ExtensionParent } = ChromeUtils.importESModule('resource://gre/modules/ExtensionParent.sys.mjs')
            const { extension } = WebExtensionPolicy.getByID(arguments[0])
            return ExtensionParent.apiManager.global.browserActionFor(extension).action.getProperty(null, 'icon')
          `,
          args: [extensionId],
        })
        await remote.send('Marionette:SetContext', { value: 'content' })
        return icon.value
      }
      const ringIcon = await toolbarIcon()
      snapIcons('zen', ringIcon)
      check(
        "27d-2. The toolbar icon's ring fills too, drawn at each size",
        Object.keys(ringIcon ?? {}).join() === '16,20,24,32,40,48' && Object.values(ringIcon).every((url) => url.startsWith('data:image/png')),
        JSON.stringify(ringIcon).slice(0, 300),
      )
      const slowItem = (await queueItems()).find((item) => item.video.title === 'marks-slow.bin')
      if (slowItem) await invoke('stop_download', { id: slowItem.id })
      const paused = await waitForMarks((read) => read.states.slow === 'needs-you')
      check('27e. Paused, it needs you', paused?.states.slow === 'needs-you', JSON.stringify(paused?.states))
      await pause(500)
      const iconAtRest = await toolbarIcon()
      check("27e-2. The extension's own icon is back in the toolbar", Object.values(iconAtRest ?? {}).every((url) => url.endsWith('/icon.svg')), JSON.stringify(iconAtRest).slice(0, 300))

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

      // 27i. The popup counts what the page has of that, and hides it, with the page still the tab in front
      const pageTab = (await remote.send('WebDriver:GetWindowHandle')).value
      const popupTab = await remote.send('WebDriver:NewWindow', { type: 'tab', focus: false })
      const inTab = async (handle, script) => {
        await remote.send('WebDriver:SwitchToWindow', { handle, focus: false })
        return (await remote.send('WebDriver:ExecuteScript', { script, args: [] })).value
      }
      const shownOnPage = () =>
        inTab(pageTab, `return ['done', 'none', 'pic', 'title', 'waiting', 'slow', 'post'].filter((id) => document.getElementById(id).getClientRects().length > 0).join()`)
      const waitForShown = async (expected) => {
        let read = null
        for (const until = Date.now() + 10_000; Date.now() < until && read !== expected; await pause(250)) read = await shownOnPage()
        return read
      }
      const popupHandle = popupTab.handle ?? popupTab.value?.handle
      await remote.send('WebDriver:SwitchToWindow', { handle: popupHandle, focus: false })
      await go(`moz-extension://${extUuidValue}/popup.html`)
      let counts = null
      for (const until = Date.now() + 10_000; Date.now() < until && !counts?.says; await pause(250)) {
        counts = await inTab(popupHandle, `const row = document.getElementById('restyle-hide-row'); return { says: row.hidden ? '' : row.innerText, on: document.getElementById('restyle-hide-site').checked }`)
      }
      check('27i. The popup counts the works of the page, each once', counts?.says.startsWith('2 of 5 Already Downloaded') && counts.on === false, JSON.stringify(counts))
      await inTab(popupHandle, `document.getElementById('restyle-hide-site').click()`)
      const withoutThem = await waitForShown('none,waiting,slow')
      check('27j. Its switch hides those downloaded, and only those', withoutThem === 'none,waiting,slow', withoutThem)
      await inTab(pageTab, 'location.reload()').catch(() => null)
      await pause(1000)
      const nextTime = await waitForShown('none,waiting,slow')
      await go(`${testServer.base}/page/marks.html`)
      const recount = await inTab(popupHandle, `return document.getElementById('restyle-work-count').textContent`)
      check('27k. It stays on for the site, and what is hidden still counts', nextTime === 'none,waiting,slow' && recount === '2 of 5 Already Downloaded', JSON.stringify([nextTime, recount]))
      await go(`moz-extension://${extUuidValue}/options.html`)
      await pause(600)
      const listedSites = await inTab(popupHandle, `const list = document.getElementById('hide-sites-list'); const says = list.innerText; list.querySelector('button')?.click(); return says`)
      const backAgain = await waitForShown('done,none,pic,title,waiting,slow,post')
      check('27l. The options list the site, and Show brings everything back', /127\.0\.0\.1/.test(listedSites) && backAgain === 'done,none,pic,title,waiting,slow,post', JSON.stringify([listedSites, backAgain]))
      await remote.send('WebDriver:SwitchToWindow', { handle: popupHandle, focus: false })
      await remote.send('WebDriver:CloseWindow')
      await remote.send('WebDriver:SwitchToWindow', { handle: pageTab, focus: true })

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

      // 29. Files taken from the browser, whose links stay marked once their page is opened again
      const clickLink = (id) => remote.send('WebDriver:ExecuteScript', { script: `document.getElementById(arguments[0]).click()`, args: [id] })
      const fileStates = async () =>
        (
          await remote.send('WebDriver:ExecuteScript', {
            script: `return Object.fromEntries(['taken', 'moved', 'fifth', 'sixth', 'here', 'front'].map((id) => [id, document.getElementById(id)?.getAttribute('data-tsundoku-state') ?? null]))`,
            args: [],
          })
        ).value
      await go(`${testServer.base}/`)
      await pause(600)
      await click(`${testServer.base}/file/marks-front.bin`)
      const fromFront = await waitForQueue('marks-front.bin', (item) => item.state === 'done')
      await go(`${testServer.base}/page/files.html`)
      await pause(600)
      const taken = [fromFront]
      for (const [id, name] of [['taken', 'marks-taken.zip'], ['moved', 'marks-moved.bin'], ['fifth', 'attachment-5.bin']]) {
        await clickLink(id)
        taken.push(await waitForQueue(name, (item) => item.state === 'done'))
      }
      await go(`${testServer.base}/page/files.html`)
      const expectedStates = { taken: 'downloaded', moved: 'downloaded', fifth: 'downloaded', sixth: null, here: 'downloaded', front: null }
      let fileMarks = null
      for (const until = Date.now() + 10_000; Date.now() < until; await pause(300)) {
        fileMarks = await fileStates()
        if (JSON.stringify(fileMarks) === JSON.stringify(expectedStates)) break
      }
      check(
        "29a. Once its page is opened again, a file's link is marked, also one that redirects or is told by its query",
        fileMarks?.taken === 'downloaded' && fileMarks.moved === 'downloaded' && fileMarks.fifth === 'downloaded' && fileMarks.sixth === null,
        JSON.stringify([fileMarks, taken.map((item) => item?.state)]),
      )
      check(
        '29b. Links to the page files came from are marked, not those to a front page',
        fileMarks?.here === 'downloaded' && fileMarks.front === null,
        JSON.stringify(fileMarks),
      )
      const askedFor = (address) => testServer.requests.filter((request) => request.path === address).length
      const addresses = ['/file/marks-taken.zip?token=one', '/page/files.html']
      const before = addresses.map(askedFor)
      await pick(await openMenuOf('taken'), 'Download Again')
      for (const until = Date.now() + 10_000; Date.now() < until && askedFor(addresses[0]) === before[0]; ) await pause(250)
      await pause(1000)
      const asked = addresses.map((address, at) => askedFor(address) - before[at])
      check("29c. Download Again in its badge's menu fetches the file, not its page", asked[0] > 0 && asked[1] === 0, JSON.stringify(asked))
    }

    // 30. A file whose page only tells its name to a person: the tab's title gives it
    const logged = () => {
      const folder = path.join(dataFolder, 'logs', 'debug')
      return fs.readdirSync(folder).map((name) => fs.readFileSync(path.join(folder, name), 'utf8')).join('\n')
    }
    // With --file-page, its link waits in Pending: Tsundoku asks the real site for it once.
    const filePage = flag('--file-page')
    const pendingTitle = async () => (await invoke('pending_links')).find((link) => link.link === filePage)?.preview?.video.title ?? null
    const waitForTitle = async (holds) => {
      let title = null
      for (const until = Date.now() + 15_000; Date.now() < until && !holds(title); await pause(300)) title = await pendingTitle()
      return title
    }
    const showFilePage = async (title) => {
      await cdpEvaluate(`[...document.querySelectorAll('header button')].find((button) => button.textContent.trim().startsWith('Pending'))?.click()`)
      await pause(800)
      await cdpEvaluate(`[...document.querySelectorAll('main p')].find((line) => line.textContent === ${JSON.stringify(title)})?.scrollIntoView({ block: 'center' })`)
      await pause(300)
    }
    if (filePage) {
      await invoke('add_pending_links', { links: [filePage], packageId: null })
      const unnamed = await waitForTitle((title) => title !== null)
      check('30a. Until then a link to it shows itself', unnamed === filePage.replace('https://', ''), String(unnamed))
      await showFilePage(unnamed)
      await snap('file-page-unnamed')
    }
    const address = filePage ? new URL(filePage).pathname : '/tab0named0file'
    await go(`http://buzzheavier.com:${new URL(testServer.base).port}${address}`)
    for (const until = Date.now() + 10_000; Date.now() < until && !logged().includes('A tab named a file of Buzzheavier'); ) await pause(300)
    const log = logged()
    check(
      "30b. A file host's tab names its file once its check is passed, and the log doesn't say which",
      log.split('A tab named a file of Buzzheavier').length === 2 && !log.includes(FILE_PAGE_TITLE),
      log.split('\n').filter((line) => line.includes('A tab named')).join(' / '),
    )
    if (filePage) {
      const named = await waitForTitle((title) => title === FILE_PAGE_TITLE)
      check('30c. The link in Pending has that name at once', named === FILE_PAGE_TITLE, String(named))
      await showFilePage(named)
      await snap('file-page-named')
    }

    // 31. What opening a file host's page does, picked in the extension's options
    const port = new URL(testServer.base).port
    const hostPage = `http://buzzheavier.com:${port}/tab0sent0file`
    const sentLinks = async () => (await invoke('pending_links')).filter((link) => link.link.includes('tab0sent0file'))
    const openHosts = async () => {
      await go(`moz-extension://${extUuidValue}/options.html`)
      await pause(500)
      await remote.send('WebDriver:ExecuteScript', { script: `document.getElementById('host-pages-fold').click()`, args: [] })
      await pause(400)
    }
    /** Turns the switch over every host, and says what the extension keeps and shows then. */
    const turnHostPages = async () => {
      await go(`moz-extension://${extUuidValue}/options.html`)
      await pause(500)
      const turned = await remote.send('WebDriver:ExecuteAsyncScript', {
        script: `
          const done = arguments[arguments.length - 1];
          document.getElementById('host-pages-on').click();
          setTimeout(async () => {
            const stored = await browser.storage.local.get(['fileHostPagesOn', 'fileHostPages']);
            const list = document.getElementById('host-pages-list');
            done({ on: stored.fileHostPagesOn, hosts: Object.values(stored.fileHostPages ?? {}).length, shown: !document.getElementById('host-pages-hosts').hidden, height: list.offsetHeight, says: document.getElementById('host-pages-summary').textContent });
          }, 600)`,
        args: [],
      })
      return turned.value
    }
    const pickForHost = async (hostId, action) => {
      await openHosts()
      const found = await remote.send('WebDriver:FindElement', { using: 'css selector', value: `#host-pages-form input[name="${hostId}"][value="${action}"]` })
      await remote.send('WebDriver:ElementClick', { id: Object.values(found.value)[0] })
      await pause(500)
      const kept = await remote.send('WebDriver:ExecuteAsyncScript', {
        script: `const done = arguments[arguments.length - 1]; browser.storage.local.get('fileHostPages').then((stored) => done(stored.fileHostPages ?? null))`,
        args: [],
      })
      return kept.value?.[hostId] ?? null
    }
    await go(hostPage)
    await pause(1500)
    check('31a. A host left off does nothing', (await sentLinks()).length === 0)
    const turnedOn = await turnHostPages()
    check('31a-2. Its switch sets every host to Send, folded away', turnedOn.on === true && turnedOn.hosts === 15 && turnedOn.shown && turnedOn.height === 0 && turnedOn.says === '15 Send', JSON.stringify(turnedOn))
    const pickedSend = await pickForHost('buzzheavier', 'send')
    await go(hostPage)
    for (const until = Date.now() + 10_000; Date.now() < until && (await sentLinks()).length === 0; ) await pause(300)
    await go(hostPage)
    await pause(1500)
    const sentOnce = await sentLinks()
    check('31b. Turned on, its page sends its link once, also when loaded again', pickedSend === 'send' && sentOnce.length === 1, JSON.stringify([pickedSend, sentOnce.map((link) => link.link)]))
    await remote.send('WebDriver:ExecuteScript', { script: `document.getElementById('get').click()`, args: [] })
    const joined = await waitForQueue('host-page.bin', (item) => item.state === 'done')
    check('31c. Its download takes the place of that link', joined?.state === 'done' && (await sentLinks()).length === 0, JSON.stringify([joined?.state, joined?.error, (await sentLinks()).length]))
    await go(hostPage)
    await pause(1500)
    check('31d. A file already downloaded is left alone', (await sentLinks()).length === 0)

    // Start the Download Too: once its check is passed, and only then
    const beforeStarts = testServer.requests.length
    const hostFile = (id) => `http://buzzheavier.com:${port}/${id}`
    const startsOn = async () => {
      await openHosts()
      const found = await remote.send('WebDriver:FindElement', { using: 'css selector', value: '#host-pages-form input[data-start="buzzheavier"]' })
      await remote.send('WebDriver:ExecuteScript', { script: `arguments[0].click()`, args: [found.value] })
      await pause(500)
    }
    await startsOn()
    for (const [letter, id, how] of [['f', 'tab0start0file', "with the address its page's own link gives"], ['g', 'tab0click0file', 'else with its button']]) {
      await go(hostFile(id))
      const started = await waitForQueue(`${id}.bin`, (item) => item.state === 'done', 25_000)
      await pause(1500)
      const asked = testServer.requests.filter((request) => request.path === `/file/${id}.bin` && !request.fromApp).length
      const left = (await invoke('pending_links')).filter((link) => link.link.includes(id)).length
      const items = (await queueItems()).filter((item) => item.video.title.startsWith(id)).length
      check(`31${letter}. Past its check, a page's download starts by itself, once, ${how}`, started?.state === 'done' && asked === 1 && left === 0 && items === 1, JSON.stringify([started?.state, asked, left, items]))
    }
    check("31h. An advert's Download button is never pressed", !testServer.requests.slice(beforeStarts).some((request) => request.path === '/file/leave-me.bin'))

    const pickedCopy = await pickForHost('mediafire', 'copy')
    await go(`http://www.mediafire.com:${port}/file/copied0key01/Copied.zip/file`)
    await pause(1500)
    await remote.send('Marionette:SetContext', { value: 'chrome' })
    // A headless browser's clipboard is its own, never the PC's.
    const copied = await remote.send('WebDriver:ExecuteAsyncScript', {
      script: `const done = arguments[arguments.length - 1]; navigator.clipboard.readText().then(done, (error) => done(String(error)))`,
      args: [],
    })
    await remote.send('Marionette:SetContext', { value: 'content' })
    check(
      "31e. Copy Link copies MediaFire's own download address, without a click",
      pickedCopy === 'copy' && copied.value === 'https://download1.mediafire.com/x/copied0key01/Copied.zip',
      JSON.stringify([pickedCopy, copied.value]),
    )
    await pickForHost('mediafire', 'off')
    const turnedOff = await turnHostPages()
    await go(hostFile('tab0other0file'))
    await pause(1500)
    const sentWhileOff = (await invoke('pending_links')).filter((link) => link.link.includes('tab0other0file')).length
    const turnedOnAgain = await turnHostPages()
    check(
      '31i. Turned off, nothing is sent, and the choices are kept for the next time',
      turnedOff.on === false && !turnedOff.shown && sentWhileOff === 0 && turnedOnAgain.says === '14 Send, 1 Off',
      JSON.stringify([turnedOff, sentWhileOff, turnedOnAgain]),
    )
    if (screenshotsDir) {
      await remote.send('WebDriver:ExecuteScript', { script: `document.getElementById('host-pages-hosts').scrollIntoView({ block: 'center' })`, args: [] })
      const folded = await remote.send('WebDriver:TakeScreenshot', { full: false })
      fs.writeFileSync(path.join(screenshotsDir, 'host-pages-folded.png'), Buffer.from(folded.value, 'base64'))
      await openHosts()
      await remote.send('WebDriver:ExecuteScript', { script: `document.getElementById('host-pages-form').scrollIntoView({ block: 'center' })`, args: [] })
      const shot = await remote.send('WebDriver:TakeScreenshot', { full: false })
      fs.writeFileSync(path.join(screenshotsDir, 'host-pages.png'), Buffer.from(shot.value, 'base64'))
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
  for (const secret of ['s3cr3t-session', 'initial-secret', 'fresh-rotated', 'only-once', 'torrent-once', 'passkey-secret', 'expect=', 'marks-secret']) {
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
  clearRegistry()
  process.exitCode = 2
})
