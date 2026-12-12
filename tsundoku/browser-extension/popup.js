// The popup: whether Tsundoku answers, On/Off for this browser, Look vs Take status, and latest verdicts.

const SHOWN = 12

/** Whether version `left` is older than `right` ("0.1.0" and "0.2.0"). */
function older(left, right) {
  const parts = (version) => String(version).split('.').map((part) => Number.parseInt(part, 10) || 0)
  const [a, b] = [parts(left), parts(right)]
  for (let index = 0; index < Math.max(a.length, b.length); index += 1) {
    if ((a[index] ?? 0) !== (b[index] ?? 0)) return (a[index] ?? 0) < (b[index] ?? 0)
  }
  return false
}

/** One line for a record, or null for one the popup leaves out. */
function sentence(entry) {
  const name = entry.name ?? 'A download'
  if (entry.kind === 'decision') {
    if (!entry.answered) return `${name}: left to the browser (${entry.reason})`
    if (entry.taken) return `${name}: taken by Tsundoku (answered in ${entry.ms} ms)`
    if (entry.match && entry.late) return `${name}: Tsundoku could take it, but answered too late (${entry.ms} ms)`
    if (entry.match) return `${name}: Tsundoku would take it (answered in ${entry.ms} ms)`
    return `${name}: left to the browser (${entry.reason})`
  }
  if (entry.kind === 'notOffered') return `${name}: left to the browser (a ${entry.method} request)`
  return null
}

function show(state) {
  const app = document.getElementById('app')
  const modeHint = document.getElementById('mode-hint')
  if (state.app) {
    app.textContent = `Tsundoku ${state.app.version} answers.`
    app.className = ''
    modeHint.hidden = false
    modeHint.textContent = state.take
      ? 'Taking downloads (Settings → Browser).'
      : 'Looking only — turn on Take Browser Downloads in Settings → Browser to take downloads.'
  } else {
    const why = state.appError ? ` (${state.appError})` : ''
    app.textContent = `Tsundoku doesn't answer${why}. Open Tsundoku, then this again.`
    app.className = 'problem'
    modeHint.hidden = true
  }
  const update = document.getElementById('update')
  const shipped = state.app?.extension
  update.hidden = !(shipped && older(state.version, shipped))
  update.textContent = `Tsundoku ships a newer version of this extension (${shipped}): install it from Tsundoku's Settings → Browser.`

  const value = state.enabled ? 'on' : 'off'
  for (const input of document.querySelectorAll('input[name="enabled"]')) input.checked = input.value === value

  const latest = document.getElementById('latest')
  latest.replaceChildren()
  const lines = state.records.map(sentence).filter(Boolean).slice(-SHOWN).reverse()
  for (const line of lines.length ? lines : ['Nothing yet.']) {
    const item = document.createElement('li')
    item.textContent = line
    latest.append(item)
  }
}

document.getElementById('modes').addEventListener('change', (event) => {
  if (event.target.name === 'enabled') {
    browser.storage.local.set({ enabled: event.target.value === 'on' })
  }
})

browser.runtime.sendMessage({ type: 'state' }).then(show, (error) => {
  document.getElementById('app').textContent = `The extension's background page doesn't answer: ${error.message}`
})
