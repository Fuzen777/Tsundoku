// Page restyling's marks: outlines and badges on images, and badges after text links. They're drawn in a layer of the
// extension's own (a closed Shadow DOM) over the page, so that neither the site's styles nor its layout are touched. The
// layer is in the page's coordinates, so the marks scroll with the page by themselves. What the site shows over a
// picture or a link (a popup, a menu, a sticky header) is cut out of its marks.

(() => {
  const MIN_MEDIA_SIZE = 48
  const OVERLAY_HOST_ATTR = 'data-tsundoku-restyle-overlay-host'
  const MEDIA_MARKER_ATTR = 'data-tsundoku-media'
  /** On the element that carries a text link's tint, with its color (`toneOf`). */
  const TINT_ATTR = 'data-tsundoku-tint'
  /** On the element that leaves room for a text link's badge, with that room in pixels (its whole end padding). */
  const ROOM_ATTR = 'data-tsundoku-room'
  /** On one that keeps its width doing so. */
  const ROOM_BOX_ATTR = 'data-tsundoku-room-box'
  /** How much of a block a tint takes, when its text is shorter. */
  const TINT_WIDTH = '--tsundoku-tint-width'
  const UNBOUNDED = 1e9
  /** How far around the window marks are drawn ahead of a scroll, in pixels. */
  const AHEAD = 240
  /** How often what covers the marks is looked for at most, in milliseconds (less often on a page where looking takes
   * long, down to the second), and for how long after something changed: a popup may fade or slide in. */
  const LOOK_EVERY = 100
  const LOOK_AT_LEAST_EVERY = 400
  const SETTLES_IN = 420
  const DEFAULT_STYLE = { images: 'dim', imagesBadge: true, links: 'dim', linksBadge: true }
  /** Between a link's text and its badge, and after the badge, in pixels. */
  const BADGE_GAP = 4
  const BADGE_AFTER = 2

  function normalizeRect(rect) {
    if (!rect) return { left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0 }
    const left = Number(rect.left)
    const top = Number(rect.top)
    const width =
      rect.width !== undefined ? Number(rect.width) : Number(rect.right) - Number(rect.left)
    const height =
      rect.height !== undefined ? Number(rect.height) : Number(rect.bottom) - Number(rect.top)
    if (
      !Number.isFinite(left) ||
      !Number.isFinite(top) ||
      !Number.isFinite(width) ||
      !Number.isFinite(height)
    ) {
      return { left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0 }
    }
    const safeWidth = Math.max(0, width)
    const safeHeight = Math.max(0, height)
    return {
      left,
      top,
      right: left + safeWidth,
      bottom: top + safeHeight,
      width: safeWidth,
      height: safeHeight,
    }
  }

  function intersectRects(a, b) {
    const first = normalizeRect(a)
    const second = normalizeRect(b)
    const left = Math.max(first.left, second.left)
    const top = Math.max(first.top, second.top)
    const right = Math.min(first.right, second.right)
    const bottom = Math.min(first.bottom, second.bottom)
    const width = Math.max(0, right - left)
    const height = Math.max(0, bottom - top)
    return {
      left,
      top,
      right: left + width,
      bottom: top + height,
      width,
      height,
    }
  }

  function isEligibleMediaRect(rect, minSize = MIN_MEDIA_SIZE) {
    if (!rect) return false
    const width = Number(rect.width)
    const height = Number(rect.height)
    if (!Number.isFinite(width) || !Number.isFinite(height)) return false
    return width >= minSize && height >= minSize
  }

  function normalizeRadiusValue(value) {
    if (typeof value === 'number') {
      return Number.isFinite(value) && value > 0 ? `${Math.round(value * 100) / 100}px` : '0px'
    }
    if (typeof value !== 'string') return '0px'
    const trimmed = value.trim()
    if (!trimmed) return '0px'
    const parsed = Number.parseFloat(trimmed)
    if (Number.isFinite(parsed) && parsed === 0) return '0px'
    return trimmed
  }

  function normalizeRadii(radii) {
    return {
      topLeft: normalizeRadiusValue(radii?.topLeft),
      topRight: normalizeRadiusValue(radii?.topRight),
      bottomRight: normalizeRadiusValue(radii?.bottomRight),
      bottomLeft: normalizeRadiusValue(radii?.bottomLeft),
    }
  }

  function hasNonZeroRadius(radii) {
    if (!radii) return false
    const normalized = normalizeRadii(radii)
    return [
      normalized.topLeft,
      normalized.topRight,
      normalized.bottomRight,
      normalized.bottomLeft,
    ].some((part) => part !== '0px' && part !== '0' && part !== '0%')
  }

  function formatBorderRadius(radii) {
    const normalized = normalizeRadii(radii)
    return `${normalized.topLeft} ${normalized.topRight} ${normalized.bottomRight} ${normalized.bottomLeft}`
  }

  function isTightOverflow(value) {
    return value === 'hidden' || value === 'clip'
  }

  function isClippingOverflow(value) {
    return value === 'hidden' || value === 'clip' || value === 'scroll' || value === 'auto'
  }

  function buildAxisClipRect(ancestorRect, overflowX, overflowY) {
    const rect = normalizeRect(ancestorRect)
    return {
      left: isClippingOverflow(overflowX) ? rect.left : -UNBOUNDED,
      top: isClippingOverflow(overflowY) ? rect.top : -UNBOUNDED,
      right: isClippingOverflow(overflowX) ? rect.right : UNBOUNDED,
      bottom: isClippingOverflow(overflowY) ? rect.bottom : UNBOUNDED,
    }
  }

  function intersectBounds(a, b) {
    return {
      left: Math.max(a.left, b.left),
      top: Math.max(a.top, b.top),
      right: Math.min(a.right, b.right),
      bottom: Math.min(a.bottom, b.bottom),
    }
  }

  function isTightWrapper(frameRect, ancestorRect, overflowX, overflowY) {
    if (!isTightOverflow(overflowX) && !isTightOverflow(overflowY)) return false
    const noScrollAxes = overflowX !== 'scroll' && overflowX !== 'auto' && overflowY !== 'scroll' && overflowY !== 'auto'
    if (!noScrollAxes) return false
    const rect = normalizeRect(ancestorRect)
    if (rect.width <= frameRect.width + 2 && rect.height <= frameRect.height + 2) {
      return true
    }
    return (
      Math.abs(rect.left - frameRect.left) <= 2 &&
      Math.abs(rect.top - frameRect.top) <= 2 &&
      Math.abs(rect.right - frameRect.right) <= 2 &&
      Math.abs(rect.bottom - frameRect.bottom) <= 2
    )
  }

  /**
   * Where a picture's marks go: its frame, and the part of it that shows (`window`), cut by what the page scrolls or
   * clips it in and by `bounds` (the page itself: a mark past its edge would add a scroll bar).
   */
  function computeOverlayLayout({
    mediaRect,
    mediaRadii = null,
    clipAncestors = [],
    viewport = { width: 1280, height: 720 },
    bounds = null,
    ahead = 0,
    minSize = MIN_MEDIA_SIZE,
  }) {
    let frameRect = normalizeRect(mediaRect)
    let radii = normalizeRadii(mediaRadii)
    let outerClip = {
      left: -UNBOUNDED,
      top: -UNBOUNDED,
      right: UNBOUNDED,
      bottom: UNBOUNDED,
    }

    if (Array.isArray(clipAncestors)) {
      for (const ancestor of clipAncestors) {
        if (!ancestor?.rect) continue
        const overflowX = ancestor.overflowX || 'visible'
        const overflowY = ancestor.overflowY || 'visible'
        if (!isClippingOverflow(overflowX) && !isClippingOverflow(overflowY)) continue
        const axisClip = buildAxisClipRect(ancestor.rect, overflowX, overflowY)
        if (isTightWrapper(frameRect, ancestor.rect, overflowX, overflowY)) {
          frameRect = intersectRects(frameRect, axisClip)
          if (!hasNonZeroRadius(radii) && hasNonZeroRadius(ancestor.radii)) {
            radii = normalizeRadii(ancestor.radii)
          }
        } else {
          outerClip = intersectBounds(outerClip, axisClip)
        }
      }
    }

    if (!isEligibleMediaRect(frameRect, minSize)) {
      return { visible: false, eligible: false }
    }

    const shown = visiblePart(frameRect, outerClip, { viewport, bounds, ahead })
    if (!shown) return { visible: false, eligible: true }

    return {
      visible: true,
      eligible: true,
      left: roundPx(frameRect.left),
      top: roundPx(frameRect.top),
      width: roundPx(frameRect.width),
      height: roundPx(frameRect.height),
      borderRadius: formatBorderRadius(radii),
      compact: frameRect.width < 72 || frameRect.height < 72,
      window: shown,
    }
  }

  function roundPx(value) {
    return Math.round(value * 100) / 100
  }

  /** The part of `rect` that shows through `clip`, within the page and near the window, or `null`. */
  function visiblePart(rect, clip, { viewport, bounds, ahead }) {
    const near = {
      left: -ahead,
      top: -ahead,
      right: Math.max(0, Number(viewport?.width) || 0) + ahead,
      bottom: Math.max(0, Number(viewport?.height) || 0) + ahead,
    }
    const nearby = intersectRects(rect, intersectBounds(clip, near))
    if (nearby.width <= 0 || nearby.height <= 0) return null
    const shown = intersectRects(rect, bounds ? intersectBounds(clip, bounds) : clip)
    if (shown.width <= 0 || shown.height <= 0) return null
    return {
      left: roundPx(shown.left),
      top: roundPx(shown.top),
      right: roundPx(shown.right),
      bottom: roundPx(shown.bottom),
    }
  }

  /** `rect` without `hole`, as up to four rectangles. */
  function subtractRect(rect, hole) {
    const left = Math.max(rect.left, hole.left)
    const top = Math.max(rect.top, hole.top)
    const right = Math.min(rect.right, hole.right)
    const bottom = Math.min(rect.bottom, hole.bottom)
    if (left >= right || top >= bottom) return [rect]
    const parts = []
    if (top > rect.top) parts.push({ ...rect, bottom: top })
    if (bottom < rect.bottom) parts.push({ ...rect, top: bottom })
    if (left > rect.left) parts.push({ left: rect.left, top, right: left, bottom })
    if (right < rect.right) parts.push({ left: right, top, right: rect.right, bottom })
    return parts
  }

  /** The path of a rounded rectangle, counterclockwise when it's a hole. */
  function roundedRectPath({ left, top, right, bottom }, radius) {
    const r = Math.max(0, Math.min(radius || 0, (right - left) / 2, (bottom - top) / 2))
    const n = roundPx
    if (r < 0.5) return `M${n(left)} ${n(top)}V${n(bottom)}H${n(right)}V${n(top)}Z`
    return (
      `M${n(left)} ${n(top + r)}V${n(bottom - r)}A${n(r)} ${n(r)} 0 0 0 ${n(left + r)} ${n(bottom)}` +
      `H${n(right - r)}A${n(r)} ${n(r)} 0 0 0 ${n(right)} ${n(bottom - r)}V${n(top + r)}` +
      `A${n(r)} ${n(r)} 0 0 0 ${n(right - r)} ${n(top)}H${n(left + r)}A${n(r)} ${n(r)} 0 0 0 ${n(left)} ${n(top + r)}Z`
    )
  }

  /**
   * The CSS `clip-path` that cuts `holes` out of a mark shown in `window`, in the window's own coordinates: `null` when
   * nothing covers it, `'hidden'` when nothing is left of it.
   */
  function buildCoverClip(window, holes) {
    const crossing = holes.filter(
      (hole) =>
        Math.min(hole.right, window.right) - Math.max(hole.left, window.left) > 0.5 &&
        Math.min(hole.bottom, window.bottom) - Math.max(hole.top, window.top) > 0.5,
    )
    if (crossing.length === 0) return null
    let left = [{ left: window.left, top: window.top, right: window.right, bottom: window.bottom }]
    for (const hole of crossing) left = left.flatMap((part) => subtractRect(part, hole))
    left = left.filter((part) => part.right - part.left > 0.5 && part.bottom - part.top > 0.5)
    if (left.length === 0) return 'hidden'
    const local = (rect) => ({
      left: rect.left - window.left,
      top: rect.top - window.top,
      right: rect.right - window.left,
      bottom: rect.bottom - window.top,
    })
    if (crossing.length === 1) {
      // One popup, the usual case: its rounded corners are followed.
      const width = roundPx(window.right - window.left)
      const height = roundPx(window.bottom - window.top)
      return `path(evenodd, "M0 0H${width}V${height}H0Z${roundedRectPath(local(crossing[0]), crossing[0].radius)}")`
    }
    return `path("${left.map((part) => roundedRectPath(local(part), 0)).join('')}")`
  }

  /** How opaque a computed CSS color is, 0 to 1. */
  function colorAlpha(color) {
    if (typeof color !== 'string' || !color || color === 'transparent') return 0
    const inside = /\(([^)]*)\)/.exec(color)
    if (!inside) return 1
    const slash = inside[1].split('/')
    const parts = inside[1].split(',')
    const last = slash.length > 1 ? slash[1] : parts.length === 4 ? parts[3] : null
    if (last === null) return 1
    const value = Number.parseFloat(last)
    if (!Number.isFinite(value)) return 1
    return last.includes('%') ? value / 100 : value
  }

  /** Whether a computed `background-image` hides what's behind it: a picture does, a gradient that fades out doesn't. */
  function isOpaqueBackgroundImage(value) {
    if (typeof value !== 'string' || !value || value === 'none') return false
    if (/url\(/i.test(value)) return true
    const colors = value.match(/(?:rgba?|hsla?|color|oklab|oklch|lab|lch)\([^)]*\)|transparent/gi) ?? []
    return colors.length > 0 && colors.every((color) => colorAlpha(color) >= 0.5)
  }

  /**
   * Where a text link's badge goes, from its last visible line and the box of the block its text is in. `room` says who
   * leaves room for it: the link itself inside a sentence, the block when the text is cut with "…" or fills its last
   * line, or nobody (`null`) when there's room already.
   */
  function planLinkBadge({ line, box, need, inline = false, cut = false, rtl = false }) {
    if (cut) return 'block'
    if (inline) return 'link'
    const free = rtl ? line.left - box.left : box.right - line.right
    return free >= need ? null : 'block'
  }

  function classifyCandidateElement({
    isAnchor,
    hasMediaNodes = false,
    eligibleMediaCount = 0,
    hasPendingZeroMedia = false,
    textLength = 0,
    ownRect = null,
    hasBackgroundImage = false,
    minSize = MIN_MEDIA_SIZE,
  }) {
    if (!isAnchor) {
      if (eligibleMediaCount > 0) return 'media'
      if (hasPendingZeroMedia) return 'media-pending'
      return 'skip'
    }
    if (eligibleMediaCount > 0) return 'media'
    // A picture on its way gets the picture's marks once it's there, even when the link also has text, such as a page
    // count.
    if (hasPendingZeroMedia) return 'media-pending'
    if (textLength > 0) return 'link'
    if (!hasMediaNodes && hasBackgroundImage && isEligibleMediaRect(ownRect, minSize)) return 'media'
    return 'skip'
  }

  function readRadiiFromStyle(style) {
    if (!style) return null
    return {
      topLeft: style.borderTopLeftRadius || '0px',
      topRight: style.borderTopRightRadius || '0px',
      bottomRight: style.borderBottomRightRadius || '0px',
      bottomLeft: style.borderBottomLeftRadius || '0px',
    }
  }

  function collectClipAncestors(mediaEl, win) {
    const ancestors = []
    if (!mediaEl || typeof win?.getComputedStyle !== 'function') return ancestors
    let node = mediaEl.parentElement
    let depth = 0
    while (node && node.nodeType === 1 && depth < 14) {
      const style = win.getComputedStyle(node)
      const overflowX = style.overflowX || style.overflow || 'visible'
      const overflowY = style.overflowY || style.overflow || 'visible'
      if (isClippingOverflow(overflowX) || isClippingOverflow(overflowY)) {
        ancestors.push({
          rect: node.getBoundingClientRect(),
          overflowX,
          overflowY,
          radii: readRadiiFromStyle(style),
        })
      }
      node = node.parentElement
      depth += 1
    }
    return ancestors
  }

  function measureMediaRect(mediaEl, win) {
    if (!mediaEl?.getBoundingClientRect) {
      return { left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0 }
    }
    let frameRect = normalizeRect(mediaEl.getBoundingClientRect())
    const clipAncestors = collectClipAncestors(mediaEl, win)
    for (const ancestor of clipAncestors) {
      if (!ancestor?.rect) continue
      const overflowX = ancestor.overflowX || 'visible'
      const overflowY = ancestor.overflowY || 'visible'
      if (!isTightWrapper(frameRect, ancestor.rect, overflowX, overflowY)) continue
      frameRect = intersectRects(frameRect, buildAxisClipRect(ancestor.rect, overflowX, overflowY))
    }
    return frameRect
  }

  const SVG_NS = 'http://www.w3.org/2000/svg'

  /** The length of a ring's circle, for how much of it is drawn. */
  const RING = 2 * Math.PI * 10

  /** Each state's sign, drawn in a 34 by 34 box: the badge's own. */
  const SIGNS = {
    downloaded: [['path', { d: 'M9.8 17.6l5.1 5.3 9.4-10.6', class: 'line', 'stroke-width': 3.6 }]],
    pending: [
      ['circle', { cx: 17, cy: 17, r: 8.5, class: 'line', 'stroke-width': 2.4 }],
      ['path', { d: 'M17 12v5l3.4 2.4', class: 'line', 'stroke-width': 2.4 }],
    ],
    downloading: [
      ['circle', { cx: 17, cy: 17, r: 10, class: 'line track', 'stroke-width': 3.6 }],
      ['circle', { cx: 17, cy: 17, r: 10, class: 'line ring', 'stroke-width': 3.6, transform: 'rotate(-90 17 17)' }],
    ],
    // A post in part has its count instead, such as "3 / 12".
    partly: [],
    // Feeds' own icon.
    following: [
      ['path', { d: 'M11.4 15.6a7 7 0 0 1 7 7M11.4 10.4a12.2 12.2 0 0 1 12.2 12.2', class: 'line', 'stroke-width': 2.8 }],
      ['circle', { cx: 12.2, cy: 21.8, r: 1.6, class: 'fill' }],
    ],
    'needs-you': [
      ['path', { d: 'M17 9.4v8.8', class: 'line', 'stroke-width': 3.4 }],
      ['circle', { cx: 17, cy: 24.2, r: 2.1, class: 'fill' }],
    ],
  }

  function drawSign(doc, state, beside = false) {
    const svg = doc.createElementNS(SVG_NS, 'svg')
    // Beside words, the sign alone, without the badge around it.
    svg.setAttribute('viewBox', beside ? '9 8 17 17' : '0 0 34 34')
    svg.setAttribute('class', 'sign')
    for (const [name, attributes] of SIGNS[state] ?? []) {
      const part = doc.createElementNS(SVG_NS, name)
      for (const [key, value] of Object.entries(attributes)) part.setAttribute(key, String(value))
      svg.append(part)
    }
    return svg
  }

  /** The color a mark has: green once downloaded, amber when some of it is missing or it needs the person, blue
   * otherwise. */
  function toneOf({ state }) {
    if (state === 'downloaded') return 'downloaded'
    return state === 'needs-you' || state === 'partly' ? 'attention' : 'queued'
  }

  /** What a badge says in words: the count of a post in part, and "Following" where there's room for it. */
  function badgeText({ state, taken, total }) {
    if (state === 'following') return 'Following'
    return state === 'partly' ? `${taken} / ${total}` : ''
  }

  /** What one pass over the page measured, so that nothing is measured twice in it. */
  function createPass(win) {
    const rects = new Map()
    const styles = new Map()
    return {
      rectOf(el) {
        let rect = rects.get(el)
        if (!rect) {
          rect = normalizeRect(el.getBoundingClientRect?.())
          rects.set(el, rect)
        }
        return rect
      },
      styleOf(el) {
        let style = styles.get(el)
        if (!style) {
          style = win.getComputedStyle?.(el) ?? {}
          styles.set(el, style)
        }
        return style
      },
    }
  }

  const PICTURE_TAGS = /^(img|video|canvas|iframe|embed|object|picture)$/i

  /** Whether `el` hides what's behind it by itself. A veil over the whole window counts even when it's light. */
  function paintsOver(el, pass, viewport) {
    const style = pass.styleOf(el)
    if (PICTURE_TAGS.test(el.tagName ?? '')) return true
    const alpha = colorAlpha(style.backgroundColor)
    if (alpha >= 0.5 || isOpaqueBackgroundImage(style.backgroundImage)) return true
    if (alpha < 0.08 || style.position !== 'fixed') return false
    const rect = pass.rectOf(el)
    return rect.width >= viewport.width * 0.9 && rect.height >= viewport.height * 0.9
  }

  /** Whether `el` floats over the page rather than being part of it. */
  function floats(el, pass) {
    const position = pass.styleOf(el).position
    if (position === 'fixed' || position === 'sticky') return true
    const role = el.getAttribute?.('role')
    return (
      role === 'dialog' || role === 'menu' || role === 'tooltip' || role === 'listbox' || /^dialog$/i.test(el.tagName ?? '')
    )
  }

  /**
   * What covers `target` where `hit`, an element drawn over it, is: the outermost element around `hit` that isn't
   * around `target` and hides what's behind it. `null` when nothing there does. `branch` is the outermost element
   * around `hit` that isn't around `target`, and `floating` says whether something in between floats over the page.
   */
  function coverAt(hit, target, pass, viewport) {
    let surface = null
    let branch = null
    let floating = false
    for (let cur = hit; cur && cur.nodeType === 1 && !cur.contains(target); cur = cur.parentElement) {
      const opacity = Number.parseFloat(pass.styleOf(cur).opacity)
      if (Number.isFinite(opacity) && opacity < 0.1) return null
      if (paintsOver(cur, pass, viewport)) surface = cur
      if (floats(cur, pass)) floating = true
      branch = cur
    }
    return surface ? { surface, branch, floating } : null
  }

  function createOverlayManager({
    doc = typeof document !== 'undefined' ? document : null,
    win = typeof window !== 'undefined' ? window : null,
    minSize = MIN_MEDIA_SIZE,
    style = DEFAULT_STYLE,
    applyRoomCss = null,
    menu = null,
  } = {}) {
    let current = { ...DEFAULT_STYLE, ...style }
    let host = null
    let layer = null
    /** The site's dialog, popover or full-screen element the layer was put above, if any. */
    let raisedOver = null
    let rafId = null
    let lookTimer = null
    let lookWanted = false
    let lookedAt = -Infinity
    let lookEvery = LOOK_EVERY
    let settlesAt = -Infinity
    let listenersAttached = false
    let intersectionObserver = null
    let resizeObserver = null
    let changeObserver = null
    /** What covered marks when it was last looked for. */
    let covers = []
    const roomValues = new Set()

    /**
     * The marks, by the picture or the link they're for.
     * @type {Map<Element, any>}
     */
    const entries = new Map()
    /** The entries by the element that's watched for each. */
    const watched = new Map()

    const now = () => (typeof performance !== 'undefined' ? performance.now() : Date.now())

    function buildShadowCss() {
      return `
      .item {
        position: absolute;
        display: none;
        overflow: hidden;
        margin: 0;
        padding: 0;
        pointer-events: none;
      }
      .item[data-visible="1"] {
        display: block;
      }
      .frame {
        position: absolute;
        box-sizing: border-box;
      }
      .item {
        --tone: #165e83;
      }
      .item[data-tone="downloaded"] {
        --tone: #15803d;
      }
      .item[data-tone="attention"] {
        --tone: #b45309;
      }
      .item[data-highlight="outline"] .frame {
        box-shadow: inset 0 0 0 2.5px var(--tone);
      }
      .badge {
        position: absolute;
        display: flex;
        align-items: center;
        justify-content: center;
        box-sizing: border-box;
        border-radius: 9999px;
        gap: 0.4em;
        background: var(--tone);
        color: #ffffff;
        font: 600 11px/1 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif;
        font-variant-numeric: tabular-nums;
        white-space: nowrap;
      }
      .item[data-badge="0"] .badge {
        display: none;
      }
      .item[data-kind="media"] .badge {
        left: 7px;
        bottom: 7px;
        width: 20px;
        height: 20px;
        box-shadow: 0 1px 4px rgba(0, 0, 0, 0.42);
      }
      .item[data-kind="media"][data-compact="1"] .badge {
        left: 5px;
        bottom: 5px;
        width: 17px;
        height: 17px;
      }
      .item[data-kind="media"] .badge[data-words="1"] {
        width: auto;
        padding: 0 7px;
      }
      .item[data-kind="link"] .badge {
        inset: 0;
        font-size: var(--words, 11px);
      }
      .sign {
        width: 100%;
        height: 100%;
        display: block;
      }
      .badge[data-words="1"] .sign {
        width: 0.95em;
        height: 0.95em;
        flex: none;
      }
      .sign .line {
        fill: none;
        stroke: currentColor;
        stroke-linecap: round;
        stroke-linejoin: round;
      }
      .sign .track {
        opacity: 0.3;
      }
      .sign .ring {
        transition: stroke-dasharray 900ms linear;
      }
      /* How far it is isn't known: the ring turns instead of filling. */
      .badge[data-turns="1"] .sign {
        animation: turn 1.4s linear infinite;
      }
      .menu {
        --surface: light-dark(#fafafa, #161616);
        --control: light-dark(#f0f0f0, #242424);
        --border: light-dark(#e5e5e5, #2b2b2b);
        --words: light-dark(#171717, #f5f5f5);
        --muted: light-dark(#737373, #737373);
        color-scheme: light dark;
        position: absolute;
        box-sizing: border-box;
        min-width: 148px;
        padding: 4px;
        border: 1px solid var(--border);
        border-radius: 6px;
        background: var(--surface);
        color: var(--words);
        font: 13px/1.35 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif;
        box-shadow: 0 8px 24px rgba(0, 0, 0, 0.28), 0 2px 6px rgba(0, 0, 0, 0.2);
        pointer-events: auto;
        cursor: default;
        user-select: none;
      }
      .menu[data-theme="light"] {
        color-scheme: light;
      }
      .menu[data-theme="dark"] {
        color-scheme: dark;
      }
      .menu[data-open="1"] {
        animation: open 210ms cubic-bezier(0.34, 1.28, 0.64, 1);
      }
      .menu-item,
      .menu-note {
        padding: 5px 10px;
        border-radius: 4px;
        white-space: nowrap;
      }
      .menu-item {
        cursor: pointer;
      }
      .menu-item[data-picked="1"] {
        background: var(--control);
      }
      .menu-note {
        color: var(--muted);
      }
      @keyframes open {
        from {
          opacity: 0;
          transform: scale(0.93);
        }
      }
      @keyframes turn {
        to {
          transform: rotate(360deg);
        }
      }
      @media (prefers-reduced-motion: reduce) {
        .sign .ring {
          transition: none;
        }
        .badge[data-turns="1"] .sign,
        .menu[data-open="1"] {
          animation: none;
        }
      }
      .sign .fill {
        fill: currentColor;
      }
      `
    }

    function ensureHost() {
      if (!doc || (host && host.isConnected && layer)) return layer
      const parent = doc.documentElement ?? doc.body
      if (!parent) return null
      host = doc.createElement('div')
      host.setAttribute(OVERLAY_HOST_ATTR, '1')
      host.style.cssText =
        'display:block!important;position:absolute!important;inset:auto!important;left:0!important;top:0!important;width:0!important;height:0!important;min-width:0!important;min-height:0!important;max-width:none!important;max-height:none!important;overflow:visible!important;pointer-events:none!important;margin:0!important;padding:0!important;border:0!important;background:transparent!important;opacity:1!important;visibility:visible!important;transform:none!important;filter:none!important;z-index:2147483640!important;contain:layout style!important;'
      const shadow = host.attachShadow({ mode: 'closed' })
      const styleEl = doc.createElement('style')
      styleEl.textContent = buildShadowCss()
      layer = doc.createElement('div')
      layer.className = 'layer'
      shadow.append(styleEl, layer)
      parent.append(host)
      raisedOver = null
      return layer
    }

    function teardownHost() {
      closeMenu()
      host?.remove?.()
      host = null
      layer = null
      raisedOver = null
    }

    /** The element in the browser's top layer (a dialog, a popover, a full-screen element) that `el` is in, if any. */
    function topLayerOf(el) {
      const fullscreen = doc.fullscreenElement
      if (fullscreen && fullscreen !== el && fullscreen.contains?.(el)) return fullscreen
      try {
        return el.closest?.('dialog:modal, :popover-open') ?? null
      } catch {
        return null
      }
    }

    /** Puts the layer over the site's own dialog or full-screen element when marked pictures are in it, as only what's
     * in the browser's top layer shows there. */
    function raiseOver(top) {
      if (!host || top === raisedOver || typeof host.showPopover !== 'function') return
      try {
        if (raisedOver) host.hidePopover()
        if (top) {
          host.setAttribute('popover', 'manual')
          host.showPopover()
        } else {
          host.removeAttribute('popover')
        }
        raisedOver = top
      } catch {
        host.removeAttribute('popover')
        raisedOver = null
      }
    }

    function ensureObservers() {
      if (!intersectionObserver && typeof IntersectionObserver === 'function') {
        intersectionObserver = new IntersectionObserver(
          (ioEntries) => {
            let changed = false
            for (const ioEntry of ioEntries) {
              const entry = watched.get(ioEntry.target)
              if (!entry) continue
              const intersecting = ioEntry.isIntersecting === true
              if (entry.intersecting === intersecting) continue
              entry.intersecting = intersecting
              if (!intersecting) hideItem(entry)
              changed = true
            }
            if (!changed) return
            // Drawn at once, with what's already known to cover the others.
            scheduleSync()
            scheduleLook()
          },
          { root: null, rootMargin: `${AHEAD}px`, threshold: 0 },
        )
      }
      if (!resizeObserver && typeof ResizeObserver === 'function') {
        resizeObserver = new ResizeObserver(() => scheduleSync())
        if (doc?.documentElement) resizeObserver.observe(doc.documentElement)
      }
      if (!changeObserver && typeof MutationObserver === 'function' && doc?.documentElement) {
        changeObserver = new MutationObserver(() => scheduleLook())
        changeObserver.observe(doc.documentElement, {
          childList: true,
          subtree: true,
          attributes: true,
          attributeFilter: ['class', 'style', 'hidden', 'open', 'aria-hidden', 'aria-expanded', 'data-state'],
        })
      }
    }

    function disconnectObservers() {
      intersectionObserver?.disconnect()
      intersectionObserver = null
      resizeObserver?.disconnect()
      resizeObserver = null
      changeObserver?.disconnect()
      changeObserver = null
    }

    const onScroll = () => {
      closeMenu()
      scheduleSync()
    }
    const onChange = () => scheduleLook()
    /** What may open, move or close something over the page without changing its HTML, such as a menu CSS shows. */
    const CHANGE_EVENTS = ['pointerover', 'focusin', 'focusout', 'transitionend', 'animationend', 'toggle', 'fullscreenchange']

    function ensureListeners() {
      if (listenersAttached || !doc || !win) return
      win.addEventListener('scroll', onScroll, { capture: true, passive: true })
      win.addEventListener('resize', onChange, { passive: true })
      for (const name of CHANGE_EVENTS) doc.addEventListener(name, onChange, { capture: true, passive: true })
      listenersAttached = true
    }

    function detachListeners() {
      if (!listenersAttached || !doc || !win) return
      win.removeEventListener('scroll', onScroll, { capture: true })
      win.removeEventListener('resize', onChange)
      for (const name of CHANGE_EVENTS) doc.removeEventListener(name, onChange, { capture: true })
      listenersAttached = false
    }

    function scheduleSync() {
      if (rafId !== null || entries.size === 0 || !win) return
      const raf = typeof win.requestAnimationFrame === 'function' ? win.requestAnimationFrame.bind(win) : null
      if (!raf) {
        syncNow()
        return
      }
      let ran = false
      const id = raf(() => {
        ran = true
        rafId = null
        syncNow()
      })
      if (!ran) rafId = id
    }

    /** Places the marks again and looks for what covers them, soon and until the page settles. */
    function scheduleLook() {
      if (entries.size === 0) return
      settlesAt = now() + SETTLES_IN
      lookWanted = true
      queueLook()
    }

    function queueLook() {
      if (lookTimer !== null || !lookWanted) return
      const wait = lookedAt + lookEvery - now()
      if (wait <= 0) {
        scheduleSync()
        return
      }
      if (typeof setTimeout !== 'function') return
      lookTimer = setTimeout(() => {
        lookTimer = null
        scheduleSync()
      }, wait)
    }

    function cancelScheduled() {
      if (lookTimer !== null) clearTimeout(lookTimer)
      lookTimer = null
      lookWanted = false
      if (rafId === null || !win) return
      win.cancelAnimationFrame?.(rafId)
      rafId = null
    }

    function hideItem(entry) {
      entry.itemEl?.removeAttribute('data-visible')
    }

    // ---- Text links ----------------------------------------------------------------------------------------------

    const widths = new Map()

    /** How wide a text is in a font. */
    function textWidth(text, font, fontSize) {
      const key = `${font}|${text}`
      if (!widths.has(key)) {
        const context = doc.createElement('canvas').getContext?.('2d')
        if (context) context.font = font
        widths.set(key, context?.measureText(text).width ?? text.length * fontSize * 0.6)
      }
      return widths.get(key)
    }

    /** How wide the "…" a site cuts its text with is. */
    function ellipsisWidth(style) {
      return textWidth('\u2026', `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`, px(style.fontSize))
    }

    /** The size of the words in a text link's badge. */
    function wordsSize(size) {
      return Math.max(9.5, Math.round(size * 6.6) / 10)
    }

    /** A text link's badge's width: round, unless it says something. */
    function badgeWidth(mark, size) {
      const words = badgeText(mark)
      if (!words) return size
      const fontSize = wordsSize(size)
      const font = `600 ${fontSize}px 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif`
      const sign = SIGNS[mark.state].length > 0 ? fontSize * 1.35 : 0
      return Math.ceil(textWidth(words, font, fontSize) + sign + size * 0.7)
    }

    /** Whether the end of `text` lies past the end of the box that cuts it. */
    function endsPast(range, text, box, rtl) {
      const end = text.data.trimEnd().length
      range.setStart(text, end - 1)
      range.setEnd(text, end)
      const last = Array.from(range.getClientRects()).at(-1)
      if (!last) return true
      return rtl ? last.left < box.left - 1 : last.right > box.right + 1
    }

    /** The lines a text node shows, those the block it's in cuts off left out. */
    function visibleLines(range, text, bottom) {
      range.selectNodeContents(text)
      return Array.from(range.getClientRects?.() ?? [])
        .map(normalizeRect)
        .filter((rect) => rect.width > 0.5 && rect.height > 0.5 && rect.top + rect.height / 2 < bottom)
    }

    /** The block `el`'s text is laid out in. */
    function blockOf(el, pass) {
      let cur = el
      while (cur.parentElement && /^(inline|contents)$/.test(pass.styleOf(cur).display || 'inline')) {
        cur = cur.parentElement
      }
      return cur
    }

    function textNodesOf(link) {
      const nodes = []
      const walk = (node) => {
        for (const child of node.childNodes ?? []) {
          if (child.nodeType === 3) {
            if (/\S/.test(child.data)) nodes.push(child)
          } else if (child.nodeType === 1 && !/^(script|style|template|noscript|svg|select|textarea)$/i.test(child.tagName)) {
            walk(child)
          }
        }
      }
      walk(link)
      return nodes
    }

    function px(value) {
      const number = Number.parseFloat(value)
      return Number.isFinite(number) ? number : 0
    }

    function clearRoom(entry) {
      if (!entry.roomEl) return
      entry.roomEl.removeAttribute(ROOM_ATTR)
      entry.roomEl.removeAttribute(ROOM_BOX_ATTR)
      entry.roomEl = null
    }

    function setTint(entry, el, width = entry.tintWidth ?? null) {
      const wanted = current.links === 'tint' && entry.mark.state !== 'following' && el ? el : null
      if (entry.tintEl && entry.tintEl !== wanted) clearTint(entry)
      entry.tintEl = wanted
      if (!wanted) return
      setAttr(wanted, TINT_ATTR, toneOf(entry.mark))
      if (width === (entry.tintWidth ?? null)) return
      entry.tintWidth = width
      if (width === null) dropTintWidth(wanted)
      else wanted.style?.setProperty(TINT_WIDTH, `${width}px`)
    }

    function dropTintWidth(el) {
      el.style?.removeProperty(TINT_WIDTH)
      if (el.getAttribute('style') === '') el.removeAttribute('style')
    }

    function clearTint(entry) {
      if (!entry.tintEl) return
      entry.tintEl.removeAttribute(TINT_ATTR)
      if (entry.tintWidth) dropTintWidth(entry.tintEl)
      entry.tintEl = null
      entry.tintWidth = null
    }

    /** Whether a link's text, or the width it has, changed since its badge's place was worked out. */
    function linkChanged(entry) {
      const { place } = entry
      if (!place) return true
      if (place.says !== badgeText(entry.mark)) return true
      if (!place.text.isConnected || place.text.data !== place.data || !entry.el.contains(place.text)) return true
      return Math.abs(place.block.clientWidth - place.blockWidth) > 0.5
    }

    /** Works out where a text link's badge goes and who leaves room for it, from the page without that room. */
    function measureLink(entry) {
      const pass = createPass(win)
      const link = entry.el
      const texts = textNodesOf(link)
      const range = entry.range ?? (entry.range = doc.createRange?.())
      entry.plan = null
      if (!range) return
      for (let index = texts.length - 1; index >= 0; index -= 1) {
        const text = texts[index]
        const around = text.parentElement
        const block = blockOf(around, pass)
        const style = pass.styleOf(block)
        const rect = pass.rectOf(block)
        // Text only screen readers get.
        if (rect.width <= 2 || rect.height <= 2 || pass.styleOf(around).visibility === 'hidden') continue
        const clipsX = isTightOverflow(style.overflowX)
        const clipsY = isTightOverflow(style.overflowY)
        const bottom = clipsY ? rect.bottom - px(style.borderBottomWidth) : UNBOUNDED
        const lines = visibleLines(range, text, bottom)
        if (lines.length === 0) continue
        const rtl = style.direction === 'rtl'
        const box = {
          left: rect.left + px(style.borderLeftWidth) + px(style.paddingLeft),
          right: rect.right - px(style.borderRightWidth) - px(style.paddingRight),
        }
        const clamped =
          clipsY && (index < texts.length - 1 || block.scrollHeight > block.clientHeight + 2) && /^\d/.test(style.webkitLineClamp ?? '')
        const cut = clamped || (clipsX && block.scrollWidth > block.clientWidth + 1 && endsPast(range, text, box, rtl))
        const line = lines[lines.length - 1]
        const size = Math.round(Math.min(18, Math.max(13, px(pass.styleOf(around).fontSize) * 1.12)))
        let words = badgeText(entry.mark)
        let width = badgeWidth(entry.mark, size)
        if (entry.mark.state === 'following') {
          const free = rtl ? line.left - box.left : box.right - line.right
          const wanted = BADGE_GAP + width + BADGE_AFTER
          if (cut || entry.iconOnly || (free < wanted && (rtl || roomBeside(block, line, pass) < wanted))) {
            // Its icon alone, where there's no room for the word.
            words = ''
            width = size
          }
        }
        const need = BADGE_GAP + width + BADGE_AFTER
        const inline = block !== link && !link.contains(block)
        const plan = planLinkBadge({
          line,
          box,
          need,
          inline,
          cut,
          rtl,
        })
        const sides = px(style.paddingLeft) + px(style.paddingRight) + px(style.borderLeftWidth) + px(style.borderRightWidth)
        const roomEl = plan === 'block' ? block : plan === 'link' ? link : null
        const oneLine = lines[0].top + lines[0].height / 2 > line.top
        const tintEl = !inline && block !== link && /^(inline|contents)$/.test(pass.styleOf(link).display || '') ? block : link
        const padding = roomEl ? px(pass.styleOf(roomEl)[rtl ? 'paddingLeft' : 'paddingRight']) : 0
        entry.plan = {
          text,
          block,
          size,
          width,
          words,
          lines: lines.length,
          lineWidth: line.width,
          says: badgeText(entry.mark),
          fontSize: px(pass.styleOf(around).fontSize),
          rtl,
          cut,
          ellipsis: cut ? ellipsisWidth(pass.styleOf(around)) : 0,
          bottomClips: clipsY,
          roomEl,
          room: Math.ceil(padding + need),
          padding,
          keepsWidth: roomEl === block && (sides < 0.5 || style.boxSizing === 'border-box'),
          tintEl,
          // The tint ends with the text, and its badge, where that's all there is.
          tintWidth:
            tintEl === block && oneLine && !cut && !rtl && Math.abs(line.left - box.left) < 1.5 && texts.length === 1
              ? Math.ceil(line.right - rect.left + (showsBadge(entry) ? need : BADGE_AFTER))
              : null,
        }
        return
      }
    }

    /** How much room there is after a line in a block as narrow as its text, up to what's beside it or the end of what
     * holds it: such a block grows with its badge. */
    function roomBeside(block, line, pass) {
      if (pass.rectOf(block).right - line.right > 2) return 0
      let room = 0
      let inner = block
      for (let depth = 0; depth < 4 && inner.parentElement; depth += 1) {
        const around = inner.parentElement
        for (let next = inner.nextElementSibling; next; next = next.nextElementSibling) {
          const rect = pass.rectOf(next)
          if (rect.width > 0 && rect.left >= line.right - 1 && rect.top < line.bottom && rect.bottom > line.top) return room
        }
        const style = pass.styleOf(around)
        const end = pass.rectOf(around).right - px(style.borderRightWidth) - px(style.paddingRight)
        room = Math.max(room, end - line.right)
        inner = around
      }
      return room
    }

    function applyRoom(entry) {
      const { plan } = entry
      if (!plan) {
        entry.place = null
        setTint(entry, entry.el)
        return
      }
      setTint(entry, plan.tintEl, plan.tintWidth)
      if (showsBadge(entry) && plan.roomEl) {
        entry.roomEl = plan.roomEl
        plan.roomEl.setAttribute(ROOM_ATTR, String(plan.room))
        if (plan.keepsWidth) plan.roomEl.setAttribute(ROOM_BOX_ATTR, '1')
        if (!roomValues.has(plan.room)) {
          roomValues.add(plan.room)
          applyRoomCss?.(buildRoomCss(roomValues))
        }
      }
    }

    /** The links whose badge's place has to be worked out again: all measured first, then changed, so that the page is
     * laid out once and not once a link. */
    function settleLinks(links) {
      const changed = links.filter(linkChanged)
      if (changed.length === 0) return
      for (const entry of changed) clearRoom(entry)
      for (const entry of changed) measureLink(entry)
      for (const entry of changed) applyRoom(entry)
      // A word there turned out to be no room for: the text moved, or was cut.
      const crowded = changed.filter((entry) => {
        const { plan } = entry
        if (entry.mark.state !== 'following' || !plan?.words || !plan.roomEl) return false
        const lines = visibleLines(entry.range, plan.text, UNBOUNDED)
        return lines.length !== plan.lines || Math.abs((lines.at(-1)?.width ?? 0) - plan.lineWidth) > 1
      })
      for (const entry of crowded) {
        entry.iconOnly = true
        clearRoom(entry)
      }
      for (const entry of crowded) measureLink(entry)
      for (const entry of crowded) applyRoom(entry)
      for (const entry of changed) {
        const { plan } = entry
        entry.iconOnly = false
        if (plan) entry.place = { ...plan, data: plan.text.data, blockWidth: plan.block.clientWidth }
      }
    }

    function linkBadgeRect(entry, pass) {
      const { place } = entry
      if (!place || !entry.range) return null
      const block = pass.rectOf(place.block)
      const style = pass.styleOf(place.block)
      const lines = visibleLines(entry.range, place.text, place.bottomClips ? block.bottom : UNBOUNDED)
      const line = lines[lines.length - 1]
      if (!line) return null
      const { size, width } = place
      let left
      if (place.cut) {
        // After the "…", which a browser may leave out of the text's own box, or not past the block's end.
        const past = BADGE_GAP + place.ellipsis
        left = place.rtl
          ? Math.max(block.left + px(style.borderLeftWidth) + place.padding + BADGE_AFTER, line.left - past - width)
          : Math.min(block.right - px(style.borderRightWidth) - place.padding - BADGE_AFTER - width, line.right + past)
      } else {
        left = place.rtl ? line.left - BADGE_GAP - width : line.right + BADGE_GAP
      }
      // Centered on the letters, which sit a little low in their line.
      const top = line.top + (line.height - size) / 2 + place.fontSize * 0.055
      return normalizeRect({ left, top, width, height: size })
    }

    // ---- What covers the marks -----------------------------------------------------------------------------------

    /** What's drawn over an entry's picture or link at a point, the top one first. */
    function drawnOver({ el: target, owner }, x, y) {
      const over = []
      // Usually nothing is, which the top element alone tells: asking for all of them takes far longer.
      const topmost = doc.elementFromPoint?.(x, y)
      if (!topmost || owner.contains?.(topmost) || topmost.contains?.(target)) return over
      for (const el of doc.elementsFromPoint?.(x, y) ?? []) {
        if (el === host) continue
        if (el === target || target.contains?.(el) || el.contains?.(target)) break
        over.push(el)
      }
      return over
    }

    /** Whether `around` holds a mark for another work than `entry`'s, so what's in it isn't one card. */
    function holdsOtherWork(around, entry) {
      if (around === doc.body || around === doc.documentElement) return true
      for (const other of entries.values()) {
        if (other !== entry && other.owner !== entry.owner && other.work !== entry.work && around.contains(other.el)) return true
      }
      return false
    }

    /** Whether what covers a picture is the site's own decoration of it, such as a page count or a heart: marks go over
     * those. */
    function isDecoration({ surface, branch, floating }, entry, pass) {
      if (entry.owner.contains(surface)) return true
      if (floating) return false
      const rect = pass.rectOf(surface)
      const frame = entry.frame
      const inside =
        rect.left >= frame.left - 4 && rect.top >= frame.top - 4 && rect.right <= frame.right + 4 && rect.bottom <= frame.bottom + 4
      return inside && !holdsOtherWork(branch.parentElement ?? doc.body, entry)
    }

    /** The points of a mark where something over it is looked for. */
    function samplePoints(entry, viewport) {
      const { left, top, right, bottom } = entry.window
      const x = (left + right) / 2
      const y = (top + bottom) / 2
      const points =
        entry.kind === 'link'
          ? [[x, y]]
          : [
              [x, y],
              [left + 4, top + 4],
              [x, top + 4],
              [right - 4, top + 4],
              [left + 4, y],
              [right - 4, y],
              [left + 4, bottom - 4],
              [x, bottom - 4],
              [right - 4, bottom - 4],
            ]
      return points.filter(([px_, py]) => px_ >= 0 && py >= 0 && px_ < viewport.width && py < viewport.height)
    }

    function lookForCovers(shown, pass, viewport) {
      const found = new Set()
      for (const entry of shown) {
        for (const [x, y] of samplePoints(entry, viewport)) {
          for (const hit of drawnOver(entry, x, y)) {
            const cover = coverAt(hit, entry.el, pass, viewport)
            if (cover && !isDecoration(cover, entry, pass)) found.add(cover.surface)
          }
        }
      }
      covers = Array.from(found)
    }

    /** What's cut out of an entry's mark: each cover over it, where it is now. */
    function holesOf(entry, pass, viewport) {
      const holes = []
      for (const surface of covers) {
        if (!surface.isConnected || surface.contains(entry.el) || entry.owner.contains(surface)) continue
        const rect = pass.rectOf(surface)
        const left = Math.max(rect.left, entry.window.left, 0)
        const top = Math.max(rect.top, entry.window.top, 0)
        const right = Math.min(rect.right, entry.window.right, viewport.width)
        const bottom = Math.min(rect.bottom, entry.window.bottom, viewport.height)
        if (right - left < 0.5 || bottom - top < 0.5) continue
        // It may be over another mark but under this one.
        const over = drawnOver(entry, (left + right) / 2, (top + bottom) / 2)
        const hit = over.find((el) => surface.contains(el))
        if (!hit) continue
        const cover = coverAt(hit, entry.el, pass, viewport)
        if (!cover || isDecoration(cover, entry, pass)) continue
        holes.push({ ...rect, radius: px(pass.styleOf(surface).borderTopLeftRadius) })
      }
      return holes
    }

    // ---- Placing -------------------------------------------------------------------------------------------------

    function clipsOf(entry, pass, looking) {
      if (looking || !entry.clips) {
        const from = entry.kind === 'link' ? (entry.place?.block ?? entry.el) : entry.el
        entry.clips = clippingAncestors(from, entry.kind === 'link', pass)
      }
      return entry.clips.map((clip) => ({ ...clip, rect: pass.rectOf(clip.el) }))
    }

    function clippingAncestors(el, itself, pass) {
      const clips = []
      let node = itself ? el : el.parentElement
      for (let depth = 0; node && node.nodeType === 1 && depth < 24; depth += 1, node = node.parentElement) {
        const style = pass.styleOf(node)
        const overflowX = style.overflowX || style.overflow || 'visible'
        const overflowY = style.overflowY || style.overflow || 'visible'
        // The page's own scrolling, which the marks follow by themselves.
        if (node === doc.documentElement || (node === doc.body && isPageScroller(pass))) continue
        if (isClippingOverflow(overflowX) || isClippingOverflow(overflowY)) {
          clips.push({ el: node, overflowX, overflowY, radii: readRadiiFromStyle(style) })
        }
      }
      return clips
    }

    /** Whether the body's overflow is the page's, as it is while the root element has none of its own. */
    function isPageScroller(pass) {
      const root = pass.styleOf(doc.documentElement)
      return (root.overflowX || 'visible') === 'visible' && (root.overflowY || 'visible') === 'visible'
    }

    function layoutOf(entry, pass, looking, viewport, bounds) {
      if (entry.kind === 'media') {
        const style = pass.styleOf(entry.el)
        return computeOverlayLayout({
          mediaRect: pass.rectOf(entry.el),
          mediaRadii: readRadiiFromStyle(style),
          clipAncestors: clipsOf(entry, pass, looking),
          viewport,
          bounds,
          ahead: AHEAD,
          minSize,
        })
      }
      const rect = linkBadgeRect(entry, pass)
      if (!rect) return { visible: false }
      let clip = { left: -UNBOUNDED, top: -UNBOUNDED, right: UNBOUNDED, bottom: UNBOUNDED }
      for (const ancestor of clipsOf(entry, pass, looking)) {
        clip = intersectBounds(clip, buildAxisClipRect(ancestor.rect, ancestor.overflowX, ancestor.overflowY))
      }
      const shown = visiblePart(rect, clip, { viewport, bounds, ahead: AHEAD })
      return shown ? { visible: true, ...rect, window: shown } : { visible: false }
    }

    let seenScroll = { x: 0, y: 0 }

    /** After a scroll too long for what's drawn ahead, says itself what's near the window: the browser may take a few
     * tenths of a second to. */
    function noteJump(viewport) {
      const x = Number(win.scrollX) || 0
      const y = Number(win.scrollY) || 0
      const jumped = Math.abs(x - seenScroll.x) > AHEAD / 2 || Math.abs(y - seenScroll.y) > AHEAD / 2
      seenScroll = { x, y }
      if (!jumped) return
      const near = { left: -AHEAD, top: -AHEAD, right: viewport.width + AHEAD, bottom: viewport.height + AHEAD }
      for (const entry of entries.values()) {
        const shown = intersectRects(entry.watchedEl.getBoundingClientRect?.(), near)
        if (shown.width > 0 && shown.height > 0) entry.intersecting = true
      }
    }

    function syncNow() {
      if (!doc || !win || entries.size === 0) {
        detachListeners()
        teardownHost()
        return
      }
      const started = now()
      const viewport = { width: Number(win.innerWidth) || 0, height: Number(win.innerHeight) || 0 }

      for (const entry of Array.from(entries.values())) {
        if (!entry.el.isConnected || !entry.owner.isConnected) removeTarget(entry.el)
        else if (!entry.watchedEl.isConnected) watch(entry)
      }
      noteJump(viewport)
      const near = Array.from(entries.values()).filter((entry) => entry.intersecting)
      settleLinks(near.filter((entry) => entry.kind === 'link'))
      const active = near.filter((entry) => entry.itemEl)
      if (active.length === 0) {
        teardownHost()
        return
      }
      if (!ensureHost()) return

      const looking = started - lookedAt >= lookEvery
      const pass = createPass(win)
      const origin = pass.rectOf(host)
      const root = doc.documentElement
      const scrollX = Number(win.scrollX) || 0
      const scrollY = Number(win.scrollY) || 0
      const bounds = {
        left: -scrollX,
        top: -scrollY,
        right: Math.max(viewport.width, Number(root?.scrollWidth) || 0) - scrollX,
        bottom: Math.max(viewport.height, Number(root?.scrollHeight) || 0) - scrollY,
      }

      const shown = []
      for (const entry of active) {
        const layout = layoutOf(entry, pass, looking, viewport, bounds)
        entry.layout = layout
        if (!layout.visible) continue
        entry.window = layout.window
        entry.frame = normalizeRect(layout)
        shown.push(entry)
      }

      const tops = new Set(shown.map((entry) => topLayerOf(entry.el)).filter(Boolean))
      const top = tops.size > 0 ? Array.from(tops).at(-1) : null
      const alone = top && (top === doc.fullscreenElement || /^dialog$/i.test(top.tagName ?? ''))

      if (looking) lookForCovers(shown, pass, viewport)
      for (const entry of shown) {
        // Behind the site's own dialog, a mark raised over it would show through.
        const behind = alone && !top.contains(entry.el)
        entry.holes = behind ? [] : holesOf(entry, pass, viewport)
        entry.clip = behind ? 'hidden' : buildCoverClip(entry.window, entry.holes)
      }

      raiseOver(top)
      for (const entry of active) {
        if (!entry.layout.visible || entry.clip === 'hidden') hideItem(entry)
        else drawItem(entry, origin)
      }

      if (looking) {
        lookedAt = now()
        // A page heavy enough for this to take long is looked at less often.
        lookEvery = Math.min(LOOK_AT_LEAST_EVERY, Math.max(LOOK_EVERY, (lookedAt - started) * 16))
        lookWanted = lookedAt < settlesAt
      }
      queueLook()
    }

    // ---- The menu of a badge ---------------------------------------------------------------------------------------

    /** The badge at a point of the window, unless something covers it there. */
    function badgeAt(x, y) {
      const inside = (rect) => x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom
      for (const entry of entries.values()) {
        if (!entry.itemEl?.isConnected || entry.itemEl.getAttribute('data-visible') !== '1') continue
        if (entry.mark.state === 'following' || !showsBadge(entry) || !inside(entry.window)) continue
        if (inside(entry.badgeEl.getBoundingClientRect()) && !(entry.holes ?? []).some(inside)) return entry
      }
      return null
    }

    /** The menu that's open, if any: its element, its entries' buttons, and the one picked. */
    let opened = null
    let asked = 0
    let pressed = null

    function closeMenu() {
      asked += 1
      if (!opened) return
      opened.el.remove()
      opened = null
    }

    async function openMenu(entry) {
      closeMenu()
      const request = asked
      const answer = await menu.ask(entry.owner)
      if (request !== asked || !layer || !entry.itemEl?.isConnected) return
      const el = doc.createElement('div')
      el.className = 'menu'
      el.setAttribute('role', 'menu')
      if (answer?.theme) el.setAttribute('data-theme', answer.theme)
      const actions = answer?.actions ?? []
      const items = actions.map(({ label, run }) => {
        const item = doc.createElement('div')
        item.className = 'menu-item'
        item.setAttribute('role', 'menuitem')
        item.textContent = label
        el.append(item)
        return { el: item, run }
      })
      if (items.length === 0) {
        const note = doc.createElement('div')
        note.className = 'menu-note'
        note.textContent = answer?.note ?? ''
        el.append(note)
      }
      layer.append(el)
      placeMenu(el, entry.badgeEl.getBoundingClientRect())
      opened = { el, items, picked: -1 }
    }

    /** Under its badge, or over it when there's no room below, and inside the window. */
    function placeMenu(el, badge) {
      const origin = host.getBoundingClientRect()
      const width = el.offsetWidth
      const height = el.offsetHeight
      const above = badge.bottom + 4 + height > win.innerHeight - 8 && badge.top - 4 - height > 8
      const top = above ? badge.top - 4 - height : Math.min(badge.bottom + 4, win.innerHeight - 8 - height)
      const left = Math.max(8, Math.min(badge.left, win.innerWidth - 8 - width))
      el.style.left = `${roundPx(left - origin.left)}px`
      el.style.top = `${roundPx(Math.max(8, top) - origin.top)}px`
      el.style.transformOrigin = `left ${above ? 'bottom' : 'top'}`
      el.setAttribute('data-open', '1')
    }

    function pickItem(index) {
      if (!opened) return
      opened.picked = index
      opened.items.forEach((item, at) => setAttr(item.el, 'data-picked', at === index ? '1' : '0'))
    }

    function itemAt(x, y) {
      return opened.items.findIndex(({ el }) => {
        const rect = el.getBoundingClientRect()
        return x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom
      })
    }

    function inMenu(x, y) {
      if (!opened) return false
      const rect = opened.el.getBoundingClientRect()
      return x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom
    }

    function runItem(index) {
      const item = opened?.items[index]
      if (!item) return
      closeMenu()
      void item.run()
    }

    /** Keeps an event from the site: it's the badge's, or the menu's. */
    function take(event) {
      event.preventDefault()
      event.stopImmediatePropagation()
    }

    const PRESSES = ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click']

    /**
     * A plain click on a badge opens its menu instead of the work. The badges let every event through to the page, so
     * the click is told by where it is, before the site hears of it: with a key held or another button, it's the
     * link's as anywhere else on it.
     */
    function onPress(event) {
      // A site's own script never opens the menu or picks from it.
      if (!event.isTrusted) return
      const { clientX: x, clientY: y, type } = event
      const plain = event.button === 0 && !event.ctrlKey && !event.shiftKey && !event.altKey && !event.metaKey
      if (inMenu(x, y)) {
        take(event)
        if (type === 'click' && plain) runItem(itemAt(x, y))
        return
      }
      if (type === 'pointerdown') {
        pressed = plain ? badgeAt(x, y) : null
        // A click elsewhere closes the menu, and so does one on its own badge.
        const own = opened?.of === pressed
        if (opened) closeMenu()
        if (pressed && own) pressed = { again: true }
      }
      if (!pressed) return
      take(event)
      // Let go of elsewhere, it isn't a click.
      if (type === 'mouseup') setTimeout(() => (pressed = null), 0)
      if (type !== 'click') return
      const entry = pressed
      pressed = null
      if (!entry.again) void openMenu(entry).then(() => opened && (opened.of = entry))
    }

    /** A middle click, or one with a key held, on a badge beside its link rather than over it. */
    function onOtherPress(event) {
      const held = event.type === 'auxclick' ? event.button === 1 : event.ctrlKey || event.shiftKey || event.metaKey
      if (!event.isTrusted || !held) return
      const entry = badgeAt(event.clientX, event.clientY)
      if (!entry || entry.owner.contains(event.target)) return
      take(event)
      menu.follow(entry.owner)
    }

    function onPoint(event) {
      if (opened) pickItem(itemAt(event.clientX, event.clientY))
    }

    function onMenuKey(event) {
      if (!opened || !event.isTrusted) return
      const last = opened.items.length - 1
      const to = {
        ArrowDown: opened.picked >= last ? 0 : opened.picked + 1,
        ArrowUp: opened.picked <= 0 ? last : opened.picked - 1,
        Home: 0,
        End: last,
      }[event.key]
      if (event.key === 'Escape') closeMenu()
      else if (event.key === 'Enter' || event.key === ' ') runItem(opened.picked)
      else if (to !== undefined) pickItem(to)
      else return
      take(event)
    }

    if (menu && win) {
      for (const name of PRESSES) win.addEventListener(name, onPress, true)
      for (const name of ['click', 'auxclick']) win.addEventListener(name, onOtherPress, true)
      win.addEventListener('pointermove', onPoint, { capture: true, passive: true })
      win.addEventListener('keydown', onMenuKey, true)
      win.addEventListener('blur', closeMenu)
    }

    function setAttr(el, name, value) {
      if (el.getAttribute(name) !== value) el.setAttribute(name, value)
    }

    function drawItem(entry, origin) {
      const { itemEl, frameEl, layout, window: shown } = entry
      if (itemEl.parentNode !== layer) layer.append(itemEl)
      const media = entry.kind === 'media'
      setAttr(itemEl, 'data-status', entry.mark.status)
      setAttr(itemEl, 'data-state', entry.mark.state)
      setAttr(itemEl, 'data-tone', toneOf(entry.mark))
      setAttr(itemEl, 'data-highlight', media ? current.images : current.links)
      setAttr(itemEl, 'data-badge', showsBadge(entry) ? '1' : '0')
      setAttr(itemEl, 'data-compact', layout.compact ? '1' : '0')
      setAttr(itemEl, 'data-visible', '1')
      const { state } = entry.mark
      const words = media ? badgeText(entry.mark) : (entry.place?.words ?? '')
      const drawn = words ? `${state} ${words}` : state
      if (entry.drawn !== drawn) {
        const parts = SIGNS[state].length > 0 ? [drawSign(doc, state, words !== '')] : []
        if (words) {
          const wordsEl = doc.createElement('span')
          wordsEl.textContent = words
          parts.push(wordsEl)
        }
        entry.badgeEl.replaceChildren(...parts)
        setAttr(entry.badgeEl, 'data-words', words ? '1' : '0')
        entry.drawn = drawn
      }
      if (words && !media) entry.badgeEl.style.setProperty('--words', `${wordsSize(entry.place?.size ?? 16)}px`)
      drawProgress(entry)
      const place = (el, left, top, width, height) => {
        el.style.left = `${roundPx(left)}px`
        el.style.top = `${roundPx(top)}px`
        el.style.width = `${roundPx(width)}px`
        el.style.height = `${roundPx(height)}px`
      }
      place(itemEl, shown.left - origin.left, shown.top - origin.top, shown.right - shown.left, shown.bottom - shown.top)
      place(frameEl, layout.left - shown.left, layout.top - shown.top, layout.width, layout.height)
      frameEl.style.borderRadius = layout.borderRadius ?? ''
      itemEl.style.clipPath = entry.clip ?? ''
    }

    /** Fills a downloading badge's ring. */
    function drawProgress({ badgeEl, mark }) {
      const known = typeof mark.progress === 'number'
      setAttr(badgeEl, 'data-turns', mark.state === 'downloading' && !known ? '1' : '0')
      if (mark.state !== 'downloading') return
      const filled = RING * Math.min(1, Math.max(0, known ? mark.progress : 0.25))
      // A sliver at least, so that it's told from a ring that isn't there.
      const dashes = `${roundPx(Math.max(filled, 1))} ${roundPx(RING)}`
      const ring = badgeEl.children[0]?.children[1]
      if (ring) setAttr(ring, 'stroke-dasharray', dashes)
    }

    /** How far the download of what `ownerEl` leads to is, 0 to 1, or `null` when it isn't known. */
    function setProgress(ownerEl, progress) {
      for (const entry of entries.values()) {
        if (entry.owner !== ownerEl) continue
        entry.mark = { ...entry.mark, progress }
        if (entry.drawn === 'downloading') drawProgress(entry)
      }
    }

    function makeItem(entry) {
      entry.itemEl = doc.createElement('div')
      entry.itemEl.className = 'item'
      entry.itemEl.setAttribute('data-kind', entry.kind)
      entry.frameEl = doc.createElement('div')
      entry.frameEl.className = 'frame'
      entry.badgeEl = doc.createElement('span')
      entry.badgeEl.className = 'badge'
      entry.frameEl.append(entry.badgeEl)
      entry.itemEl.append(entry.frameEl)
    }

    /** Who is followed is said whatever the styles are: they're about what's downloaded. */
    function showsBadge({ kind, mark }) {
      return mark.state === 'following' || (kind === 'media' ? current.imagesBadge : current.linksBadge)
    }

    /** Whether a mark draws anything in the layer: dimming and tinting are the page's own styles. */
    function drawsItem(entry) {
      return showsBadge(entry) || (entry.kind === 'media' && current.images === 'outline')
    }

    function setMark(kind, el, owner, mark, work) {
      if (!doc || !el || !owner || !Object.hasOwn(SIGNS, mark?.state)) return
      let entry = entries.get(el)
      if (entry && entry.kind !== kind) {
        removeTarget(el)
        entry = undefined
      }
      if (!entry) {
        entry = { kind, el, owner, mark, work, intersecting: true, itemEl: null }
        entries.set(el, entry)
        ensureObservers()
        ensureListeners()
        watch(entry)
      }
      entry.owner = owner
      entry.mark = mark
      entry.work = work ?? null
      if (kind === 'media') el.setAttribute?.(MEDIA_MARKER_ATTR, '1')
      else setTint(entry, entry.tintEl ?? el)
      if (!entry.itemEl && drawsItem(entry)) makeItem(entry)
      scheduleLook()
    }

    /** Marks a picture, for the link or the picture itself (`ownerEl`) that leads to `work`. */
    function setTarget(mediaEl, ownerEl, mark, work = null) {
      setMark('media', mediaEl, ownerEl, mark, work)
    }

    /** Marks a text link. */
    function setLink(linkEl, mark, work = null) {
      setMark('link', linkEl, linkEl, mark, work)
    }

    function watch(entry) {
      unwatch(entry)
      // A link around a block has no box of its own to watch.
      entry.watchedEl = entry.kind === 'link' ? (textNodesOf(entry.el).at(-1)?.parentElement ?? entry.el) : entry.el
      watched.set(entry.watchedEl, entry)
      intersectionObserver?.observe(entry.watchedEl)
      resizeObserver?.observe(entry.watchedEl)
    }

    function unwatch(entry) {
      const { watchedEl } = entry
      if (!watchedEl) return
      if (watched.get(watchedEl) === entry) watched.delete(watchedEl)
      intersectionObserver?.unobserve(watchedEl)
      resizeObserver?.unobserve(watchedEl)
    }

    function forget(entry) {
      entry.itemEl?.remove?.()
      clearRoom(entry)
      clearTint(entry)
      if (entry.kind === 'media') entry.el.removeAttribute?.(MEDIA_MARKER_ATTR)
      unwatch(entry)
    }

    function removeTarget(el) {
      const entry = entries.get(el)
      if (!entry) return
      entries.delete(el)
      forget(entry)
      if (entries.size === 0) {
        cancelScheduled()
        detachListeners()
        disconnectObservers()
        teardownHost()
      }
    }

    function removeOwner(ownerEl) {
      for (const entry of Array.from(entries.values())) {
        if (entry.owner === ownerEl) removeTarget(entry.el)
      }
    }

    function pruneDisconnected() {
      let removed = 0
      for (const entry of Array.from(entries.values())) {
        if (!entry.el.isConnected || !entry.owner.isConnected) {
          removeTarget(entry.el)
          removed += 1
        }
      }
      if (removed > 0) scheduleLook()
      return removed
    }

    function setStyle(next) {
      const merged = { ...DEFAULT_STYLE, ...next }
      if (Object.keys(merged).every((key) => merged[key] === current[key])) return
      current = merged
      for (const entry of entries.values()) {
        if (drawsItem(entry)) {
          if (!entry.itemEl) makeItem(entry)
        } else {
          entry.itemEl?.remove?.()
          entry.itemEl = null
        }
        if (entry.kind === 'link') {
          clearRoom(entry)
          entry.place = null
          setTint(entry, entry.tintEl ?? entry.el)
        }
      }
      scheduleLook()
    }

    function clear() {
      closeMenu()
      cancelScheduled()
      for (const entry of Array.from(entries.values())) forget(entry)
      entries.clear()
      watched.clear()
      covers = []
      disconnectObservers()
      detachListeners()
      teardownHost()
    }

    return {
      setStyle,
      setTarget,
      setLink,
      setProgress,
      removeTarget,
      removeOwner,
      pruneDisconnected,
      scheduleSync,
      scheduleLook,
      syncNow,
      clear,
      size: () => entries.size,
    }
  }

  /** The page's style for the elements that leave room for a badge. */
  function buildRoomCss(values) {
    const rules = Array.from(values)
      .sort((a, b) => a - b)
      .map((value) => `[${ROOM_ATTR}="${value}"] { padding-inline-end: ${value}px !important; }`)
    return `[${ROOM_BOX_ATTR}="1"] { box-sizing: border-box !important; }\n${rules.join('\n')}\n`
  }

  /**
   * Coordinates visibility-aware live refreshes: visible active tabs refresh immediately (coalescing mid-flight
   * invalidations into one follow-up pass), while hidden tabs stay dirty until `onVisibilityChange()`.
   */
  function createVisibilityRefreshController({ isVisible, isActive, runRefresh }) {
    let dirty = false
    let dirtyRevision = 0
    let inFlight = false
    let rerunNeeded = false

    async function executeLoop() {
      inFlight = true
      try {
        do {
          rerunNeeded = false
          dirty = false
          await runRefresh()
        } while (rerunNeeded && isActive() && isVisible())
      } finally {
        inFlight = false
        if (rerunNeeded && isActive() && !isVisible()) {
          dirty = true
          rerunNeeded = false
        }
      }
    }

    function requestRefresh(revision = 0) {
      if (!isActive()) {
        dirty = false
        rerunNeeded = false
        return 'inactive'
      }
      if (!isVisible()) {
        dirty = true
        dirtyRevision = Math.max(dirtyRevision, Number(revision) || 0)
        return 'deferred'
      }
      if (inFlight) {
        rerunNeeded = true
        return 'queued'
      }
      void executeLoop()
      return 'started'
    }

    function onVisibilityChange() {
      if (dirty && isVisible() && isActive()) {
        return requestRefresh(dirtyRevision)
      }
      return 'noop'
    }

    function reset() {
      dirty = false
      rerunNeeded = false
    }

    function isDirty() {
      return dirty
    }

    return {
      requestRefresh,
      onVisibilityChange,
      reset,
      isDirty,
    }
  }

  globalThis.TsundokuRestyleOverlay = {
    MIN_MEDIA_SIZE,
    OVERLAY_HOST_ATTR,
    MEDIA_MARKER_ATTR,
    intersectRects,
    isEligibleMediaRect,
    hasNonZeroRadius,
    formatBorderRadius,
    measureMediaRect,
    DEFAULT_STYLE,
    TINT_ATTR,
    ROOM_ATTR,
    computeOverlayLayout,
    buildCoverClip,
    colorAlpha,
    isOpaqueBackgroundImage,
    planLinkBadge,
    classifyCandidateElement,
    createOverlayManager,
    createVisibilityRefreshController,
  }
})()
