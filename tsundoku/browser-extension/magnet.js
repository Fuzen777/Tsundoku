// Intercepts clicks on `magnet:` links when the extension is enabled and Tsundoku has Take Browser Downloads on,
// handing them directly to Tsundoku without opening Firefox's protocol handler prompt.

(() => {
  if (browser.extension?.inIncognitoContext) return

  let enabled = true
  let take = true
  let bypassing = false

  function applyStored(values) {
    if (typeof values.enabled === 'boolean') enabled = values.enabled
    else if (values.mode === 'off') enabled = false
    if (typeof values.lastTake === 'boolean') take = values.lastTake
  }

  void browser.storage.local.get(['enabled', 'mode', 'lastTake']).then(applyStored).catch(() => null)
  browser.storage.onChanged.addListener((changes, area) => {
    if (area !== 'local') return
    if (changes.enabled && typeof changes.enabled.newValue === 'boolean') enabled = changes.enabled.newValue
    if (changes.lastTake && typeof changes.lastTake.newValue === 'boolean') take = changes.lastTake.newValue
  })

  document.addEventListener(
    'click',
    (event) => {
      if (
        bypassing ||
        event.defaultPrevented ||
        event.button !== 0 ||
        event.ctrlKey ||
        event.metaKey ||
        event.shiftKey ||
        event.altKey ||
        !enabled ||
        !take
      ) {
        return
      }
      const link = event.target instanceof Element ? event.target.closest('a[href]') : null
      const href = link?.getAttribute('href')?.trim() ?? ''
      if (!/^magnet:/i.test(href)) return

      event.preventDefault()
      event.stopImmediatePropagation()

      void browser.runtime
        .sendMessage({ type: 'magnet', url: href, page: location.href })
        .then((reply) => {
          if (reply?.handled) return
          bypassing = true
          try {
            window.location.assign(href)
          } finally {
            setTimeout(() => {
              bypassing = false
            }, 0)
          }
        })
        .catch(() => {
          window.location.assign(href)
        })
    },
    true,
  )
})()
