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
  if (window === window.top) {
    const MAX_TOASTS = 4
    const TOAST_TTL_MS = 2600
    const EXIT_MS = 160
    const reducedMotion = () => window.matchMedia?.('(prefers-reduced-motion: reduce)').matches === true

    let host = null
    let stack = null
    const active = []

    const ensureStack = () => {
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
  }

  // Opt-in page restyling for links and images already in Tsundoku (never runs when disabled or in private windows).
  if (!/^https?:$/i.test(location.protocol)) return

  const RESTYLE_KEYS = ['restyleEnabled', 'restylePreset', 'restyleCustomCss', 'restylePausedSites']
  const STATUS_TITLES = { downloaded: 'Downloaded in Tsundoku', queued: 'In Tsundoku' }
  const SCAN_DEBOUNCE_MS = 250
  const CHECK_CHUNK_SIZE = 200

  let restyleActive = false
  let observer = null
  let scanTimer = null
  let pruneTimer = null
  let pendingResizeObserver = null
  let loadListenerAttached = false
  const pendingRoots = new Set()
  /** @type {Map<string, 'downloaded' | 'queued' | null>} */
  const statusCache = new Map()
  /** @type {Map<string, Set<Element>>} */
  const elementsByUrl = new Map()
  /** @type {Map<Element, { owner: Element, status: 'downloaded' | 'queued' }>} */
  const pendingMedia = new Map()
  const elementUrl = new WeakMap()
  const originalTitles = new WeakMap()
  const touchedElements = new Set()

  const overlay = globalThis.TsundokuRestyleOverlay ?? null
  const overlayManager = overlay?.createOverlayManager?.({ doc: document, win: window }) ?? null

  let presetSheet = null
  let customSheet = null
  let presetStyleEl = null
  let customStyleEl = null

  function setSheetText(kind, cssText) {
    const isPreset = kind === 'preset'
    let sheet = isPreset ? presetSheet : customSheet
    let styleEl = isPreset ? presetStyleEl : customStyleEl
    const hasCss = typeof cssText === 'string' && cssText.trim().length > 0

    if (!hasCss) {
      if (sheet && Array.isArray(document.adoptedStyleSheets)) {
        document.adoptedStyleSheets = document.adoptedStyleSheets.filter((s) => s !== sheet)
      }
      if (styleEl) styleEl.textContent = ''
      return
    }

    if (typeof CSSStyleSheet !== 'undefined' && Array.isArray(document.adoptedStyleSheets)) {
      try {
        if (!sheet) {
          sheet = new CSSStyleSheet()
          if (isPreset) presetSheet = sheet
          else customSheet = sheet
        }
        sheet.replaceSync(cssText)
        if (!document.adoptedStyleSheets.includes(sheet)) {
          document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet]
        }
        if (styleEl) {
          styleEl.remove()
          if (isPreset) presetStyleEl = null
          else customStyleEl = null
        }
        return
      } catch {
        // Fall through to <style> element if constructed stylesheets are unsupported here.
      }
    }

    const parent = document.head ?? document.documentElement
    if (!parent) return
    if (!styleEl || !styleEl.isConnected) {
      styleEl = document.createElement('style')
      styleEl.setAttribute('data-tsundoku-restyle', kind)
      parent.append(styleEl)
      if (isPreset) presetStyleEl = styleEl
      else customStyleEl = styleEl
    }
    styleEl.textContent = cssText
  }

  function applyStylesheets(config) {
    setSheetText('preset', config.presetCss || '')
    setSheetText('custom', config.customCss || '')
  }

  function removeStylesheets() {
    setSheetText('preset', '')
    setSheetText('custom', '')
  }

  function mergeRestyleStatus(existing, incoming) {
    if (existing === 'downloaded' || incoming === 'downloaded') return 'downloaded'
    if (existing === 'queued' || incoming === 'queued') return 'queued'
    return null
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
    const url = elementUrl.get(pending.owner)
    const cached = url ? statusCache.get(url) : null
    const merged = mergeRestyleStatus(cached, pending.status)
    if (merged) applyStamp(pending.owner, merged)
  }

  function onMediaLoadCapture(event) {
    const target = event.target
    if (target instanceof Element && pendingMedia.has(target)) {
      refreshPendingMediaNode(target)
    }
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
      loadListenerAttached = false
    }
  }

  function watchPendingMedia(node, owner, status) {
    ensurePendingWatchers()
    pendingMedia.set(node, { owner, status })
    pendingResizeObserver?.observe(node)
  }

  function clearElementStamp(element) {
    element.removeAttribute('data-tsundoku-status')
    element.removeAttribute('data-tsundoku-kind')
    element.removeAttribute('data-tsundoku-pos')
    element.removeAttribute('data-tsundoku-inline-media')
    element.removeAttribute('data-tsundoku-media')
    const saved = originalTitles.get(element)
    if (saved) {
      if (saved.hasTitle) element.setAttribute('title', saved.value)
      else element.removeAttribute('title')
      originalTitles.delete(element)
    }
    touchedElements.delete(element)
    unwatchPendingOwner(element)
    overlayManager?.removeOwner(element)
  }

  function clearAllStamps() {
    for (const element of Array.from(touchedElements)) {
      clearElementStamp(element)
    }
    touchedElements.clear()
    stopPendingWatchers()
    overlayManager?.clear()
  }

  function inspectCandidateMedia(element) {
    const isAnchor = element.matches('a, area')
    const mediaNodes = isAnchor ? Array.from(element.querySelectorAll('img, video')) : [element]
    const eligibleMedia = []
    const pendingNodes = []

    for (const node of mediaNodes) {
      const rect = overlay?.measureMediaRect
        ? overlay.measureMediaRect(node, window)
        : node.getBoundingClientRect()
      const minSize = overlay?.MIN_MEDIA_SIZE ?? 48
      const isEligible = overlay?.isEligibleMediaRect
        ? overlay.isEligibleMediaRect(rect, minSize)
        : rect.width >= minSize && rect.height >= minSize
      if (isEligible) {
        eligibleMedia.push(node)
      } else if (rect.width === 0 && rect.height === 0) {
        const incompleteImg = node.tagName === 'IMG' && (!node.complete || node.naturalWidth === 0)
        const pendingVideo = node.tagName === 'VIDEO' && node.readyState === 0
        if (incompleteImg || pendingVideo) pendingNodes.push(node)
      }
    }

    const textLength = isAnchor ? (element.textContent || '').trim().length : 0
    const ownRect = isAnchor ? element.getBoundingClientRect() : null
    const bg = isAnchor ? window.getComputedStyle(element).backgroundImage : ''
    const hasBackgroundImage = Boolean(bg && bg !== 'none')
    const kind = overlay?.classifyCandidateElement
      ? overlay.classifyCandidateElement({
          isAnchor,
          hasMediaNodes: mediaNodes.length > 0,
          eligibleMediaCount: eligibleMedia.length,
          hasPendingZeroMedia: pendingNodes.length > 0,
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
      pendingNodes,
      usesBackgroundMedia: isAnchor && eligibleMedia.length === 0 && kind === 'media',
    }
  }

  function applyStamp(element, status) {
    if (!restyleActive || !element.isConnected) return
    if (element.tagName === 'IMG' && element.closest('a[data-tsundoku-status], area[data-tsundoku-status]')) {
      return
    }
    const current = element.getAttribute('data-tsundoku-status')
    const merged = mergeRestyleStatus(current === 'downloaded' || current === 'queued' ? current : null, status)
    if (!merged) return

    const inspection = inspectCandidateMedia(element)
    if (inspection.kind === 'skip') {
      clearElementStamp(element)
      return
    }
    if (inspection.kind === 'media-pending') {
      if (touchedElements.has(element)) clearElementStamp(element)
      for (const pendingNode of inspection.pendingNodes) {
        watchPendingMedia(pendingNode, element, merged)
      }
      return
    }

    element.removeAttribute('data-tsundoku-pos')
    element.removeAttribute('data-tsundoku-inline-media')
    element.setAttribute('data-tsundoku-status', merged)
    element.setAttribute('data-tsundoku-kind', inspection.kind)

    if (inspection.kind === 'media') {
      unwatchPendingOwner(element)
      for (const pendingNode of inspection.pendingNodes) {
        watchPendingMedia(pendingNode, element, merged)
      }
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
        overlayManager?.setTarget(mediaNode, element, merged)
      }
    } else {
      unwatchPendingOwner(element)
      overlayManager?.removeOwner(element)
    }

    if (!originalTitles.has(element)) {
      originalTitles.set(element, {
        hasTitle: element.hasAttribute('title'),
        value: element.getAttribute('title') ?? '',
      })
    }
    const base = originalTitles.get(element)
    const label = STATUS_TITLES[merged]
    if (base.hasTitle && base.value.trim()) {
      element.setAttribute('title', `${base.value.trim()} — ${label}`)
    } else {
      element.setAttribute('title', label)
    }
    touchedElements.add(element)
  }

  function collectElementsFromRoot(root) {
    const collected = []
    if (!(root instanceof Element || root instanceof Document)) return collected
    if (root instanceof Element && root.matches('a[href], area[href], img[src]')) {
      collected.push(root)
    }
    for (const node of root.querySelectorAll('a[href], area[href], img[src]')) {
      collected.push(node)
    }
    return collected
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
        if (statusCache.has(url)) {
          const cached = statusCache.get(url)
          if (cached) applyStamp(element, cached)
        } else if (!queuedSet.has(url)) {
          queuedSet.add(url)
          urlsToQuery.push(url)
        }
      }
    }

    for (let index = 0; index < urlsToQuery.length; index += CHECK_CHUNK_SIZE) {
      if (!restyleActive) return
      const chunk = urlsToQuery.slice(index, index + CHECK_CHUNK_SIZE)
      const reply = await browser.runtime.sendMessage({ type: 'checkUrls', urls: chunk }).catch(() => null)
      if (!restyleActive) return
      const statuses = reply?.statuses ?? {}
      const offline = reply?.offline === true
      for (const url of chunk) {
        const nextStatus = statuses[url] === 'downloaded' || statuses[url] === 'queued' ? statuses[url] : null
        if (nextStatus) {
          const merged = mergeRestyleStatus(statusCache.get(url), nextStatus)
          statusCache.set(url, merged)
          const matches = elementsByUrl.get(url)
          if (matches) {
            for (const el of matches) applyStamp(el, merged)
          }
        } else if (!offline) {
          statusCache.set(url, null)
        }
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
      stopObserver()
      removeStylesheets()
      clearAllStamps()
      return
    }
    const wasActive = restyleActive
    restyleActive = true
    overlayManager?.setPreset(config.preset)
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

  browser.runtime.onMessage.addListener((message) => {
    if (message?.type !== 'tsundokuUrlStatus' || !message.statuses) return undefined
    for (const [url, incoming] of Object.entries(message.statuses)) {
      if (incoming !== 'downloaded' && incoming !== 'queued') continue
      const merged = mergeRestyleStatus(statusCache.get(url), incoming)
      statusCache.set(url, merged)
      if (!restyleActive) continue
      const stripped = url.split('#')[0]
      for (const [trackedUrl, elements] of elementsByUrl) {
        if (trackedUrl === url || trackedUrl.split('#')[0] === stripped) {
          for (const element of elements) applyStamp(element, merged)
        }
      }
    }
    return undefined
  })
})()
