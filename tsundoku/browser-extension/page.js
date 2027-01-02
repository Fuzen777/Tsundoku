// Tracks Alt+click / Shift+Alt+click download modifiers and intercepts clicks on `magnet:` links when the
// extension is active and Tsundoku is holding downloads (via Take Browser Downloads or a matching Take rule).

(() => {
  if (browser.extension?.inIncognitoContext) return

  /** Shows a message on the page, in its main frame only. */
  let showPageToast = null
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
  if (window === window.top) {
    const MAX_TOASTS = 4
    const TOAST_TTL_MS = 2600
    const EXIT_MS = 160
    const APPEARANCE_KEY = 'tsundokuAppearance'
    const THEME_OVERRIDE_KEY = 'tsundokuThemeOverride'
    const THEMES = ['auto', 'light', 'dark']
    const RESOLVED_THEMES = ['light', 'dark']
    const THEME_OVERRIDES = ['follow', 'light', 'dark', 'auto']
    const ACCENTS = ['indigo', 'teal', 'green', 'amber', 'rose', 'purple', 'custom']
    const DEFAULT_ACCENT_HEX = '#165e83'
    const reducedMotion = () => window.matchMedia?.('(prefers-reduced-motion: reduce)').matches === true

    let toastAppearance = { theme: 'auto', resolvedTheme: null, accent: 'indigo', customAccent: DEFAULT_ACCENT_HEX }
    let toastThemeOverride = 'follow'
    let host = null
    let stack = null
    const active = []

    const effectiveToastTheme = () => {
      if (toastThemeOverride !== 'follow') return toastThemeOverride
      return toastAppearance.resolvedTheme ?? toastAppearance.theme
    }

    const applyHostAppearance = (targetHost) => {
      if (!targetHost) return
      targetHost.dataset.theme = effectiveToastTheme()
      targetHost.dataset.accent = toastAppearance.accent
      targetHost.style.setProperty('--accent-custom', toastAppearance.customAccent)
    }

    const updateToastAppearance = (raw) => {
      const theme = typeof raw?.theme === 'string' && THEMES.includes(raw.theme) ? raw.theme : 'auto'
      const resolvedTheme =
        theme === 'light' || theme === 'dark'
          ? theme
          : typeof raw?.resolvedTheme === 'string' && RESOLVED_THEMES.includes(raw.resolvedTheme)
            ? raw.resolvedTheme
            : null
      const accent = typeof raw?.accent === 'string' && ACCENTS.includes(raw.accent) ? raw.accent : 'indigo'
      const rawHex = typeof raw?.customAccent === 'string' ? raw.customAccent.trim().toLowerCase() : ''
      const customAccent = /^#[0-9a-f]{6}$/.test(rawHex) ? rawHex : DEFAULT_ACCENT_HEX
      toastAppearance = { theme, resolvedTheme, accent, customAccent }
      applyHostAppearance(host)
    }

    const updateToastThemeOverride = (raw) => {
      toastThemeOverride = typeof raw === 'string' && THEME_OVERRIDES.includes(raw) ? raw : 'follow'
      applyHostAppearance(host)
    }

    void browser.storage.local
      .get([APPEARANCE_KEY, THEME_OVERRIDE_KEY])
      .then((stored) => {
        if (stored?.[APPEARANCE_KEY]) updateToastAppearance(stored[APPEARANCE_KEY])
        if (THEME_OVERRIDE_KEY in (stored ?? {})) updateToastThemeOverride(stored[THEME_OVERRIDE_KEY])
      })
      .catch(() => null)

    browser.storage.onChanged.addListener((changes, area) => {
      if (area !== 'local') return
      if (changes[APPEARANCE_KEY]?.newValue) {
        updateToastAppearance(changes[APPEARANCE_KEY].newValue)
      }
      if (THEME_OVERRIDE_KEY in changes) {
        updateToastThemeOverride(changes[THEME_OVERRIDE_KEY].newValue)
      }
    })

    const ensureStack = () => {
      if (stack && host?.isConnected) return stack
      const parent = document.documentElement ?? document.body
      if (!parent) return null
      host = document.createElement('div')
      host.setAttribute('data-tsundoku-toast-host', '1')
      host.style.cssText =
        'position:fixed;right:16px;bottom:16px;z-index:2147483647;pointer-events:none;margin:0;padding:0;border:0;background:transparent;'
      applyHostAppearance(host)
      const shadow = host.attachShadow({ mode: 'closed' })
      const style = document.createElement('style')
      style.textContent = `
      :host {
        color-scheme: light dark;
        font: 13px/1.35 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif;
        --color-fg: light-dark(#1b1b1b, #f2f2f2);
        --color-fg-secondary: light-dark(#575757, #a3a3a3);
        --color-accent: light-dark(#165e83, #79b4da);
        --color-accent-fill: light-dark(#165e83, #236e98);
        --color-success: light-dark(#0f7b0f, #6ccb5f);
        --color-warning: light-dark(#9a5b00, #e8b04a);
        --color-danger: light-dark(#b3261e, #f87171);
      }
      :host([data-theme="light"]) {
        color-scheme: light;
      }
      :host([data-theme="dark"]) {
        color-scheme: dark;
      }
      :host([data-accent="teal"]) {
        --color-accent: light-dark(#0f6b6b, #5cc4c0);
        --color-accent-fill: light-dark(#0f6b6b, #167570);
      }
      :host([data-accent="green"]) {
        --color-accent: light-dark(#2e6b31, #8cc98f);
        --color-accent-fill: light-dark(#2e6b31, #2f7536);
      }
      :host([data-accent="amber"]) {
        --color-accent: light-dark(#875400, #e0b062);
        --color-accent-fill: light-dark(#875400, #8f5c00);
      }
      :host([data-accent="rose"]) {
        --color-accent: light-dark(#a3324f, #ee8fa6);
        --color-accent-fill: light-dark(#a3324f, #a03652);
      }
      :host([data-accent="purple"]) {
        --color-accent: light-dark(#5b3a9a, #b39ae6);
        --color-accent-fill: light-dark(#5b3a9a, #6243a8);
      }
      :host([data-accent="custom"]) {
        --color-accent: light-dark(
          oklch(from var(--accent-custom, #165e83) 0.46 min(c, 0.15) h),
          oklch(from var(--accent-custom, #165e83) 0.76 min(c, 0.12) h)
        );
        --color-accent-fill: light-dark(
          oklch(from var(--accent-custom, #165e83) 0.46 min(c, 0.15) h),
          oklch(from var(--accent-custom, #165e83) 0.5 min(c, 0.14) h)
        );
      }
      .stack {
        display: flex;
        flex-direction: column;
        align-items: flex-end;
        gap: 8px;
        max-width: min(352px, calc(100vw - 32px));
      }
      .pill {
        position: relative;
        overflow: hidden;
        pointer-events: auto;
        display: flex;
        align-items: flex-start;
        gap: 10px;
        min-width: 240px;
        max-width: 100%;
        padding: 10px 12px 10px 15px;
        border-radius: 8px;
        border: 1px solid light-dark(rgb(0 0 0 / 0.16), rgb(255 255 255 / 0.2));
        background: light-dark(#ffffff, #2b2b2b);
        color: var(--color-fg);
        box-shadow: 0 8px 24px rgba(0, 0, 0, 0.22);
        cursor: pointer;
        box-sizing: border-box;
        opacity: 0;
        transform: translateY(8px);
        transition: opacity 160ms ease-out, transform 160ms ease-out, border-color 120ms ease;
      }
      .pill:hover {
        border-color: var(--color-accent);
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
      .bar {
        position: absolute;
        inset-block: 0;
        left: 0;
        width: 3.5px;
        background: var(--color-accent);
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
        color: var(--color-accent);
        background: color-mix(in srgb, var(--color-accent) 16%, transparent);
      }
      .pill[data-tone="success"] .bar { background: var(--color-success); }
      .pill[data-tone="success"] .mark {
        color: var(--color-success);
        background: color-mix(in srgb, var(--color-success) 16%, transparent);
      }
      .pill[data-tone="info"] .bar { background: var(--color-accent); }
      .pill[data-tone="warning"] .bar { background: var(--color-warning); }
      .pill[data-tone="warning"] .mark {
        color: var(--color-warning);
        background: color-mix(in srgb, var(--color-warning) 16%, transparent);
      }
      .pill[data-tone="error"] .bar { background: var(--color-danger); }
      .pill[data-tone="error"] .mark {
        color: var(--color-danger);
        background: color-mix(in srgb, var(--color-danger) 16%, transparent);
      }
      .body {
        min-width: 0;
        display: flex;
        flex-direction: column;
        gap: 2px;
      }
      .title {
        font-weight: 600;
        font-size: 13px;
        color: var(--color-fg);
        overflow-wrap: anywhere;
      }
      .detail {
        font-size: 12px;
        color: var(--color-fg-secondary);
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

    const removeEntry = (entry) => {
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

    const showToast = (toast) => {
      const container = ensureStack()
      if (!container || !toast?.title) return false
      while (active.length >= MAX_TOASTS) removeEntry(active[0])

      const pill = document.createElement('div')
      pill.className = 'pill'
      pill.setAttribute('role', 'status')
      pill.setAttribute('aria-live', 'polite')
      pill.setAttribute('data-tone', toast.tone || 'info')

      const bar = document.createElement('span')
      bar.className = 'bar'
      bar.setAttribute('aria-hidden', 'true')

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
      pill.append(bar, mark, body)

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

    /** The link a file host's page gives to copy: MediaFire's Download button's own, any other page's address. */
    const linkToCopy = ({ hostId, url }) => {
      const button = hostId === 'mediafire' ? document.querySelector('a#downloadButton') : null
      if (!button) return url
      if (/^https?:/i.test(button.href)) return button.href
      try {
        const address = atob(button.dataset.scrambledUrl ?? '')
        return /^https?:/i.test(address) ? address : url
      } catch {
        return url
      }
    }

    /**
     * Starts the download of a file host's page, for the browser to hand over as if the person had. `found` is false
     * on any other page, such as its check's, which is never touched.
     */
    const startDownload = async (hostId) => {
      if (hostId !== 'buzzheavier') return { found: false, started: false }
      const fileId = location.pathname.split('/').filter(Boolean).at(-1) ?? ''
      // Its Download button, by the address it asks: never an advert's, nor the mirror's.
      const button = [...document.querySelectorAll('a[hx-get], button[hx-get]')].find((element) => {
        const asked = new URL(element.getAttribute('hx-get'), location.origin)
        return asked.origin === location.origin && asked.pathname === `/${fileId}/download` && !asked.searchParams.has('alt')
      })
      if (!button) return { found: false, started: false }
      try {
        // What the page's own Copy Download Link asks for, without touching the clipboard.
        const answer = await fetch(new URL(button.getAttribute('hx-get'), location.origin), {
          headers: { 'HX-Request': 'true' },
          credentials: 'include',
          signal: AbortSignal.timeout(15_000),
        })
        const address = answer.headers.get('HX-Redirect')
        if (address && /^https?:$/.test(new URL(address, location.href).protocol)) {
          // Never put in the page, where an advert may wait for a click.
          const link = document.createElement('a')
          link.href = new URL(address, location.href).href
          link.click()
          return { found: true, started: true }
        }
      } catch {
        // Its button is pressed instead.
      }
      button.click()
      return { found: true, started: button.isConnected }
    }

    /** Copies without a click, which the clipboard permission allows, asked for when Copy Link is picked. */
    const copyText = async (text) => {
      try {
        await navigator.clipboard.writeText(text)
        return true
      } catch {
        // Refused to a page that isn't in front: the older way isn't.
      }
      const put = (event) => {
        event.preventDefault()
        event.stopImmediatePropagation()
        event.clipboardData.setData('text/plain', text)
      }
      document.addEventListener('copy', put, { capture: true })
      try {
        return document.execCommand('copy')
      } finally {
        document.removeEventListener('copy', put, { capture: true })
      }
    }

    showPageToast = showToast
    browser.runtime.onMessage.addListener((message) => {
      if (message?.type === 'tsundokuCopyLink') {
        return copyText(linkToCopy(message)).then((copied) => ({ copied }))
      }
      if (message?.type === 'tsundokuStartDownload') return startDownload(message.hostId)
      if (message?.type !== 'tsundokuToast' || !message.toast) return undefined
      return Promise.resolve({ shown: showToast(message.toast) })
    })
  }

  // Opt-in page restyling for links and images already in Tsundoku (never runs when disabled or in private windows).
  if (!/^https?:$/i.test(location.protocol)) return

  const RESTYLE_KEYS = [
    'restyleEnabled',
    'restyleImages',
    'restyleImagesBadge',
    'restyleLinks',
    'restyleLinksBadge',
    'restylePreset',
    'restyleCustomCss',
    'restylePausedSites',
    'restyleHideMode',
    'restyleHideSites',
    'restyleHideExceptSites',
  ]
  const STATE_TITLES = {
    downloaded: 'Downloaded in Tsundoku',
    pending: 'Pending in Tsundoku',
    downloading: 'Downloading in Tsundoku',
    'needs-you': 'Needs You in Tsundoku',
  }

  /** What a marked element's tooltip says.
   * @param {Mark} mark */
  function titleOf(mark) {
    return mark.state === 'partly' ? `${mark.taken} of ${mark.total} Downloaded in Tsundoku` : STATE_TITLES[mark.state]
  }
  const SCAN_DEBOUNCE_MS = 250
  const CHECK_CHUNK_SIZE = 200

  let restyleActive = false
  let observer = null
  let scanTimer = null
  let pruneTimer = null
  let pendingResizeObserver = null
  let loadListenerAttached = false
  const pendingRoots = new Set()
  /**
   * What Tsundoku knows of a link: `status` as Custom CSS finds it, `state` in full, how far its download is (0 to 1)
   * when that's known, and how many of a post's `total` images were `taken` when only some were.
   * @typedef {{ status: 'downloaded' | 'queued', state: 'downloaded' | 'partly' | 'pending' | 'downloading' | 'needs-you', progress: number | null, taken: number | null, total: number | null }} Mark
   */
  /** Each address asked about, `null` for one that isn't in Tsundoku.
   * @type {Map<string, Mark | null>} */
  const marks = new Map()
  /** @type {Map<string, Set<Element>>} */
  const elementsByUrl = new Map()
  /** The images and videos too small to be their link's picture for now, watched in case they grow into it.
   * @type {Map<Element, { owner: Element, arriving: boolean }>} */
  const pendingMedia = new Map()
  /** The addresses whose mark is only the extension's word that they were sent, before Tsundoku was asked about them. */
  const onlyTold = new Set()
  /** What each address leads to, as Tsundoku names it: the same for every address of one work.
   * @type {Map<string, string>} */
  const workByUrl = new Map()
  /** The links left without a mark because the picture beside them carries it.
   * @type {Set<Element>} */
  const plainLinks = new Set()
  /** The links whose picture is still on its way.
   * @type {Set<Element>} */
  const awaitingPicture = new Set()
  /** Whose page each address is, as Tsundoku names them: the same for every address of one creator.
   * @type {Map<string, string>} */
  const creatorByUrl = new Map()
  /** The creators in Feeds.
   * @type {Set<string>} */
  const followed = new Set()
  /** The links that carry the Following mark.
   * @type {Set<Element>} */
  const followingLinks = new Set()
  let restyleStyle = null
  const elementUrl = new WeakMap()
  const originalTitles = new WeakMap()
  const touchedElements = new Set()

  const overlay = globalThis.TsundokuRestyleOverlay ?? null
  const overlayManager =
    overlay?.createOverlayManager?.({
      doc: document,
      win: window,
      applyRoomCss: (css) => setSheetText('room', css),
      menu: {
        ask: askForMenu,
        follow: (owner) => window.open(elementUrl.get(owner), '_blank', 'noopener'),
      },
    }) ?? null

  /** What the menu of a badge says, by the actions Tsundoku offers for the work behind it. */
  const ACTION_LABELS = {
    showInFolder: 'Show in Folder',
    openInApp: 'Open in Tsundoku',
    pause: 'Pause',
    resume: 'Resume',
    retry: 'Retry',
    downloadAgain: 'Download Again',
  }

  /** The menu for the badge of an element: what can be done with its work now, which Tsundoku says. */
  async function askForMenu(owner) {
    const url = elementUrl.get(owner)
    const reply = await browser.runtime.sendMessage({ type: 'linkActions', url }).catch(() => null)
    const actions = (reply?.actions ?? [])
      .filter((action) => Object.hasOwn(ACTION_LABELS, action))
      .map((action) => ({ label: ACTION_LABELS[action], run: () => runLinkAction(url, action) }))
    return { theme: reply?.theme, actions, note: reply?.error ?? "It isn't in Tsundoku any more." }
  }

  async function runLinkAction(url, action) {
    const reply = await browser.runtime.sendMessage({ type: 'linkAction', url, action }).catch(() => null)
    if (reply?.ok) return
    showPageToast?.({ tone: 'error', title: `Couldn't ${ACTION_LABELS[action]}`, detail: reply?.error ?? "Tsundoku didn't answer." })
  }

  /** The page's stylesheets of ours, in the order they apply: the chosen style, the room badges need, what's hidden,
   * Custom CSS. */
  const SHEETS = ['style', 'room', 'hidden', 'custom']
  /** @type {Map<string, { sheet: CSSStyleSheet | null, element: HTMLStyleElement | null }>} */
  const sheets = new Map(SHEETS.map((kind) => [kind, { sheet: null, element: null }]))

  function setSheetText(kind, cssText) {
    const own = sheets.get(kind)
    const hasCss = typeof cssText === 'string' && cssText.trim().length > 0

    if (!hasCss) {
      if (own.sheet && Array.isArray(document.adoptedStyleSheets)) {
        document.adoptedStyleSheets = document.adoptedStyleSheets.filter((s) => s !== own.sheet)
      }
      if (own.element) own.element.textContent = ''
      return
    }

    if (typeof CSSStyleSheet !== 'undefined' && Array.isArray(document.adoptedStyleSheets)) {
      try {
        own.sheet ??= new CSSStyleSheet()
        own.sheet.replaceSync(cssText)
        if (!document.adoptedStyleSheets.includes(own.sheet)) {
          const ours = SHEETS.map((name) => sheets.get(name).sheet)
          const kept = document.adoptedStyleSheets.filter((s) => !ours.includes(s))
          const used = ours.filter((s) => s && (s === own.sheet || document.adoptedStyleSheets.includes(s)))
          document.adoptedStyleSheets = [...kept, ...used]
        }
        own.element?.remove()
        own.element = null
        return
      } catch {
        // Fall through to <style> element if constructed stylesheets are unsupported here.
        own.sheet = null
      }
    }

    const parent = document.head ?? document.documentElement
    if (!parent) return
    if (!own.element?.isConnected) {
      own.element = document.createElement('style')
      own.element.setAttribute('data-tsundoku-restyle', kind)
      const after = SHEETS.slice(SHEETS.indexOf(kind) + 1)
        .map((name) => sheets.get(name).element)
        .find((element) => element?.isConnected && element.parentNode === parent)
      parent.insertBefore(own.element, after ?? null)
    }
    own.element.textContent = cssText
  }

  function applyStylesheets(config) {
    setSheetText('style', config.styleCss || '')
    setSheetText('hidden', config.hideDownloaded ? '[data-tsundoku-hidden] { display: none !important; }' : '')
    setSheetText('custom', config.customCss || '')
  }

  function removeStylesheets() {
    for (const kind of SHEETS) setSheetText(kind, '')
  }

  const STATES = ['pending', 'needs-you', 'partly', 'downloading', 'downloaded']

  /** An address's mark in an answer of Tsundoku's, or `null` when it isn't in Tsundoku.
   * @returns {Mark | null} */
  function markIn(reply, url) {
    const status = reply?.statuses?.[url]
    if (status !== 'downloaded' && status !== 'queued') return null
    const details = reply.marks?.[url]
    const state = STATES.includes(details?.state) ? details.state : status === 'downloaded' ? 'downloaded' : 'pending'
    const number = (value) => (typeof value === 'number' ? value : null)
    return {
      status,
      state,
      progress: number(details?.progress),
      taken: number(details?.taken),
      total: number(details?.total),
    }
  }

  function markOf(element) {
    return marks.get(elementUrl.get(element)) ?? null
  }

  function sameMark(a, b) {
    return a?.state === b?.state && a?.status === b?.status && a?.taken === b?.taken && a?.total === b?.total
  }

  /** Keeps an address's mark and shows it on every element that leads there. */
  function setMark(url, mark) {
    const before = marks.get(url)
    if (hideDownloaded && mark.state === 'downloaded' && marks.has(url) && before?.state !== 'downloaded') {
      doneSince.set(workByUrl.get(url), pageAddress())
    }
    marks.set(url, mark)
    if (before?.state !== mark.state) scheduleSettleTitles()
    const elements = elementsByUrl.get(url) ?? []
    if (sameMark(before, mark) && before?.progress !== mark.progress) {
      for (const element of elements) overlayManager?.setProgress(element, mark.progress)
    } else {
      for (const element of elements) applyStamp(element, mark)
    }
    if (mark.state === 'downloading') followDownloads()
  }

  /** Takes an address's marks away: it left Tsundoku. */
  function dropMark(url) {
    marks.set(url, null)
    scheduleSettleTitles()
    for (const element of elementsByUrl.get(url) ?? []) {
      clearElementStamp(element)
      if (!element.matches?.('a, area')) continue
      for (const nestedImg of element.querySelectorAll('img[src]')) {
        const mark = marks.get(candidateUrlOf(nestedImg))
        if (mark) applyStamp(nestedImg, mark)
      }
    }
  }

  /** How often the downloads on the page are asked about, in milliseconds. */
  const FOLLOW_EVERY_MS = 1000
  let followTimer = null

  /** Follows the downloads marked on the page while it's looked at: their rings fill, and they change once done. */
  function followDownloads() {
    if (followTimer !== null || !restyleActive || document.visibilityState !== 'visible') return
    followTimer = setTimeout(async () => {
      const urls = Array.from(marks)
        .filter(([url, mark]) => mark?.state === 'downloading' && elementsByUrl.has(url))
        .map(([url]) => url)
        .slice(0, CHECK_CHUNK_SIZE)
      const reply = urls.length > 0 && restyleActive && document.visibilityState === 'visible' ? await askTsundoku(urls) : null
      followTimer = null
      if (!reply || reply.offline === true || !restyleActive) return
      for (const url of urls) {
        const mark = markIn(reply, url)
        if (mark) setMark(url, mark)
        else dropMark(url)
      }
      followDownloadsLeft()
    }, FOLLOW_EVERY_MS)
  }

  function followDownloadsLeft() {
    for (const [url, mark] of marks) {
      if (mark?.state === 'downloading' && elementsByUrl.has(url)) return followDownloads()
    }
    return undefined
  }

  function askTsundoku(urls) {
    return browser.runtime.sendMessage({ type: 'checkUrls', urls }).catch(() => null)
  }

  function candidateUrlOf(element) {
    if (!(element instanceof Element)) return null
    if (element.matches('a[href], area[href]')) {
      const raw = element.getAttribute('href')?.trim() ?? ''
      if (!raw || raw.startsWith('#')) return null
      const resolved = element.href?.trim() || raw
      return /^(https?|magnet):/i.test(resolved) ? resolved : null
    }
    if (element.matches('img[src]')) {
      if (element.closest('a[href], area[href]')) return null
      const resolved = element.currentSrc?.trim() || element.getAttribute('src')?.trim() || element.src?.trim() || ''
      return /^https?:/i.test(resolved) ? resolved : null
    }
    return null
  }

  function trackElement(element, url) {
    const previousUrl = elementUrl.get(element)
    if (previousUrl && previousUrl !== url) {
      const prevSet = elementsByUrl.get(previousUrl)
      if (prevSet) {
        prevSet.delete(element)
        if (prevSet.size === 0) elementsByUrl.delete(previousUrl)
      }
      clearElementStamp(element)
    }
    elementUrl.set(element, url)
    let set = elementsByUrl.get(url)
    if (!set) {
      set = new Set()
      elementsByUrl.set(url, set)
    }
    set.add(element)
  }

  function unwatchPendingMedia(node) {
    if (!pendingMedia.has(node)) return
    pendingMedia.delete(node)
    pendingResizeObserver?.unobserve(node)
  }

  function unwatchPendingOwner(owner) {
    for (const [node, entry] of Array.from(pendingMedia.entries())) {
      if (entry.owner === owner) {
        unwatchPendingMedia(node)
      }
    }
  }

  function refreshPendingMediaNode(node) {
    if (!restyleActive) return
    const pending = pendingMedia.get(node)
    if (!pending) return
    if (!node.isConnected || !pending.owner.isConnected) {
      unwatchPendingMedia(node)
      return
    }
    // Still too small to be the link's picture, and still on its way.
    if (!isPicture(node) && pending.arriving === isArriving(node)) return
    const mark = markOf(pending.owner)
    if (mark) applyStamp(pending.owner, mark)
  }

  function onMediaLoadCapture(event) {
    const target = event.target
    if (target instanceof Element && pendingMedia.has(target)) {
      refreshPendingMediaNode(target)
    }
  }

  /** Whether an image or a video is large enough to carry a picture's marks. */
  function isPicture(node) {
    const rect = overlay?.measureMediaRect ? overlay.measureMediaRect(node, window) : node.getBoundingClientRect()
    const minSize = overlay?.MIN_MEDIA_SIZE ?? 48
    return overlay?.isEligibleMediaRect
      ? overlay.isEligibleMediaRect(rect, minSize)
      : rect.width >= minSize && rect.height >= minSize
  }

  /** How long a box kept for a picture is given to get one, in milliseconds, before its link counts as text. */
  const FRAME_WAIT_MS = 4000
  /** @type {WeakMap<Element, number>} */
  const framesSince = new WeakMap()

  /** Whether a link looks like the box a site keeps for a picture it adds later: large, with a page count at most. */
  function isEmptyFrame(element, textLength, rect) {
    if (textLength === 0 || textLength > 8 || rect.width < 96 || rect.height < 96) return false
    const since = framesSince.get(element)
    if (since !== undefined) return performance.now() - since < FRAME_WAIT_MS
    framesSince.set(element, performance.now())
    setTimeout(() => {
      const mark = markOf(element)
      if (mark) applyStamp(element, mark)
    }, FRAME_WAIT_MS + 50)
    return true
  }

  /** Whether an image or a video has no size yet because it hasn't loaded: it may still become its link's picture. */
  function isArriving(node) {
    const rect = node.getBoundingClientRect()
    if (rect.width > 0 && rect.height > 0) return false
    if (node.tagName === 'IMG') return !node.complete && Boolean(node.currentSrc || node.getAttribute('src') || node.srcset)
    return node.tagName === 'VIDEO' && node.readyState === 0 && node.networkState !== 3
  }

  function ensurePendingWatchers() {
    if (!pendingResizeObserver && typeof ResizeObserver === 'function') {
      pendingResizeObserver = new ResizeObserver((entries) => {
        for (const entry of entries) {
          refreshPendingMediaNode(entry.target)
        }
      })
    }
    if (!loadListenerAttached) {
      document.addEventListener('load', onMediaLoadCapture, true)
      document.addEventListener('error', onMediaLoadCapture, true)
      loadListenerAttached = true
    }
  }

  function stopPendingWatchers() {
    pendingMedia.clear()
    if (pendingResizeObserver) {
      pendingResizeObserver.disconnect()
      pendingResizeObserver = null
    }
    if (loadListenerAttached) {
      document.removeEventListener('load', onMediaLoadCapture, true)
      document.removeEventListener('error', onMediaLoadCapture, true)
      loadListenerAttached = false
    }
  }

  function watchPendingMedia(node, owner) {
    ensurePendingWatchers()
    const known = pendingMedia.has(node)
    pendingMedia.set(node, { owner, arriving: isArriving(node) })
    // Watching it again would tell its size again, and so on.
    if (!known) pendingResizeObserver?.observe(node)
  }

  /** Watches the images and videos of `owner` that aren't its picture, and no others of it. */
  function watchPendingOf(owner, nodes) {
    const kept = new Set(nodes)
    for (const [node, entry] of Array.from(pendingMedia.entries())) {
      if (entry.owner === owner && !kept.has(node)) unwatchPendingMedia(node)
    }
    for (const node of nodes) watchPendingMedia(node, owner)
  }

  function clearElementStamp(element) {
    element.removeAttribute('data-tsundoku-status')
    element.removeAttribute('data-tsundoku-state')
    element.removeAttribute('data-tsundoku-kind')
    element.removeAttribute('data-tsundoku-pos')
    element.removeAttribute('data-tsundoku-inline-media')
    element.removeAttribute('data-tsundoku-media')
    restoreTitle(element)
    touchedElements.delete(element)
    unwatchPendingOwner(element)
    overlayManager?.removeOwner(element)
    plainLinks.delete(element)
    awaitingPicture.delete(element)
    // The title beside a picture that lost its marks may get its own back.
    if (restyleActive) scheduleSettleTitles()
  }

  /** Adds what a mark says to an element's own tooltip. */
  function setTitle(element, label) {
    if (!originalTitles.has(element)) {
      originalTitles.set(element, {
        hasTitle: element.hasAttribute('title'),
        value: element.getAttribute('title') ?? '',
      })
    }
    const own = originalTitles.get(element).value.trim()
    element.setAttribute('title', own ? `${own} — ${label}` : label)
  }

  function restoreTitle(element) {
    const saved = originalTitles.get(element)
    if (!saved) return
    if (saved.hasTitle) element.setAttribute('title', saved.value)
    else element.removeAttribute('title')
    originalTitles.delete(element)
  }

  function clearAllStamps() {
    hideDownloaded = false
    for (const card of Array.from(hiddenCards.keys())) showCard(card)
    for (const element of Array.from(followingLinks)) clearFollowing(element)
    for (const element of Array.from(touchedElements)) {
      clearElementStamp(element)
    }
    touchedElements.clear()
    plainLinks.clear()
    awaitingPicture.clear()
    stopPendingWatchers()
    overlayManager?.clear()
  }

  function inspectCandidateMedia(element) {
    const isAnchor = element.matches('a, area')
    const mediaNodes = isAnchor ? Array.from(element.querySelectorAll('img, video')) : [element]
    const eligibleMedia = mediaNodes.filter(isPicture)
    const smallMedia = mediaNodes.filter((node) => !eligibleMedia.includes(node))

    const textLength = isAnchor ? (element.textContent || '').trim().length : 0
    const ownRect = isAnchor ? element.getBoundingClientRect() : null
    const awaitsPicture = isAnchor && mediaNodes.length === 0 && isEmptyFrame(element, textLength, ownRect)
    const bg = isAnchor ? window.getComputedStyle(element).backgroundImage : ''
    const hasBackgroundImage = Boolean(bg && bg !== 'none')
    const kind = overlay?.classifyCandidateElement
      ? overlay.classifyCandidateElement({
          isAnchor,
          hasMediaNodes: mediaNodes.length > 0,
          eligibleMediaCount: eligibleMedia.length,
          hasPendingZeroMedia: awaitsPicture || smallMedia.some(isArriving),
          textLength,
          ownRect,
          hasBackgroundImage,
        })
      : eligibleMedia.length > 0
        ? 'media'
        : textLength > 0
          ? 'link'
          : 'skip'

    return {
      isAnchor,
      kind,
      eligibleMedia,
      smallMedia,
      usesBackgroundMedia: isAnchor && eligibleMedia.length === 0 && kind === 'media',
    }
  }

  /** Marks an element as its address's mark says, or leaves it unmarked while it can't show one.
   * @param {Element} element
   * @param {Mark} mark */
  function applyStamp(element, mark) {
    if (!restyleActive || !element.isConnected) return
    if (element.tagName === 'IMG' && element.closest('a[data-tsundoku-status], area[data-tsundoku-status]')) {
      return
    }
    const inspection = inspectCandidateMedia(element)
    if (inspection.kind === 'skip' || inspection.kind === 'media-pending') {
      if (touchedElements.has(element)) clearElementStamp(element)
      watchPendingOf(element, inspection.smallMedia)
      if (inspection.kind === 'media-pending') awaitingPicture.add(element)
      scheduleSettleTitles()
      return
    }
    awaitingPicture.delete(element)
    watchPendingOf(element, inspection.smallMedia)
    scheduleSettleTitles()

    clearFollowing(element)
    element.removeAttribute('data-tsundoku-pos')
    element.removeAttribute('data-tsundoku-inline-media')
    element.setAttribute('data-tsundoku-status', mark.status)
    element.setAttribute('data-tsundoku-state', mark.state)
    element.setAttribute('data-tsundoku-kind', inspection.kind)

    if (inspection.kind === 'media') {
      if (!inspection.usesBackgroundMedia) overlayManager?.removeTarget(element)
      if (inspection.isAnchor) {
        for (const nestedImg of element.querySelectorAll('img[data-tsundoku-status]')) {
          clearElementStamp(nestedImg)
        }
      }
      const targetMedia = inspection.usesBackgroundMedia ? [element] : inspection.eligibleMedia
      const targetSet = new Set(targetMedia)
      for (const existingNode of element.querySelectorAll(`[${overlay?.MEDIA_MARKER_ATTR ?? 'data-tsundoku-media'}="1"]`)) {
        if (!targetSet.has(existingNode)) overlayManager?.removeTarget(existingNode)
      }
      for (const mediaNode of targetMedia) {
        overlayManager?.setTarget(mediaNode, element, mark, workOf(element))
      }
    } else {
      for (const node of element.querySelectorAll('[data-tsundoku-media="1"]')) overlayManager?.removeTarget(node)
      overlayManager?.setLink(element, mark, workOf(element))
    }

    setTitle(element, titleOf(mark))
    touchedElements.add(element)
  }

  /** What an element leads to: its work's name, or its address when Tsundoku didn't name it. */
  function workOf(element) {
    const url = elementUrl.get(element)
    return url ? (workByUrl.get(url) ?? url.split('#')[0]) : null
  }

  /** Whether `around` holds a link to another work than `work`: then it's a list of works, not one work's card. A
   * profile or a tag beside the title isn't a work, so only links Tsundoku names, or with a picture of their own, count. */
  function holdsOtherWork(around, work) {
    for (const element of around.querySelectorAll('a[href], area[href]')) {
      const url = elementUrl.get(element)
      if (!url || workOf(element) === work) continue
      if (workByUrl.has(url)) return true
      for (const image of element.querySelectorAll('img, video')) {
        const rect = image.getBoundingClientRect()
        if (rect.width >= 96 && rect.height >= 96) return true
      }
    }
    return false
  }

  /** `holdsOtherWork`, looked up once for each element and work while the page doesn't change. */
  function listFinder() {
    const lists = new Map()
    return (around, work) => {
      const known = lists.get(around) ?? new Map()
      lists.set(around, known)
      if (!known.has(work)) known.set(work, holdsOtherWork(around, work))
      return known.get(work)
    }
  }

  /** The closest element around both. */
  function sharedParent(a, b) {
    let around = a.parentElement
    while (around && !around.contains(b)) around = around.parentElement
    return around
  }

  let settleQueued = false

  /** Once the marks of this turn are set, and before the page is drawn. */
  function scheduleSettleTitles() {
    if (settleQueued) return
    settleQueued = true
    queueMicrotask(() => {
      settleQueued = false
      if (!restyleActive) return
      settleTitles()
      settleFollowing()
      settleHidden()
    })
  }

  /**
   * Marks each work once in its card: a title beside its work's marked picture (or one on its way) stays plain, and
   * gets its own mark back when the picture loses its own.
   */
  function settleTitles() {
    const picturesOf = new Map()
    if (restyleStyle && (restyleStyle.images !== 'none' || restyleStyle.imagesBadge)) {
      for (const element of [...touchedElements, ...awaitingPicture]) {
        if (!element.isConnected || element.getAttribute('data-tsundoku-kind') === 'link') continue
        const work = workOf(element)
        if (work) picturesOf.set(work, [...(picturesOf.get(work) ?? []), element])
      }
    }
    const isList = listFinder()
    const besidePicture = (link) => {
      const work = workOf(link)
      return (picturesOf.get(work) ?? []).some((picture) => {
        const around = sharedParent(link, picture)
        return Boolean(around) && around !== document.body && around !== document.documentElement && !isList(around, work)
      })
    }

    for (const element of Array.from(touchedElements)) {
      if (element.getAttribute('data-tsundoku-kind') !== 'link' || !besidePicture(element)) continue
      clearElementStamp(element)
      plainLinks.add(element)
    }
    for (const element of Array.from(plainLinks)) {
      if (!element.isConnected) plainLinks.delete(element)
      else if (!besidePicture(element)) {
        plainLinks.delete(element)
        const mark = markOf(element)
        if (mark) applyStamp(element, mark)
      }
    }
  }

  // Hiding what's already downloaded, chosen for the site in the popup -----------------------------------------------

  let hideDownloaded = false
  /** The works that finished downloading on a page that hides them, with its address: they stay in sight there, so
   * nothing goes away under the pointer. @type {Map<string | undefined, string>} */
  const doneSince = new Map()
  /** What's hidden, with the work it's the card of. @type {Map<Element, string>} */
  const hiddenCards = new Map()

  /** What never belongs to one work's card, even when it holds a single one. */
  const AROUND_CARDS =
    'body, html, main, ul, ol, menu, table, thead, tbody, nav, aside, form, dialog, [role="main"], [role="list"], [role="grid"], [role="feed"], [role="tabpanel"], [role="dialog"]'
  /** What a card never holds, unless it's its title. */
  const NOT_IN_CARDS =
    'h1, h2, nav, main, textarea, input:not([type]), input[type="text"], input[type="search"], [role="search"]'
  /** Words of its own beside a link, not in another one, from which it's part of a text rather than of a card. */
  const WORDS_OF_A_TEXT = 4

  /** Whether a link is in the middle of a text, such as a comment or a description. */
  function isInText(link) {
    if (link.querySelector('img, video') || lengthOf(link) === 0) return false
    let block = link.parentElement
    while (block && /^(inline|contents)$/.test(getComputedStyle(block).display)) block = block.parentElement
    if (!block) return false
    let words = 0
    const texts = document.createTreeWalker(block, NodeFilter.SHOW_TEXT)
    for (let node = texts.nextNode(); node && words < WORDS_OF_A_TEXT; node = texts.nextNode()) {
      if (!node.parentElement?.closest('a, script, style')) words += node.data.split(/\s+/).filter((word) => /\p{L}/u.test(word)).length
    }
    return words >= WORDS_OF_A_TEXT
  }

  /** Whether a work is only named by its address: its site isn't one Tsundoku can tell works on. */
  const isAddress = (work) => /^https?:/.test(work)

  const lengthOf = (element) => (element.textContent || '').trim().length

  /** What looks the same beside an element and leads somewhere else: where Tsundoku can't tell works, each may be one. */
  function likesOf(element, work) {
    return Array.from(element.parentElement?.children ?? []).filter((beside) => {
      if (beside === element || beside.tagName !== element.tagName || beside.className !== element.className) return false
      const links = beside.matches('a[href]') ? [beside] : Array.from(beside.querySelectorAll('a[href]'))
      return links.some((link) => workOf(link) !== work)
    })
  }

  /** Whether a link is the title of a line of text, with its author or its comments after it. */
  function isTitleAmong(link, others) {
    const line = link.getBoundingClientRect()
    if (!link.matches('a') || link.querySelector('img, video') || line.height === 0) return false
    return [link, ...others].every((each) => {
      const rect = each.getBoundingClientRect()
      const isOnLine = rect.top < line.bottom && rect.bottom > line.top && getComputedStyle(each).display.startsWith('inline')
      return isOnLine && (each === link || lengthOf(each) * 1.5 <= lengthOf(link))
    })
  }

  /** Whether `around` is more than the card of `work`, which it holds as `card`: a section with a title of its own, a
   * part of the page, or a list with room for more. */
  function isMoreThanCard(around, card, work) {
    if (around.matches(AROUND_CARDS)) return true
    if (isAddress(work)) {
      const others = likesOf(card, work)
      if (others.length > 0 && !(isTitleAmong(card, others) && likesOf(around, work).length > 0)) return true
    }
    if (around.matches('header, footer') && !around.closest('article, li, [role="article"]')) return true
    const leadsThere = (element) => workOf(element) === work
    for (const inside of around.querySelectorAll(NOT_IN_CARDS)) {
      if (card.contains(inside)) continue
      const isItsTitle =
        /^H[12]$/.test(inside.tagName) &&
        (Array.from(inside.querySelectorAll('a[href]')).some(leadsThere) || leadsThere(inside.closest('a[href]') ?? inside))
      if (!isItsTitle) return true
    }
    // The only card of a list as wide as the page.
    const [outer, inner] = [around.getBoundingClientRect(), card.getBoundingClientRect()]
    return around.childElementCount === 1 && inner.width >= 96 && inner.height >= 96 && outer.width > inner.width * 1.6
  }

  /** Whether a link is only a button with an icon, such as a player's Next: it shows no work by itself. */
  function isIconButton(link) {
    if (lengthOf(link) > 0 || link.querySelector('img, video')) return false
    const rect = link.getBoundingClientRect()
    return (rect.width < 96 || rect.height < 96) && getComputedStyle(link).backgroundImage === 'none'
  }

  /** The whole card of a work on the page, from a link to it: as far around it as nothing else is. A picture without a
   * link, or a link in a text, has none, and is hidden alone. Null for a button. */
  function cardOf(element, work, isList) {
    const known = element.closest('[data-tsundoku-hidden]')
    // Kept as it was found: nothing has a size any more once it's hidden.
    if (known && hiddenCards.get(known) === work && !holdsOtherWork(known, work)) return known
    if (!element.matches('a, area')) return element
    if (isIconButton(element)) return null
    if (isInText(element)) return element
    let card = element
    for (let around = card.parentElement; around; around = around.parentElement) {
      if (isList(around, work) || isMoreThanCard(around, card, work)) break
      card = around
    }
    return card
  }

  function showCard(card) {
    hiddenCards.delete(card)
    card.removeAttribute('data-tsundoku-hidden')
    // It had no size while it was hidden, so what's in it may have missed its marks.
    for (const element of [card, ...card.querySelectorAll('a[href], area[href], img[src]')]) {
      const mark = markOf(element)
      if (mark) applyStamp(element, mark)
    }
  }

  /** Hides the cards of the works that were downloaded before this page was opened, and shows the others again. */
  function settleHidden() {
    if (!hideDownloaded && hiddenCards.size === 0) return
    const wanted = new Map()
    const here = pageAddress()
    // A work's own page is about it.
    const own = workByUrl.get(here)
    const isList = listFinder()
    for (const [url, elements] of hideDownloaded ? elementsByUrl : []) {
      const work = workByUrl.get(url)
      if (marks.get(url)?.state !== 'downloaded' || !work || work === own || doneSince.get(work) === here) continue
      // Its pictures may only be known by their address.
      if (own && isAddress(work) && !isAddress(own)) continue
      for (const element of elements) {
        if (own && !element.matches('a, area')) continue
        const card = element.isConnected ? cardOf(element, work, isList) : null
        if (card) wanted.set(card, work)
      }
    }
    for (const card of Array.from(hiddenCards.keys())) if (!wanted.has(card)) showCard(card)
    for (const [card, work] of wanted) {
      hiddenCards.set(card, work)
      card.setAttribute('data-tsundoku-hidden', '1')
    }
    overlayManager?.scheduleSync()
  }

  /** Whether an element shows on the page: a site may keep others out of sight. */
  function isOnPage(element) {
    return element.isConnected && [element, ...element.children].some((shown) => shown.checkVisibility?.() ?? true)
  }

  /** How many works the page links to, each once, and how many of them are downloaded whole. Their number isn't known
   * on a site whose works Tsundoku can't tell from its other links. */
  function countWorks() {
    const works = new Map()
    // As the page would be without anything hidden. It isn't drawn meanwhile.
    const { sheet, element: styles } = sheets.get('hidden')
    const hiding = sheet ?? styles?.sheet
    if (hiding) hiding.disabled = true
    for (const [url, elements] of elementsByUrl) {
      const work = workByUrl.get(url)
      if (!work || !Array.from(elements).some(isOnPage)) continue
      works.set(work, works.get(work) === true || marks.get(url)?.state === 'downloaded')
    }
    if (hiding) hiding.disabled = false
    const named = Array.from(works.keys())
    return {
      downloaded: Array.from(works.values()).filter(Boolean).length,
      total: named.length > 0 && named.every(isAddress) ? null : named.length,
    }
  }

  /** Whether a link names its creator, rather than showing their picture or being one of the site's tabs. */
  function namesCreator(element) {
    if (!element.isConnected || element.closest('nav, [role="navigation"], [role="tablist"], [role="tab"]')) return false
    const words = (element.textContent || '').trim()
    return words.length > 0 && words.length <= 80 && inspectCandidateMedia(element).kind === 'link'
  }

  function pageAddress() {
    return location.href.split('#')[0]
  }

  function clearFollowing(element) {
    if (!followingLinks.delete(element)) return
    element.removeAttribute('data-tsundoku-following')
    restoreTitle(element)
    overlayManager?.removeTarget(element)
  }

  /**
   * Marks the creators who are in Feeds, once where their name comes up: of several links to them side by side (a
   * picture, a name, a handle), the first one with words. Another creator's link in between starts over.
   */
  function settleFollowing() {
    const links = []
    // On a creator's own page, every link to them would say it.
    const pageOf = creatorByUrl.get(pageAddress())
    if (followed.size > 0) {
      for (const [url, elements] of elementsByUrl) {
        if (creatorByUrl.get(url) === pageOf) continue
        // A link that has a mark of its own keeps that one.
        if (!followed.has(creatorByUrl.get(url)) || marks.get(url)) continue
        for (const element of elements) if (namesCreator(element)) links.push([element, creatorByUrl.get(url)])
      }
    }
    links.sort(([a], [b]) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1))

    const wanted = new Set()
    const lastOf = new Map()
    for (const [element, creator] of links) {
      const before = lastOf.get(creator)
      if (before && !holdsOtherCreator(sharedParent(before, element), creator)) continue
      wanted.add(element)
      lastOf.set(creator, element)
    }
    for (const element of Array.from(followingLinks)) if (!wanted.has(element)) clearFollowing(element)
    for (const element of wanted) {
      if (followingLinks.has(element)) continue
      followingLinks.add(element)
      element.setAttribute('data-tsundoku-following', '1')
      setTitle(element, 'Following in Tsundoku')
      overlayManager?.setLink(element, { status: 'queued', state: 'following' })
    }
  }

  function holdsOtherCreator(around, creator) {
    for (const element of around?.querySelectorAll('a[href]') ?? []) {
      const other = creatorByUrl.get(elementUrl.get(element))
      if (other && other !== creator) return true
    }
    return false
  }

  function collectElementsFromRoot(root) {
    const collected = []
    if (!(root instanceof Element || root instanceof Document)) return collected
    // A picture added to a link later is the link's: it's looked at again.
    const around = root instanceof Element ? root.parentElement?.closest('a[href], area[href]') : null
    if (around) collected.push(around)
    if (root instanceof Element && root.matches('a[href], area[href], img[src]')) {
      collected.push(root)
    }
    for (const node of root.querySelectorAll('a[href], area[href], img[src]')) {
      collected.push(node)
    }
    return collected
  }

  function rememberWorks(reply) {
    for (const [url, work] of Object.entries(reply?.works ?? {})) workByUrl.set(url, work)
    for (const [url, creator] of Object.entries(reply?.creators ?? {})) {
      creatorByUrl.set(url, creator)
      if (reply.followed?.includes(creator)) followed.add(creator)
      else followed.delete(creator)
      scheduleSettleTitles()
    }
  }

  async function scanRoots(roots) {
    if (!restyleActive) return
    const urlsToQuery = []
    const queuedSet = new Set()

    for (const root of roots) {
      if (!root.isConnected) continue
      for (const element of collectElementsFromRoot(root)) {
        const url = candidateUrlOf(element)
        if (!url) continue
        trackElement(element, url)
        const known = marks.get(url)
        if (known) applyStamp(element, known)
        if ((!marks.has(url) || onlyTold.has(url)) && !queuedSet.has(url)) {
          queuedSet.add(url)
          urlsToQuery.push(url)
        }
      }
    }

    // Whose page this one is, if anyone's. A site may change its address without loading another page.
    const here = pageAddress()
    if (!marks.has(here) && !queuedSet.has(here)) urlsToQuery.unshift(here)

    for (let index = 0; index < urlsToQuery.length; index += CHECK_CHUNK_SIZE) {
      if (!restyleActive) return
      const chunk = urlsToQuery.slice(index, index + CHECK_CHUNK_SIZE)
      const told = chunk.filter((url) => onlyTold.delete(url))
      const reply = await askTsundoku(chunk)
      if (!restyleActive) return
      const offline = reply?.offline === true
      rememberWorks(reply)
      for (const url of chunk) {
        const mark = markIn(reply, url)
        if (mark && told.includes(url)) marks.delete(url)
        if (mark) setMark(url, mark)
        else if (offline || onlyTold.has(url)) continue
        else if (marks.get(url)) dropMark(url)
        else marks.set(url, null)
      }
    }
  }

  function scheduleScan(root) {
    if (!restyleActive || !root) return
    pendingRoots.add(root)
    if (scanTimer) clearTimeout(scanTimer)
    scanTimer = setTimeout(() => {
      scanTimer = null
      const batch = Array.from(pendingRoots)
      pendingRoots.clear()
      void scanRoots(batch)
    }, SCAN_DEBOUNCE_MS)
  }

  function pruneDisconnectedNodes() {
    for (const element of Array.from(touchedElements)) {
      if (!element.isConnected) clearElementStamp(element)
    }
    for (const element of Array.from(followingLinks)) {
      if (!element.isConnected) clearFollowing(element)
    }
    for (const [url, set] of Array.from(elementsByUrl.entries())) {
      for (const el of Array.from(set)) {
        if (!el.isConnected) set.delete(el)
      }
      if (set.size === 0) elementsByUrl.delete(url)
    }
    for (const node of Array.from(pendingMedia.keys())) {
      const entry = pendingMedia.get(node)
      if (!node.isConnected || !entry?.owner.isConnected) unwatchPendingMedia(node)
    }
    overlayManager?.pruneDisconnected()
    scheduleSettleTitles()
  }

  function schedulePrune() {
    if (!restyleActive || pruneTimer) return
    pruneTimer = setTimeout(() => {
      pruneTimer = null
      pruneDisconnectedNodes()
    }, 80)
  }

  function startObserver() {
    if (observer || !document.documentElement) return
    observer = new MutationObserver((mutations) => {
      if (!restyleActive) return
      let sawRemoval = false
      for (const mutation of mutations) {
        if (mutation.type === 'attributes' && mutation.target instanceof Element) {
          scheduleScan(mutation.target)
        } else if (mutation.type === 'childList') {
          if (mutation.removedNodes.length > 0) sawRemoval = true
          for (const node of mutation.addedNodes) {
            if (node instanceof Element) scheduleScan(node)
          }
        }
      }
      if (sawRemoval) schedulePrune()
    })
    observer.observe(document.documentElement, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ['href', 'src'],
    })
  }

  function stopObserver() {
    if (scanTimer) {
      clearTimeout(scanTimer)
      scanTimer = null
    }
    if (pruneTimer) {
      clearTimeout(pruneTimer)
      pruneTimer = null
    }
    if (followTimer) clearTimeout(followTimer)
    followTimer = null
    pendingRoots.clear()
    stopPendingWatchers()
    if (observer) {
      observer.disconnect()
      observer = null
    }
  }

  async function syncRestyleConfig() {
    const config = await browser.runtime
      .sendMessage({ type: 'restyleConfig', host: location.hostname })
      .catch(() => null)
    if (!config || !config.active) {
      restyleActive = false
      refreshController?.reset()
      stopObserver()
      removeStylesheets()
      clearAllStamps()
      return
    }
    const wasActive = restyleActive
    restyleActive = true
    restyleStyle = config.style
    // Turning it on is about everything downloaded by then.
    if (config.hideDownloaded && !hideDownloaded) doneSince.clear()
    hideDownloaded = config.hideDownloaded === true
    overlayManager?.setStyle(config.style)
    scheduleSettleTitles()
    applyStylesheets(config)
    startObserver()
    if (!wasActive && document.documentElement) {
      if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', () => scheduleScan(document.documentElement), { once: true })
      } else {
        scheduleScan(document.documentElement)
      }
    } else {
      overlayManager?.scheduleSync()
    }
  }

  browser.storage.local
    .get(['restyleEnabled'])
    .then((stored) => {
      if (stored?.restyleEnabled === true) void syncRestyleConfig()
    })
    .catch(() => null)

  browser.storage.onChanged.addListener((changes, area) => {
    if (area !== 'local') return
    if (RESTYLE_KEYS.some((key) => key in changes)) {
      void syncRestyleConfig()
    }
  })

  // Report EME-encrypted media playback so detected streams in this frame are flagged as DRM-protected.
  document.addEventListener(
    'encrypted',
    () => {
      if (!enabled) return
      void browser.runtime.sendMessage({ type: 'streamDrm', page: location.href }).catch(() => null)
    },
    true,
  )

  async function refreshTrackedStatuses() {
    if (!restyleActive) return
    pruneDisconnectedNodes()
    const trackedUrls = Array.from(elementsByUrl.keys())

    const answered = []
    for (let index = 0; index < trackedUrls.length; index += CHECK_CHUNK_SIZE) {
      if (!restyleActive) return
      const chunk = trackedUrls.slice(index, index + CHECK_CHUNK_SIZE)
      const reply = await askTsundoku(chunk)
      if (!restyleActive || !reply || reply.offline === true) return
      rememberWorks(reply)
      for (const url of chunk) answered.push([url, markIn(reply, url)])
    }

    for (const [url, mark] of answered) {
      const before = marks.get(url) ?? null
      if (!mark) {
        if (before) dropMark(url)
        else marks.set(url, null)
      } else if (!sameMark(before, mark) || before?.progress !== mark.progress) {
        setMark(url, mark)
      }
    }
    followDownloadsLeft()
  }

  const refreshController = overlay?.createVisibilityRefreshController
    ? overlay.createVisibilityRefreshController({
        isVisible: () => document.visibilityState === 'visible',
        isActive: () => restyleActive,
        runRefresh: refreshTrackedStatuses,
      })
    : null

  document.addEventListener('visibilitychange', () => {
    refreshController?.onVisibilityChange()
    followDownloadsLeft()
  })

  browser.runtime.onMessage.addListener((message) => {
    // The popup, about the page as a whole.
    if (message?.type === 'countWorks' && window === window.top) {
      return Promise.resolve(restyleActive ? countWorks() : null)
    }
    if (message?.type === 'tsundokuRefreshStatuses') {
      refreshController?.requestRefresh(message.revision)
      return undefined
    }
    if (message?.type !== 'tsundokuUrlStatus' || !message.statuses) return undefined
    for (const url of Object.keys(message.statuses)) {
      const mark = markIn(message, url)
      if (!mark) continue
      const stripped = url.split('#')[0]
      for (const tracked of new Set([url, ...elementsByUrl.keys()])) {
        if (tracked !== url && tracked.split('#')[0] !== stripped) continue
        // The extension saying a link was just sent knows less than Tsundoku's own answer, which may have come first.
        if (marks.get(tracked) && mark.status !== 'downloaded') continue
        if (!marks.has(tracked)) onlyTold.add(tracked)
        if (restyleActive) setMark(tracked, mark)
        else marks.set(tracked, mark)
      }
    }
    return undefined
  })
})()
