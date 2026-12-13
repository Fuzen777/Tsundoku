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

  // In-page confirmation toast stack (top frame only, closed Shadow DOM, direct DOM nodes only).
  if (window !== window.top) return

  const MAX_TOASTS = 4
  const TOAST_TTL_MS = 2600
  const EXIT_MS = 160
  const reducedMotion = () => window.matchMedia?.('(prefers-reduced-motion: reduce)').matches === true

  let host = null
  let stack = null
  const active = []

  function ensureStack() {
    if (stack && host?.isConnected) return stack
    const parent = document.documentElement ?? document.body
    if (!parent) return null
    host = document.createElement('div')
    host.setAttribute('data-tsundoku-toast-host', '1')
    host.style.cssText =
      'position:fixed;right:16px;bottom:16px;z-index:2147483647;pointer-events:none;margin:0;padding:0;border:0;background:transparent;'
    const shadow = host.attachShadow({ mode: 'closed' })
    const style = document.createElement('style')
    style.textContent = `
      :host {
        color-scheme: light dark;
        font: 13px/1.35 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif;
      }
      .stack {
        display: flex;
        flex-direction: column;
        align-items: flex-end;
        gap: 8px;
        max-width: min(340px, calc(100vw - 32px));
      }
      .pill {
        pointer-events: auto;
        display: flex;
        align-items: flex-start;
        gap: 10px;
        min-width: 220px;
        max-width: 100%;
        padding: 9px 12px;
        border-radius: 8px;
        border: 1px solid light-dark(rgba(0, 0, 0, 0.14), rgba(255, 255, 255, 0.16));
        background: light-dark(rgba(255, 255, 255, 0.96), rgba(34, 34, 34, 0.96));
        color: light-dark(#1b1b1b, #f2f2f2);
        box-shadow: 0 8px 24px rgba(0, 0, 0, 0.18);
        cursor: pointer;
        box-sizing: border-box;
        opacity: 0;
        transform: translateY(8px);
        transition: opacity 160ms ease-out, transform 160ms ease-out;
      }
      .pill[data-visible="true"] {
        opacity: 1;
        transform: translateY(0);
      }
      @media (prefers-reduced-motion: reduce) {
        .pill {
          transform: none;
          transition: none;
        }
      }
      .mark {
        width: 18px;
        height: 18px;
        border-radius: 9999px;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        flex-shrink: 0;
        margin-top: 1px;
        font-size: 11px;
        font-weight: 700;
        color: #ffffff;
        background: #165e83;
      }
      .pill[data-tone="success"] .mark { background: #0f7b0f; }
      .pill[data-tone="info"] .mark { background: #165e83; }
      .pill[data-tone="warning"] .mark { background: #9a5b00; }
      .pill[data-tone="error"] .mark { background: #b3261e; }
      .body {
        min-width: 0;
        display: flex;
        flex-direction: column;
        gap: 2px;
      }
      .title {
        font-weight: 600;
        font-size: 12.5px;
        color: inherit;
        overflow-wrap: anywhere;
      }
      .detail {
        font-size: 12px;
        color: light-dark(#575757, #a3a3a3);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
    `
    stack = document.createElement('div')
    stack.className = 'stack'
    shadow.append(style, stack)
    parent.append(host)
    return stack
  }

  function removeEntry(entry) {
    if (entry.removed) return
    entry.removed = true
    if (entry.timer) clearTimeout(entry.timer)
    const index = active.indexOf(entry)
    if (index >= 0) active.splice(index, 1)
    entry.pill.removeAttribute('data-visible')
    const finish = () => {
      entry.pill.remove()
      if (active.length === 0 && host) {
        host.remove()
        host = null
        stack = null
      }
    }
    if (reducedMotion()) finish()
    else setTimeout(finish, EXIT_MS)
  }

  function showToast(toast) {
    const container = ensureStack()
    if (!container || !toast?.title) return false
    while (active.length >= MAX_TOASTS) removeEntry(active[0])

    const pill = document.createElement('div')
    pill.className = 'pill'
    pill.setAttribute('role', 'status')
    pill.setAttribute('aria-live', 'polite')
    pill.setAttribute('data-tone', toast.tone || 'info')

    const mark = document.createElement('span')
    mark.className = 'mark'
    mark.setAttribute('aria-hidden', 'true')
    mark.textContent = toast.badge || (toast.tone === 'success' || toast.tone === 'info' ? '✓' : '!')

    const body = document.createElement('div')
    body.className = 'body'

    const title = document.createElement('div')
    title.className = 'title'
    title.textContent = String(toast.title)

    body.append(title)
    if (toast.detail) {
      const detail = document.createElement('div')
      detail.className = 'detail'
      detail.textContent = String(toast.detail)
      body.append(detail)
    }
    pill.append(mark, body)

    const entry = {
      pill,
      remaining: TOAST_TTL_MS,
      startedAt: 0,
      timer: null,
      removed: false,
    }

    const startTimer = () => {
      if (entry.removed) return
      if (entry.timer) clearTimeout(entry.timer)
      entry.startedAt = performance.now()
      entry.timer = setTimeout(() => removeEntry(entry), Math.max(entry.remaining, 250))
    }

    const pauseTimer = () => {
      if (entry.removed || !entry.timer) return
      clearTimeout(entry.timer)
      entry.timer = null
      entry.remaining = Math.max(250, entry.remaining - (performance.now() - entry.startedAt))
    }

    pill.addEventListener('mouseenter', pauseTimer)
    pill.addEventListener('focusin', pauseTimer)
    pill.addEventListener('mouseleave', startTimer)
    pill.addEventListener('focusout', startTimer)
    pill.addEventListener('click', () => removeEntry(entry))

    active.push(entry)
    container.append(pill)
    if (reducedMotion()) {
      pill.setAttribute('data-visible', 'true')
    } else {
      requestAnimationFrame(() => {
        if (!entry.removed) pill.setAttribute('data-visible', 'true')
      })
    }
    startTimer()
    return true
  }

  browser.runtime.onMessage.addListener((message) => {
    if (message?.type !== 'tsundokuToast' || !message.toast) return undefined
    return Promise.resolve({ shown: showToast(message.toast) })
  })
})()
