// The self-test's driver. `Scripts\Browser-Prototype.cmd test` starts the browser on a page of its own test server;
// when a tab shows that page and the helper confirms the run is its runner's, this plays each case in turn (opening
// the server's addresses as a person's click would) and tells the helper what the extension saw. The runner judges.

import { HOST, ask, currentMode, record, setMode, useHelper, waitFor, watch } from './handover.js'

const START_PAGE = /^http:\/\/127\.0\.0\.1:\d+\/selftest\/start\?token=([0-9a-f]+)$/
const SETTLE_MS = 25_000
const QUIET_MS = 2500
const SLOW_HELPER_MS = 6000

let running = false

function pause(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

async function loaded(tabId) {
  for (let tries = 0; tries < 50; tries += 1) {
    const tab = await browser.tabs.get(tabId)
    if (tab.status === 'complete' && tab.url !== 'about:blank') return
    await pause(100)
  }
}

async function closeTabs(ids) {
  for (const id of ids) {
    try {
      await browser.tabs.remove(id)
    } catch {
      // Closed already: a tab opened for a download doesn't stay.
    }
  }
}

/** A container of the test's own, or why there's none. */
async function makeContainer() {
  if (!browser.contextualIdentities) return { skipped: 'this browser has no containers' }
  try {
    const made = await browser.contextualIdentities.create({ name: 'Tsundoku Self-Test', color: 'blue', icon: 'circle' })
    return { storeId: made.cookieStoreId }
  } catch (error) {
    return { skipped: `containers are off (${error?.message ?? error})` }
  }
}

/**
 * The cases. `open` is the address opened in a new tab, `before` one opened first, `until` the record that ends the
 * case (`quiet` for a case where nothing should happen) and `match` what its address holds.
 */
function scenarios(base) {
  return [
    { name: 'plain', open: '/file/plain.bin', until: 'taken', match: 'plain.bin' },
    {
      name: 'cookie',
      before: '/set-cookie?value=main-1',
      open: '/file/cookie.bin?expect=main-1',
      until: 'taken',
      match: 'cookie.bin',
    },
    { name: 'referer', open: '/page/referer.html', until: 'taken', match: 'referer.bin' },
    { name: 'once', open: `/file/once.bin?once=${crypto.randomUUID()}`, until: 'browserFinished', match: 'once.bin' },
    { name: 'octet', open: '/file/octet.bin', until: 'taken', match: 'octet.bin' },
    { name: 'redirect', open: '/redirect/file', until: 'taken', match: 'redirected.bin' },
    { name: 'post', open: '/page/post.html', until: 'browserFinished', match: 'post.bin' },
    { name: 'page', open: '/page/plain.html', until: 'quiet', match: 'plain.html' },
    { name: 'download-attribute', open: '/page/download-attribute.html', until: 'taken', match: 'inline.txt' },
    {
      name: 'slow-helper',
      open: '/file/slow-helper.bin',
      until: 'browserFinished',
      match: 'slow-helper.bin',
      prepare: async () => {
        await ask('selftestSet', { delayMs: SLOW_HELPER_MS })
        return {}
      },
      // Long enough for the helper's late answer, so the log shows what it did with it.
      settleMs: SLOW_HELPER_MS - 2000,
      restore: () => ask('selftestSet', { delayMs: 0 }),
    },
    {
      name: 'helper-missing',
      open: '/file/no-helper.bin',
      until: 'browserFinished',
      match: 'no-helper.bin',
      prepare: async () => {
        useHelper(`${HOST}_missing`)
        return {}
      },
      restore: async () => useHelper(HOST),
    },
    {
      name: 'helper-restart',
      open: '/file/restart.bin',
      until: 'taken',
      match: 'restart.bin',
      prepare: async () => {
        const left = await ask('selftestExit', {}, 3000)
        // The helper is gone once its side of the connection closes.
        await waitFor((entry) => entry.kind === 'helperGone', 3000)
        return { asked: left?.ok === true }
      },
    },
    {
      name: 'container',
      before: '/set-cookie?value=container-1',
      open: '/file/cookie.bin?expect=container-1',
      until: 'taken',
      match: 'cookie.bin',
      prepare: makeContainer,
      // The way back: the helper asks for a site's cookies itself, from the container and from the default one.
      after: async (extra) => ({
        askedInContainer: await ask(
          'selftestAskCookies',
          { url: `${base}/file/cookie.bin?expect=container-1`, storeId: extra.storeId },
          12_000,
        ),
        askedInDefault: await ask(
          'selftestAskCookies',
          { url: `${base}/file/cookie.bin?expect=main-1`, storeId: 'firefox-default' },
          12_000,
        ),
      }),
      restore: async (extra) => {
        if (extra.storeId) await browser.contextualIdentities.remove(extra.storeId)
      },
    },
    { name: 'observe', mode: 'observe', open: '/file/observe.bin', until: 'browserFinished', match: 'observe.bin' },
    { name: 'off', mode: 'off', open: '/file/off.bin', until: 'browserFinished', match: 'off.bin' },
  ]
}

async function play(base, scenario) {
  const started = Date.now()
  const records = []
  const seen = []
  const stopWatching = watch((entry) => records.push(entry))
  const sighting = (details) => {
    const url = new URL(details.url)
    if (!url.pathname.startsWith('/selftest/')) seen.push({ path: url.pathname, type: details.type, method: details.method })
  }
  browser.webRequest.onBeforeRequest.addListener(sighting, { urls: ['http://127.0.0.1/*'] })
  // Asked rather than told, so the helper has written it before anything else happens.
  await ask('event', { name: 'scenarioStart', data: { scenario: scenario.name } }, 3000)

  const tabs = []
  let extra = {}
  let settled = false
  let error = null
  try {
    await setMode(scenario.mode ?? 'take')
    if (scenario.prepare) extra = await scenario.prepare()
    if (!extra.skipped) {
      const inContainer = extra.storeId ? { cookieStoreId: extra.storeId } : {}
      if (scenario.before) {
        const first = await browser.tabs.create({ url: base + scenario.before, active: false, ...inContainer })
        tabs.push(first.id)
        await loaded(first.id)
      }
      const ended =
        scenario.until === 'quiet'
          ? pause(QUIET_MS).then(() => true)
          : waitFor((entry) => entry.kind === scenario.until && String(entry.url).includes(scenario.match), SETTLE_MS)
      const tab = await browser.tabs.create({ url: base + scenario.open, active: false, ...inContainer })
      tabs.push(tab.id)
      settled = Boolean(await ended)
      if (scenario.after) Object.assign(extra, await scenario.after(extra))
      if (scenario.settleMs) await pause(scenario.settleMs)
    }
  } catch (caught) {
    error = String(caught?.message ?? caught)
  }
  // What became of the tab opened for the download, once the extension has had the time to close an empty one.
  await pause(600)
  const tabsLeft = []
  for (const id of tabs.slice(-1)) {
    try {
      tabsLeft.push((await browser.tabs.get(id)).url)
    } catch {
      // Closed: by the browser, or by the extension after it took the download.
    }
  }
  await closeTabs(tabs)
  try {
    await scenario.restore?.(extra)
  } catch (caught) {
    error ??= String(caught?.message ?? caught)
  }
  // The browser's own downloads may end a moment after the helper's.
  await pause(300)
  stopWatching()
  browser.webRequest.onBeforeRequest.removeListener(sighting)

  const result = {
    scenario: scenario.name,
    settled,
    skipped: extra.skipped ?? null,
    error,
    ms: Date.now() - started,
    extra,
    tabsLeft,
    records,
    seen,
  }
  await ask('event', { name: 'scenarioEnd', data: result }, 3000)
  return { scenario: scenario.name, settled, skipped: result.skipped, error }
}

async function run(address, token) {
  const base = new URL(address).origin
  record('selftest', { base })
  await ask('event', { name: 'selftestStart', data: { base, mode: await currentMode() } }, 3000)
  const results = []
  for (const scenario of scenarios(base)) results.push(await play(base, scenario))
  // The start page begins the runner's last download: opened again if the browser's first-run screens closed it.
  const startPages = await browser.tabs.query({ url: 'http://127.0.0.1/*' })
  if (!startPages.some((tab) => tab.url === address)) await browser.tabs.create({ url: address, active: false })
  // The runner's last check, once this page has been left idle, needs a download to be taken.
  await setMode('take')
  await browser.storage.local.set({ selftestRan: token })
  await ask('selftestDone', { results }, 3000)
}

async function maybeStart(address) {
  const found = START_PAGE.exec(address ?? '')
  if (!found || running) return
  running = true
  const token = found[1]
  // Once per run: this page starts again when the browser wakes it for a later download.
  const stored = await browser.storage.local.get('selftestRan')
  const check = stored.selftestRan === token ? null : await ask('selftestCheck', { token, base: new URL(address).origin }, 5000)
  if (check?.ok !== true) {
    running = false
    return
  }
  await run(address, token)
}

// Only this PC's own pages wake the extension here.
browser.tabs.onUpdated.addListener((_tabId, _change, tab) => void maybeStart(tab.url), {
  urls: ['http://127.0.0.1/*'],
  properties: ['url', 'status'],
})
// The runner's browser may have the page open before the extension is loaded.
browser.tabs.query({ url: 'http://127.0.0.1/*' }).then((tabs) => {
  for (const tab of tabs) void maybeStart(tab.url)
})
