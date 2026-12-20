// Isolated content script: floating Shadow DOM video download button with drag-to-reposition and passive stream attribution.
// DOM nodes and SVG icons are constructed strictly with createElement / createElementNS.

;(() => {
  const MIN_VIDEO_WIDTH = 120
  const MIN_VIDEO_HEIGHT = 80
  const IDLE_HIDE_MS = 3000
  const DRAG_THRESHOLD_PX = 5
  const EDGE_PADDING = 4
  const MAX_BLOB_ENTRIES = 20
  const MAX_RECENT_MEDIA = 25
  const CANONICAL_PATH_RE = /\/(?:watch|shorts|status|reel|p|video|videos)(?:\/|$|\?)/i
  const DEFAULT_PLACEMENT = Object.freeze({
    anchorX: 'right',
    anchorY: 'top',
    offsetX: 12,
    offsetY: 12,
  })
  const FLOATING_KEYS = [
    'enabled',
    'floatingVideoButton',
    'floatingVideoHiddenSites',
    'floatingVideoPositions',
    'tsundokuAppearance',
    'tsundokuThemeOverride',
  ]

  function normalizeHost(value) {
    if (typeof value !== 'string') return ''
    const trimmed = value.trim().toLowerCase()
    if (!trimmed) return ''
    if (/^[a-z][a-z0-9+.-]*:\/\//i.test(trimmed)) {
      try {
        return new URL(trimmed).hostname.replace(/\.+$/, '').toLowerCase()
      } catch {
        return ''
      }
    }
    const withoutPath = trimmed.split(/[/?#]/)[0] ?? ''
    const withoutPort = withoutPath.replace(/:\d+$/, '')
    return withoutPort.replace(/^\.+|\.+$/g, '')
  }

  function normalizeOffset(value, fallback) {
    const num = Number(value)
    if (!Number.isFinite(num)) return fallback
    return Math.max(0, Math.round(num))
  }

  function normalizePlacement(raw) {
    const input = raw && typeof raw === 'object' ? raw : {}
    const anchorX = input.anchorX === 'left' || input.anchorX === 'right' ? input.anchorX : DEFAULT_PLACEMENT.anchorX
    const anchorY = input.anchorY === 'top' || input.anchorY === 'bottom' ? input.anchorY : DEFAULT_PLACEMENT.anchorY
    return {
      anchorX,
      anchorY,
      offsetX: normalizeOffset(input.offsetX, DEFAULT_PLACEMENT.offsetX),
      offsetY: normalizeOffset(input.offsetY, DEFAULT_PLACEMENT.offsetY),
    }
  }

  function isEligibleVideoRect(rect, minWidth = MIN_VIDEO_WIDTH, minHeight = MIN_VIDEO_HEIGHT) {
    if (!rect) return false
    return Number(rect.width) >= minWidth && Number(rect.height) >= minHeight
  }

  function computeButtonPosition({
    videoRect,
    buttonWidth,
    buttonHeight,
    viewportWidth,
    viewportHeight,
    placement,
  }) {
    const resolved = normalizePlacement(placement)
    const rectLeft = Number(videoRect?.left) || 0
    const rectTop = Number(videoRect?.top) || 0
    const rectWidth = Number(videoRect?.width) || 0
    const rectHeight = Number(videoRect?.height) || 0
    const rectRight = Number.isFinite(videoRect?.right) ? videoRect.right : rectLeft + rectWidth
    const rectBottom = Number.isFinite(videoRect?.bottom) ? videoRect.bottom : rectTop + rectHeight
    const bw = Math.max(0, Number(buttonWidth) || 0)
    const bh = Math.max(0, Number(buttonHeight) || 0)
    const vw = Math.max(0, Number(viewportWidth) || 0)
    const vh = Math.max(0, Number(viewportHeight) || 0)

    let left =
      resolved.anchorX === 'left'
        ? rectLeft + resolved.offsetX
        : rectRight - bw - resolved.offsetX
    let top =
      resolved.anchorY === 'top'
        ? rectTop + resolved.offsetY
        : rectBottom - bh - resolved.offsetY

    if (rectWidth > bw + EDGE_PADDING * 2) {
      left = Math.min(Math.max(left, rectLeft + EDGE_PADDING), rectRight - bw - EDGE_PADDING)
    }
    if (rectHeight > bh + EDGE_PADDING * 2) {
      top = Math.min(Math.max(top, rectTop + EDGE_PADDING), rectBottom - bh - EDGE_PADDING)
    }

    const maxViewportLeft = Math.max(EDGE_PADDING, vw - bw - EDGE_PADDING)
    const maxViewportTop = Math.max(EDGE_PADDING, vh - bh - EDGE_PADDING)
    left = Math.min(Math.max(left, EDGE_PADDING), maxViewportLeft)
    top = Math.min(Math.max(top, EDGE_PADDING), maxViewportTop)

    return {
      left: Math.round(left),
      top: Math.round(top),
    }
  }

  function placementFromDrop({ videoRect, left, top, buttonWidth, buttonHeight }) {
    const rectLeft = Number(videoRect?.left) || 0
    const rectTop = Number(videoRect?.top) || 0
    const rectWidth = Number(videoRect?.width) || 0
    const rectHeight = Number(videoRect?.height) || 0
    const rectRight = Number.isFinite(videoRect?.right) ? videoRect.right : rectLeft + rectWidth
    const rectBottom = Number.isFinite(videoRect?.bottom) ? videoRect.bottom : rectTop + rectHeight
    const bw = Math.max(0, Number(buttonWidth) || 0)
    const bh = Math.max(0, Number(buttonHeight) || 0)
    const centerX = (Number(left) || 0) + bw / 2
    const centerY = (Number(top) || 0) + bh / 2
    const videoCenterX = rectLeft + rectWidth / 2
    const videoCenterY = rectTop + rectHeight / 2

    const anchorX = centerX <= videoCenterX ? 'left' : 'right'
    const anchorY = centerY <= videoCenterY ? 'top' : 'bottom'
    const offsetX = anchorX === 'left' ? (Number(left) || 0) - rectLeft : rectRight - ((Number(left) || 0) + bw)
    const offsetY = anchorY === 'top' ? (Number(top) || 0) - rectTop : rectBottom - ((Number(top) || 0) + bh)

    return normalizePlacement({ anchorX, anchorY, offsetX, offsetY })
  }

  function isCanonicalVideoUrl(parsed) {
    if (!parsed || (parsed.protocol !== 'http:' && parsed.protocol !== 'https:')) return false
    const path = parsed.pathname.toLowerCase()
    if (path === '/watch' && parsed.searchParams.has('v')) return true
    if (CANONICAL_PATH_RE.test(path)) {
      if (path === '/watch') return parsed.searchParams.has('v')
      const segments = path.split('/').filter(Boolean)
      return segments.length >= 2
    }
    return false
  }

  function findCanonicalVideoUrl(video, locationHref) {
    if (!video || typeof video !== 'object') return null
    const baseHref = typeof locationHref === 'string' && locationHref ? locationHref : undefined
    let node = video
    for (let depth = 0; depth < 8 && node; depth += 1) {
      if (typeof node.matches === 'function' && node.matches('a[href]')) {
        const href = node.getAttribute?.('href') ?? ''
        if (href && !href.startsWith('#')) {
          try {
            const parsed = new URL(href, baseHref)
            if (isCanonicalVideoUrl(parsed)) return parsed.href
          } catch {
            /* ignore */
          }
        }
      }
      if (depth > 0 && typeof node.querySelectorAll === 'function') {
        const anchors = node.querySelectorAll('a[href]')
        for (const anchor of anchors) {
          const href = anchor.getAttribute?.('href') ?? ''
          if (!href || href.startsWith('#')) continue
          try {
            const parsed = new URL(href, baseHref)
            if (isCanonicalVideoUrl(parsed)) return parsed.href
          } catch {
            /* ignore */
          }
        }
      }
      node = node.parentElement ?? null
    }
    return null
  }

  globalThis.TsundokuVideoOverlay = {
    MIN_VIDEO_WIDTH,
    MIN_VIDEO_HEIGHT,
    IDLE_HIDE_MS,
    DRAG_THRESHOLD_PX,
    DEFAULT_PLACEMENT,
    normalizePlacement,
    isEligibleVideoRect,
    computeButtonPosition,
    placementFromDrop,
    findCanonicalVideoUrl,
  }

  const extBrowser = typeof globalThis.browser !== 'undefined' ? globalThis.browser : null
  if (!extBrowser?.runtime || typeof document === 'undefined' || typeof globalThis.addEventListener !== 'function') {
    return
  }
  if (extBrowser.extension?.inIncognitoContext) {
    return
  }

  const GUARD = Symbol.for('tsundoku.videoOverlay')
  if (globalThis[GUARD]) return
  globalThis[GUARD] = true

  const SVG_NS = 'http://www.w3.org/2000/svg'
  const THEMES = ['auto', 'light', 'dark']
  const RESOLVED_THEMES = ['light', 'dark']
  const THEME_OVERRIDES = ['follow', 'light', 'dark', 'auto']
  const ACCENTS = ['indigo', 'teal', 'green', 'amber', 'rose', 'purple', 'custom']

  const hostName = normalizeHost(globalThis.location?.hostname ?? '')
  let featureEnabled = true
  let siteHidden = false
  let placement = { ...DEFAULT_PLACEMENT }
  let appearance = { theme: 'auto', resolvedTheme: null, accent: 'indigo', customAccent: '#165e83' }
  let themeOverride = 'follow'

  /** @type {Map<string, string[]>} */
  const blobToUrls = new Map()
  /** @type {string[]} */
  const recentMediaUrls = []

  let hostEl = null
  let shadowRoot = null
  let pillEl = null
  let actionBtn = null
  let iconWrap = null
  let labelEl = null
  let hideBtn = null

  let activeVideo = null
  let pillHovered = false
  let sending = false
  let statusResetTimer = null
  let idleTimer = null
  let pointerMoveQueued = false
  let lastPointer = { x: -1, y: -1 }
  let dragState = null
  let suppressNextClick = false

  function normalizeAppearance(raw) {
    const theme = typeof raw?.theme === 'string' && THEMES.includes(raw.theme) ? raw.theme : 'auto'
    const resolvedTheme =
      theme === 'light' || theme === 'dark'
        ? theme
        : typeof raw?.resolvedTheme === 'string' && RESOLVED_THEMES.includes(raw.resolvedTheme)
          ? raw.resolvedTheme
          : null
    const accent = typeof raw?.accent === 'string' && ACCENTS.includes(raw.accent) ? raw.accent : 'indigo'
    const rawHex = typeof raw?.customAccent === 'string' ? raw.customAccent.trim().toLowerCase() : ''
    const customAccent = /^#[0-9a-f]{6}$/.test(rawHex) ? rawHex : '#165e83'
    return { theme, resolvedTheme, accent, customAccent }
  }

  function applyAppearance(raw, rawOverride) {
    appearance = normalizeAppearance(raw)
    if (rawOverride !== undefined) {
      themeOverride = typeof rawOverride === 'string' && THEME_OVERRIDES.includes(rawOverride) ? rawOverride : 'follow'
    }
    if (!hostEl) return
    const effectiveTheme =
      themeOverride !== 'follow' ? themeOverride : (appearance.resolvedTheme ?? appearance.theme)
    hostEl.setAttribute('data-theme', effectiveTheme)
    hostEl.setAttribute('data-accent', appearance.accent)
    hostEl.style.setProperty('--accent-custom', appearance.customAccent)
  }

  function createSvg(viewBox, size = 14) {
    const svg = document.createElementNS(SVG_NS, 'svg')
    svg.setAttribute('viewBox', viewBox)
    svg.setAttribute('width', String(size))
    svg.setAttribute('height', String(size))
    svg.setAttribute('fill', 'none')
    svg.setAttribute('stroke', 'currentColor')
    svg.setAttribute('stroke-width', '2')
    svg.setAttribute('stroke-linecap', 'round')
    svg.setAttribute('stroke-linejoin', 'round')
    svg.setAttribute('aria-hidden', 'true')
    return svg
  }

  function setIcon(kind) {
    if (!iconWrap) return
    iconWrap.replaceChildren()
    if (kind === 'spinner') {
      const svg = createSvg('0 0 24 24', 13)
      svg.setAttribute('class', 'ts-spin')
      const track = document.createElementNS(SVG_NS, 'circle')
      track.setAttribute('cx', '12')
      track.setAttribute('cy', '12')
      track.setAttribute('r', '9')
      track.setAttribute('stroke-opacity', '0.28')
      const arc = document.createElementNS(SVG_NS, 'path')
      arc.setAttribute('d', 'M21 12a9 9 0 0 0-9-9')
      svg.append(track, arc)
      iconWrap.append(svg)
      return
    }
    if (kind === 'check') {
      const svg = createSvg('0 0 24 24', 13)
      const path = document.createElementNS(SVG_NS, 'path')
      path.setAttribute('d', 'M20 6 9 17l-5-5')
      svg.append(path)
      iconWrap.append(svg)
      return
    }
    if (kind === 'alert') {
      const svg = createSvg('0 0 24 24', 13)
      const triangle = document.createElementNS(SVG_NS, 'path')
      triangle.setAttribute('d', 'm21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z')
      const stem = document.createElementNS(SVG_NS, 'path')
      stem.setAttribute('d', 'M12 9v4')
      const dot = document.createElementNS(SVG_NS, 'path')
      dot.setAttribute('d', 'M12 17h.01')
      svg.append(triangle, stem, dot)
      iconWrap.append(svg)
      return
    }
    const svg = createSvg('0 0 24 24', 13)
    const shaft = document.createElementNS(SVG_NS, 'path')
    shaft.setAttribute('d', 'M12 3v12')
    const head = document.createElementNS(SVG_NS, 'path')
    head.setAttribute('d', 'm7 10 5 5 5-5')
    const tray = document.createElementNS(SVG_NS, 'path')
    tray.setAttribute('d', 'M5 20h14')
    svg.append(shaft, head, tray)
    iconWrap.append(svg)
  }

  function buildCloseSvg() {
    const svg = createSvg('0 0 24 24', 11)
    svg.setAttribute('stroke-width', '2.25')
    const line1 = document.createElementNS(SVG_NS, 'path')
    line1.setAttribute('d', 'M18 6 6 18')
    const line2 = document.createElementNS(SVG_NS, 'path')
    line2.setAttribute('d', 'm6 6 12 12')
    svg.append(line1, line2)
    return svg
  }

  function buildGripSvg() {
    const svg = document.createElementNS(SVG_NS, 'svg')
    svg.setAttribute('viewBox', '0 0 10 14')
    svg.setAttribute('width', '8')
    svg.setAttribute('height', '11')
    svg.setAttribute('fill', 'currentColor')
    svg.setAttribute('aria-hidden', 'true')
    const positions = [
      [2.5, 3],
      [7.5, 3],
      [2.5, 7],
      [7.5, 7],
      [2.5, 11],
      [7.5, 11],
    ]
    for (const [cx, cy] of positions) {
      const dot = document.createElementNS(SVG_NS, 'circle')
      dot.setAttribute('cx', String(cx))
      dot.setAttribute('cy', String(cy))
      dot.setAttribute('r', '1.1')
      svg.append(dot)
    }
    return svg
  }

  function overlayCss() {
    return `
:host {
  color-scheme: light dark;
  position: fixed;
  top: 0;
  left: 0;
  width: 0;
  height: 0;
  z-index: 2147483646;
  pointer-events: none;
  font-family: "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif;
  --accent: light-dark(#165e83, #79b4da);
  --accent-fill: light-dark(#165e83, #236e98);
  --pill-bg: light-dark(rgb(250 250 252 / 0.92), rgb(26 26 30 / 0.88));
  --pill-bg-hover: light-dark(rgb(255 255 255 / 0.98), rgb(38 38 44 / 0.95));
  --pill-fg: light-dark(#1b1b1b, #f3f3f3);
  --pill-muted: light-dark(#5e5e5e, #a8a8a8);
  --pill-line: light-dark(rgb(0 0 0 / 0.14), rgb(255 255 255 / 0.18));
  --pill-success: light-dark(#0f7b0f, #6ccb5f);
  --pill-warning: light-dark(#9a5b00, #e8b04a);
  --pill-danger: light-dark(#b3261e, #f87171);
}
:host([data-theme="light"]) { color-scheme: light; }
:host([data-theme="dark"]) { color-scheme: dark; }
:host([data-accent="indigo"]) { --accent: light-dark(#165e83, #79b4da); --accent-fill: light-dark(#165e83, #236e98); }
:host([data-accent="teal"]) { --accent: light-dark(#0f6b6b, #5cc4c0); --accent-fill: light-dark(#0f6b6b, #167570); }
:host([data-accent="green"]) { --accent: light-dark(#2e6b31, #8cc98f); --accent-fill: light-dark(#2e6b31, #2f7536); }
:host([data-accent="amber"]) { --accent: light-dark(#875400, #e0b062); --accent-fill: light-dark(#875400, #8f5c00); }
:host([data-accent="rose"]) { --accent: light-dark(#a3324f, #ee8fa6); --accent-fill: light-dark(#a3324f, #a03652); }
:host([data-accent="purple"]) { --accent: light-dark(#5b3a9a, #b39ae6); --accent-fill: light-dark(#5b3a9a, #6243a8); }
:host([data-accent="custom"]) {
  --accent: light-dark(
    oklch(from var(--accent-custom, #165e83) 0.46 min(c, 0.15) h),
    oklch(from var(--accent-custom, #165e83) 0.76 min(c, 0.12) h)
  );
  --accent-fill: light-dark(
    oklch(from var(--accent-custom, #165e83) 0.46 min(c, 0.15) h),
    oklch(from var(--accent-custom, #165e83) 0.5 min(c, 0.14) h)
  );
}
.ts-pill {
  position: fixed;
  display: inline-flex;
  align-items: center;
  gap: 2px;
  height: 28px;
  padding: 2px 3px 2px 5px;
  border-radius: 9999px;
  border: 1px solid var(--pill-line);
  background: var(--pill-bg);
  color: var(--pill-fg);
  box-shadow: 0 4px 14px rgb(0 0 0 / 0.24);
  backdrop-filter: blur(10px);
  -webkit-backdrop-filter: blur(10px);
  pointer-events: auto;
  opacity: 0;
  transform: scale(0.96);
  transition: opacity 150ms ease, transform 150ms ease, background-color 120ms ease, border-color 120ms ease;
  user-select: none;
  touch-action: none;
  box-sizing: border-box;
  visibility: hidden;
}
.ts-pill[data-visible="true"] {
  opacity: 1;
  transform: scale(1);
  visibility: visible;
}
.ts-pill:hover {
  background: var(--pill-bg-hover);
}
.ts-pill[data-dragging="true"] {
  cursor: grabbing;
  opacity: 0.95;
  transition: none;
}
.ts-pill[data-tone="success"] {
  border-color: var(--pill-success);
  color: var(--pill-success);
}
.ts-pill[data-tone="warning"] {
  border-color: var(--pill-warning);
  color: var(--pill-warning);
}
.ts-pill[data-tone="danger"] {
  border-color: var(--pill-danger);
  color: var(--pill-danger);
}
.ts-pill[data-tone="accent"] {
  border-color: var(--accent);
  color: var(--accent);
}
.ts-grip {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 12px;
  height: 22px;
  color: var(--pill-muted);
  cursor: grab;
  flex-shrink: 0;
}
.ts-pill[data-dragging="true"] .ts-grip {
  cursor: grabbing;
}
.ts-action {
  appearance: none;
  border: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  font-size: 11.5px;
  font-weight: 600;
  line-height: 1;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 22px;
  padding: 0 5px 0 3px;
  border-radius: 9999px;
  cursor: pointer;
  white-space: nowrap;
}
.ts-action:focus-visible,
.ts-hide:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}
.ts-action:disabled {
  cursor: default;
}
.ts-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--accent);
}
.ts-pill[data-tone="success"] .ts-icon { color: var(--pill-success); }
.ts-pill[data-tone="warning"] .ts-icon { color: var(--pill-warning); }
.ts-pill[data-tone="danger"] .ts-icon { color: var(--pill-danger); }
.ts-hide {
  appearance: none;
  border: 0;
  background: transparent;
  color: var(--pill-muted);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  padding: 0;
  border-radius: 9999px;
  cursor: pointer;
  flex-shrink: 0;
  transition: background-color 120ms ease, color 120ms ease;
}
.ts-hide:hover {
  background: light-dark(rgb(0 0 0 / 0.08), rgb(255 255 255 / 0.14));
  color: var(--pill-fg);
}
.ts-spin {
  animation: ts-rotate 750ms linear infinite;
}
@keyframes ts-rotate {
  from { transform: rotate(0deg); }
  to { transform: rotate(360deg); }
}
@media (prefers-reduced-motion: reduce) {
  .ts-pill,
  .ts-hide {
    transition: none !important;
  }
  .ts-spin {
    animation: none !important;
  }
}
`
  }

  function ensureHostParent() {
    const targetParent = document.fullscreenElement || document.documentElement || document.body
    if (hostEl && targetParent && hostEl.parentNode !== targetParent) {
      targetParent.append(hostEl)
    }
  }

  function ensureUi() {
    if (hostEl) {
      ensureHostParent()
      return
    }
    const parent = document.fullscreenElement || document.documentElement || document.body
    if (!parent) return

    hostEl = document.createElement('tsundoku-video-btn')
    shadowRoot = hostEl.attachShadow({ mode: 'closed' })

    const style = document.createElement('style')
    style.textContent = overlayCss()

    pillEl = document.createElement('div')
    pillEl.className = 'ts-pill'
    pillEl.setAttribute('data-visible', 'false')
    pillEl.setAttribute('data-tone', 'neutral')

    const grip = document.createElement('span')
    grip.className = 'ts-grip'
    grip.setAttribute('title', 'Drag to Reposition')
    grip.append(buildGripSvg())

    actionBtn = document.createElement('button')
    actionBtn.type = 'button'
    actionBtn.className = 'ts-action'
    actionBtn.setAttribute('title', 'Send Video to Tsundoku')

    iconWrap = document.createElement('span')
    iconWrap.className = 'ts-icon'
    setIcon('download')

    labelEl = document.createElement('span')
    labelEl.textContent = 'Tsundoku'
    actionBtn.append(iconWrap, labelEl)

    hideBtn = document.createElement('button')
    hideBtn.type = 'button'
    hideBtn.className = 'ts-hide'
    hideBtn.setAttribute('title', 'Hide on This Site')
    hideBtn.setAttribute('aria-label', 'Hide on This Site')
    hideBtn.append(buildCloseSvg())

    pillEl.append(grip, actionBtn, hideBtn)
    shadowRoot.append(style, pillEl)
    parent.append(hostEl)
    applyAppearance(appearance)

    pillEl.addEventListener('pointerenter', () => {
      pillHovered = true
      clearIdleTimer()
    })
    pillEl.addEventListener('pointerleave', () => {
      pillHovered = false
      scheduleIdleHide()
    })

    pillEl.addEventListener('pointerdown', (event) => {
      if (event.button !== 0 || event.target === hideBtn || hideBtn.contains(event.target)) return
      if (!activeVideo) return
      const rect = pillEl.getBoundingClientRect()
      dragState = {
        pointerId: event.pointerId,
        startX: event.clientX,
        startY: event.clientY,
        origLeft: rect.left,
        origTop: rect.top,
        dragging: false,
      }
    })

    pillEl.addEventListener('pointermove', (event) => {
      if (!dragState || event.pointerId !== dragState.pointerId || !activeVideo) return
      const dx = event.clientX - dragState.startX
      const dy = event.clientY - dragState.startY
      if (!dragState.dragging) {
        if (Math.hypot(dx, dy) < DRAG_THRESHOLD_PX) return
        dragState.dragging = true
        suppressNextClick = true
        pillEl.setAttribute('data-dragging', 'true')
        try {
          pillEl.setPointerCapture(event.pointerId)
        } catch {
          /* ignore */
        }
      }
      const videoRect = activeVideo.getBoundingClientRect()
      const btnRect = pillEl.getBoundingClientRect()
      const clampedLeft = Math.min(
        Math.max(dragState.origLeft + dx, EDGE_PADDING),
        Math.max(EDGE_PADDING, window.innerWidth - btnRect.width - EDGE_PADDING),
      )
      const clampedTop = Math.min(
        Math.max(dragState.origTop + dy, EDGE_PADDING),
        Math.max(EDGE_PADDING, window.innerHeight - btnRect.height - EDGE_PADDING),
      )
      const boundedLeft =
        videoRect.width > btnRect.width + EDGE_PADDING * 2
          ? Math.min(Math.max(clampedLeft, videoRect.left + EDGE_PADDING), videoRect.right - btnRect.width - EDGE_PADDING)
          : clampedLeft
      const boundedTop =
        videoRect.height > btnRect.height + EDGE_PADDING * 2
          ? Math.min(Math.max(clampedTop, videoRect.top + EDGE_PADDING), videoRect.bottom - btnRect.height - EDGE_PADDING)
          : clampedTop
      pillEl.style.left = `${Math.round(boundedLeft)}px`
      pillEl.style.top = `${Math.round(boundedTop)}px`
      event.preventDefault()
    })

    const finishDrag = (event) => {
      if (!dragState || event.pointerId !== dragState.pointerId) return
      const wasDragging = dragState.dragging
      dragState = null
      pillEl.removeAttribute('data-dragging')
      if (!wasDragging || !activeVideo) return
      try {
        pillEl.releasePointerCapture(event.pointerId)
      } catch {
        /* ignore */
      }
      const btnRect = pillEl.getBoundingClientRect()
      const videoRect = activeVideo.getBoundingClientRect()
      placement = placementFromDrop({
        videoRect,
        left: btnRect.left,
        top: btnRect.top,
        buttonWidth: btnRect.width,
        buttonHeight: btnRect.height,
      })
      positionForActiveVideo()
      if (hostName) {
        void extBrowser.runtime
          .sendMessage({ type: 'saveFloatingVideoPosition', host: hostName, placement })
          .catch(() => null)
      }
      scheduleIdleHide()
    }

    pillEl.addEventListener('pointerup', finishDrag)
    pillEl.addEventListener('pointercancel', finishDrag)

    actionBtn.addEventListener('click', (event) => {
      event.preventDefault()
      event.stopPropagation()
      if (suppressNextClick) {
        suppressNextClick = false
        return
      }
      if (!sending && activeVideo) {
        void handleSendClick(activeVideo)
      }
    })

    hideBtn.addEventListener('click', (event) => {
      event.preventDefault()
      event.stopPropagation()
      siteHidden = true
      hidePill()
      if (hostName) {
        void extBrowser.runtime
          .sendMessage({ type: 'hideFloatingVideoSite', host: hostName })
          .catch(() => null)
      }
    })
  }

  function clearIdleTimer() {
    if (idleTimer) {
      clearTimeout(idleTimer)
      idleTimer = null
    }
  }

  function scheduleIdleHide() {
    clearIdleTimer()
    if (pillHovered || sending || dragState?.dragging || !activeVideo) return
    idleTimer = setTimeout(() => {
      if (!pillHovered && !sending && !dragState?.dragging) {
        hidePill()
      }
    }, IDLE_HIDE_MS)
  }

  function hidePill() {
    clearIdleTimer()
    if (pillEl) {
      pillEl.setAttribute('data-visible', 'false')
    }
  }

  function setStatus(tone, icon, text, autoReset = true) {
    if (!pillEl || !labelEl) return
    if (statusResetTimer) {
      clearTimeout(statusResetTimer)
      statusResetTimer = null
    }
    pillEl.setAttribute('data-tone', tone)
    setIcon(icon)
    labelEl.textContent = text
    positionForActiveVideo()
    if (autoReset) {
      statusResetTimer = setTimeout(() => {
        if (!sending && pillEl && labelEl) {
          pillEl.setAttribute('data-tone', 'neutral')
          setIcon('download')
          labelEl.textContent = 'Tsundoku'
          positionForActiveVideo()
          scheduleIdleHide()
        }
      }, 2400)
    }
  }

  function collectCandidateUrls(videoSrc) {
    const urls = []
    if (videoSrc && /^blob:/i.test(videoSrc)) {
      const mapped = blobToUrls.get(videoSrc)
      if (Array.isArray(mapped)) {
        for (const url of mapped) {
          if (!urls.includes(url)) urls.push(url)
        }
      }
    }
    for (let index = recentMediaUrls.length - 1; index >= 0; index -= 1) {
      const url = recentMediaUrls[index]
      if (!urls.includes(url)) urls.push(url)
    }
    return urls.slice(0, 20)
  }

  async function handleSendClick(video) {
    sending = true
    clearIdleTimer()
    if (actionBtn) actionBtn.disabled = true
    setStatus('accent', 'spinner', 'Sending…', false)

    const videoSrc = video.currentSrc || video.getAttribute?.('src') || ''
    const canonicalUrl = findCanonicalVideoUrl(video, globalThis.location?.href)
    const candidateUrls = collectCandidateUrls(videoSrc)

    let reply
    try {
      reply = await extBrowser.runtime.sendMessage({
        type: 'floatingVideoSend',
        host: hostName,
        pageUrl: globalThis.location?.href ?? '',
        frameUrl: globalThis.location?.href ?? '',
        canonicalUrl,
        videoSrc,
        candidateUrls,
      })
    } catch {
      reply = { ok: false, status: 'failed' }
    }

    sending = false
    if (actionBtn) actionBtn.disabled = false

    const status = reply?.status ?? (reply?.ok ? 'sent' : 'failed')
    if (status === 'sent') {
      setStatus('success', 'check', 'Sent')
    } else if (status === 'alreadyHere') {
      setStatus('warning', 'check', 'Already Here')
    } else if (status === 'drm') {
      setStatus('danger', 'alert', 'DRM')
    } else if (status === 'playVideo') {
      setStatus('warning', 'alert', 'Play Video')
    } else if (status === 'offline') {
      setStatus('danger', 'alert', 'Offline')
    } else {
      setStatus('danger', 'alert', 'Failed')
    }
  }

  function positionForActiveVideo() {
    if (!pillEl || !activeVideo || !activeVideo.isConnected) return false
    const rect = activeVideo.getBoundingClientRect()
    if (
      !isEligibleVideoRect(rect) ||
      rect.bottom <= 0 ||
      rect.right <= 0 ||
      rect.top >= window.innerHeight ||
      rect.left >= window.innerWidth
    ) {
      hidePill()
      return false
    }
    const width = pillEl.offsetWidth || 124
    const height = pillEl.offsetHeight || 28
    const pos = computeButtonPosition({
      videoRect: rect,
      buttonWidth: width,
      buttonHeight: height,
      viewportWidth: window.innerWidth,
      viewportHeight: window.innerHeight,
      placement,
    })
    pillEl.style.left = `${pos.left}px`
    pillEl.style.top = `${pos.top}px`
    return true
  }

  function showForVideo(video) {
    if (!featureEnabled || siteHidden || !video) return
    ensureUi()
    if (!pillEl) return
    activeVideo = video
    if (positionForActiveVideo()) {
      pillEl.setAttribute('data-visible', 'true')
      scheduleIdleHide()
    }
  }

  function findVideoAtPoint(x, y) {
    const videos = document.querySelectorAll('video')
    let best = null
    let bestArea = Infinity
    for (const video of videos) {
      const rect = video.getBoundingClientRect()
      if (!isEligibleVideoRect(rect)) continue
      if (x < rect.left || x > rect.right || y < rect.top || y > rect.bottom) continue
      const area = rect.width * rect.height
      if (area < bestArea) {
        best = video
        bestArea = area
      }
    }
    return best
  }

  function processPointerMove() {
    pointerMoveQueued = false
    if (!featureEnabled || siteHidden || dragState?.dragging) return
    if (pillHovered) {
      clearIdleTimer()
      return
    }
    const video = findVideoAtPoint(lastPointer.x, lastPointer.y)
    if (video) {
      showForVideo(video)
    } else if (activeVideo && !sending) {
      scheduleIdleHide()
    }
  }

  function applyConfig(config) {
    if (!config) return
    featureEnabled = config.active !== false && config.enabled !== false
    siteHidden = config.hidden === true
    if (config.placement) placement = normalizePlacement(config.placement)
    if (config.appearance || config.themeOverride !== undefined) {
      applyAppearance(config.appearance ?? appearance, config.themeOverride)
    }
    if (!featureEnabled || siteHidden) {
      activeVideo = null
      hidePill()
    }
  }

  async function syncConfig() {
    const config = await extBrowser.runtime
      .sendMessage({ type: 'floatingVideoConfig', host: hostName })
      .catch(() => null)
    if (config) applyConfig(config)
  }

  document.addEventListener('tsundoku:media-probe', (event) => {
    const detail = event?.detail
    if (!detail || typeof detail !== 'object') return
    if (detail.kind === 'media' && typeof detail.url === 'string' && /^https?:/i.test(detail.url)) {
      const idx = recentMediaUrls.indexOf(detail.url)
      if (idx >= 0) recentMediaUrls.splice(idx, 1)
      recentMediaUrls.push(detail.url)
      if (recentMediaUrls.length > MAX_RECENT_MEDIA) {
        recentMediaUrls.splice(0, recentMediaUrls.length - MAX_RECENT_MEDIA)
      }
    } else if (detail.kind === 'mse' && typeof detail.blobUrl === 'string' && Array.isArray(detail.urls)) {
      const clean = detail.urls.filter((url) => typeof url === 'string' && /^https?:/i.test(url))
      if (clean.length === 0) return
      if (blobToUrls.has(detail.blobUrl)) blobToUrls.delete(detail.blobUrl)
      blobToUrls.set(detail.blobUrl, clean.slice(-10))
      while (blobToUrls.size > MAX_BLOB_ENTRIES) {
        const oldest = blobToUrls.keys().next().value
        blobToUrls.delete(oldest)
      }
    }
  })

  document.addEventListener(
    'pointermove',
    (event) => {
      lastPointer = { x: event.clientX, y: event.clientY }
      if (pointerMoveQueued) return
      pointerMoveQueued = true
      globalThis.requestAnimationFrame(processPointerMove)
    },
    { capture: true, passive: true },
  )

  const handleViewportChange = () => {
    if (activeVideo && pillEl?.getAttribute('data-visible') === 'true') {
      ensureHostParent()
      positionForActiveVideo()
    }
  }
  window.addEventListener('scroll', handleViewportChange, { capture: true, passive: true })
  window.addEventListener('resize', handleViewportChange, { passive: true })
  document.addEventListener('fullscreenchange', () => {
    ensureHostParent()
    handleViewportChange()
  })

  extBrowser.storage.onChanged?.addListener((changes, area) => {
    if (area !== 'local') return
    if (FLOATING_KEYS.some((key) => key in changes)) {
      void syncConfig()
    }
  })

  void syncConfig()
})()
