// Tracks Alt+click / Shift+Alt+click download modifiers and intercepts clicks on `magnet:` links when the
// extension is active and Tsundoku is holding downloads (via Take Browser Downloads or a matching Take rule).

(() => {
  if (browser.extension?.inIncognitoContext) return

  let enabled = true
  let hold = true
  let bypassing = false

  function applyStored(values) {
    if (typeof values.enabled === 'boolean') enabled = values.enabled
    else if (values.mode === 'off') enabled = false
    if (typeof values.lastHold === 'boolean') hold = values.lastHold
    else if (typeof values.lastTake === 'boolean') hold = values.lastTake
  }

  void browser.storage.local
    .get(['enabled', 'mode', 'lastTake', 'lastHold'])
    .then(applyStored)
    .catch(() => null)

  browser.storage.onChanged.addListener((changes, area) => {
    if (area !== 'local') return
    if (changes.enabled && typeof changes.enabled.newValue === 'boolean') enabled = changes.enabled.newValue
    if (changes.lastHold && typeof changes.lastHold.newValue === 'boolean') hold = changes.lastHold.newValue
    else if (changes.lastTake && typeof changes.lastTake.newValue === 'boolean' && !changes.lastHold) {
      hold = changes.lastTake.newValue
    }
  })

  // Guard Windows AltGr (which sets ctrlKey && altKey) so international layouts never accidentally trigger Alt+click.
  function altModifier(event) {
    if (!event.altKey || event.ctrlKey || event.metaKey) return null
    return event.shiftKey ? 'skipDuplicate' : 'bypass'
  }

  function findLink(target) {
    const anchor = target instanceof Element ? target.closest('a[href], area[href]') : null
    if (!anchor) return { raw: '', resolved: null }
    const raw = anchor.getAttribute('href')?.trim() ?? ''
    const resolved = anchor.href?.trim() || raw || null
    return { raw, resolved }
  }

  document.addEventListener(
    'pointerdown',
    (event) => {
      if (event.button !== 0 || !enabled) return
      const modifier = altModifier(event)
      if (!modifier) return
      const { resolved } = findLink(event.target)
      void browser.runtime
        .sendMessage({
          type: 'clickModifier',
          modifier,
          href: resolved,
          page: location.href,
        })
        .catch(() => null)
    },
    true,
  )

  document.addEventListener(
    'click',
    (event) => {
      if (event.button !== 0 || !enabled) return
      const modifier = altModifier(event)
      const { raw, resolved } = findLink(event.target)

      if (modifier && event.detail === 0) {
        void browser.runtime
          .sendMessage({
            type: 'clickModifier',
            modifier,
            href: resolved,
            page: location.href,
          })
          .catch(() => null)
      }

      if (bypassing || event.defaultPrevented || !hold || !/^magnet:/i.test(raw)) return
      if (event.ctrlKey || event.metaKey) return

      if (modifier === 'bypass') {
        void browser.runtime
          .sendMessage({
            type: 'magnetBypassed',
            url: raw,
            page: location.href,
          })
          .catch(() => null)
        return
      }

      if (event.shiftKey && modifier !== 'skipDuplicate') return

      event.preventDefault()
      event.stopImmediatePropagation()

      void browser.runtime
        .sendMessage({
          type: 'magnet',
          url: raw,
          page: location.href,
          skipDuplicate: modifier === 'skipDuplicate',
        })
        .then((reply) => {
          if (reply?.handled) return
          bypassing = true
          try {
            window.location.assign(raw)
          } finally {
            setTimeout(() => {
              bypassing = false
            }, 0)
          }
        })
        .catch(() => {
          window.location.assign(raw)
        })
    },
    true,
  )
})()
