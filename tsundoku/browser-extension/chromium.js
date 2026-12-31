// What Chromium-based browsers (Dia, Chrome, Edge…) do another way than Firefox, so the rest of the extension is written
// once, for Firefox's `browser`. Loaded before anything else wherever the extension runs; in Firefox it changes nothing.

;(() => {
  const chrome = globalThis.chrome
  // Only Firefox can say which browser it is. A page's element with the ID "browser" can also be found by that name.
  if (!chrome?.runtime?.id || typeof globalThis.browser?.runtime?.getBrowserInfo === 'function') return

  const { runtime, storage, action, webRequest } = chrome
  const inPage = !globalThis.location?.protocol.startsWith('chrome-extension')

  /** A copy of one of Chromium's objects with some of it replaced. */
  const adapted = (original, replaced) =>
    Object.create(
      original,
      Object.fromEntries(Object.entries(replaced).map(([name, value]) => [name, { value, enumerable: true }])),
    )

  // Messages: a listener here answers with a promise, which only newer versions of Chromium wait for.
  const onMessage = {
    addListener(listener) {
      runtime.onMessage.addListener((message, sender, answer) => {
        const reply = listener(message, sender)
        if (typeof reply?.then !== 'function') return undefined
        reply.then(answer, () => answer())
        return true
      })
    },
  }

  const version = /Chrome\/([\d.]+)/.exec(globalThis.navigator?.userAgent ?? '')?.[1] ?? ''
  const api = {
    runtime: adapted(runtime, {
      onMessage,
      getBrowserInfo: async () => ({ name: 'Chromium', version: version.split('.')[0] }),
    }),
  }

  if (webRequest) {
    // Nothing can be held at its headers here, and the headers that say who asks (Cookie, Referer) need asking for.
    const events = ['onSendHeaders', 'onHeadersReceived', 'onCompleted', 'onErrorOccurred'].map((name) => [
      name,
      {
        addListener(listener, filter, extra = []) {
          const asked = extra.filter((entry) => entry !== 'blocking')
          if (asked.length === 0) webRequest[name].addListener(listener, filter)
          else webRequest[name].addListener(listener, filter, [...asked, 'extraHeaders'])
        },
      },
    ])
    api.webRequest = adapted(webRequest, Object.fromEntries(events))
  }

  if (action) {
    // Chromium has no "back to normal" for a badge's color: a tab's own then takes the one every tab has.
    const colors = (set, normal) => {
      let everywhere = normal
      return (details) => {
        const color = details.color ?? (details.tabId === undefined ? normal : everywhere)
        if (details.tabId === undefined) everywhere = color
        return set.call(action, { ...details, color })
      }
    }
    api.action = adapted(action, {
      setBadgeBackgroundColor: colors(action.setBadgeBackgroundColor, '#236e98'),
      setBadgeTextColor: colors(action.setBadgeTextColor, '#ffffff'),
    })
  }

  // In a page. Once the extension is updated or reloaded, its scripts in the pages already open are cut off from it, and
  // it starts new ones there (`handover.js`), which tell the old ones: those turn themselves off as they do when the
  // person turns everything off.
  if (inPage && globalThis.document) {
    const REPLACED = 'tsundoku:replaced'
    const OFF = { enabled: false, restyleEnabled: false, floatingVideoButton: false }
    const storageListeners = []
    const gone = () => !runtime.id
    document.dispatchEvent(new Event(REPLACED))
    document.addEventListener(REPLACED, function replaced() {
      if (!gone()) return
      document.removeEventListener(REPLACED, replaced)
      const changes = Object.fromEntries(Object.entries(OFF).map(([name, newValue]) => [name, { newValue }]))
      for (const listener of storageListeners) listener(changes, 'local')
    })
    api.runtime = adapted(api.runtime, {
      sendMessage: async (...message) => (gone() ? { active: false } : runtime.sendMessage(...message)),
    })
    api.storage = adapted(storage, {
      onChanged: {
        addListener(listener) {
          storageListeners.push(listener)
          storage.onChanged.addListener(listener)
        },
      },
    })
  }

  Object.defineProperty(globalThis, 'browser', {
    value: adapted(chrome, api),
    configurable: true,
    writable: true,
  })
})()
