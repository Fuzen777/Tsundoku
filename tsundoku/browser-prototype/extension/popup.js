// The popup: whether the helper answers, the mode, and what became of the latest downloads.

const SHOWN = 12

function size(bytes) {
  if (typeof bytes !== 'number' || bytes < 0) return ''
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`
}

/** One line for a record, or null for one the popup leaves out. */
function sentence(entry) {
  const name = entry.name ?? 'A download'
  if (entry.kind === 'decision') {
    if (entry.cancelled) return `${name}: taken by the helper (answered in ${entry.ms} ms)`
    if (entry.mode === 'observe') {
      return entry.match
        ? `${name}: the helper could have taken it (answered in ${entry.ms} ms)`
        : `${name}: would stay with the browser (${entry.reason})`
    }
    return `${name}: left to the browser (${entry.reason})`
  }
  if (entry.kind === 'notOffered') return `${name}: left to the browser (${entry.why})`
  if (entry.kind === 'taken') {
    return entry.ok ? `Saved by the helper (${size(entry.bytes)})` : `The helper's download failed: ${entry.error}`
  }
  if (entry.kind === 'helperGone' && entry.error) return `The helper stopped: ${entry.error}`
  return null
}

function show(state) {
  const helper = document.getElementById('helper')
  if (state.helper) {
    helper.textContent = `The helper answers (${state.helper.helper}). Its files and log: ${state.helper.folder}`
    helper.className = ''
  } else {
    const why = state.helperError ? ` (${state.helperError})` : ''
    helper.textContent = `The helper doesn't answer${why}. Run Scripts\\Browser-Prototype.cmd setup, then open this again.`
    helper.className = 'problem'
  }
  for (const input of document.querySelectorAll('input[name="mode"]')) input.checked = input.value === state.mode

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
  if (event.target.name === 'mode') browser.storage.local.set({ mode: event.target.value })
})

browser.runtime.sendMessage({ type: 'state' }).then(show, (error) => {
  document.getElementById('helper').textContent = `The extension's background page doesn't answer: ${error.message}`
})
