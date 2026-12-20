// Non-invasive floating Shadow DOM overlay layer and pure layout geometry helpers for page restyling.

(() => {
  const MIN_MEDIA_SIZE = 48
  const OVERLAY_HOST_ATTR = 'data-tsundoku-restyle-overlay-host'
  const MEDIA_MARKER_ATTR = 'data-tsundoku-media'
  const UNBOUNDED = 1e9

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

  function computeOverlayLayout({
    mediaRect,
    mediaRadii = null,
    clipAncestors = [],
    viewport = { width: 1280, height: 720 },
    minSize = MIN_MEDIA_SIZE,
    blocker = null,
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

    if (blocker?.kind === 'full') {
      return { visible: false, eligible: true }
    }
    if (blocker?.kind === 'top' && Number.isFinite(blocker.bottom)) {
      outerClip.top = Math.max(outerClip.top, blocker.bottom)
    }

    const viewportRect = {
      left: 0,
      top: 0,
      right: Math.max(0, Number(viewport?.width) || 0),
      bottom: Math.max(0, Number(viewport?.height) || 0),
    }

    const effectiveClip = intersectBounds(outerClip, viewportRect)
    const onScreen = intersectRects(frameRect, effectiveClip)
    if (onScreen.width <= 0 || onScreen.height <= 0) {
      return { visible: false, eligible: true }
    }

    const insetTop = Math.max(0, outerClip.top - frameRect.top)
    const insetRight = Math.max(0, frameRect.right - outerClip.right)
    const insetBottom = Math.max(0, frameRect.bottom - outerClip.bottom)
    const insetLeft = Math.max(0, outerClip.left - frameRect.left)

    if (insetLeft + insetRight >= frameRect.width || insetTop + insetBottom >= frameRect.height) {
      return { visible: false, eligible: true }
    }

    const needsClipPath =
      insetTop > 0.5 || insetRight > 0.5 || insetBottom > 0.5 || insetLeft > 0.5
    const roundInset = (n) => `${Math.round(n * 100) / 100}px`
    const clipPath = needsClipPath
      ? `inset(${roundInset(insetTop)} ${roundInset(insetRight)} ${roundInset(insetBottom)} ${roundInset(insetLeft)})`
      : null

    return {
      visible: true,
      eligible: true,
      left: Math.round(frameRect.left * 100) / 100,
      top: Math.round(frameRect.top * 100) / 100,
      width: Math.round(frameRect.width * 100) / 100,
      height: Math.round(frameRect.height * 100) / 100,
      borderRadius: formatBorderRadius(radii),
      compact: frameRect.width < 72 || frameRect.height < 72,
      clipPath,
    }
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
    if (hasPendingZeroMedia && textLength === 0) return 'media-pending'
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

  function detectOverlayBlocker(doc, win, mediaEl, mediaRect) {
    if (!doc || typeof doc.elementFromPoint !== 'function' || !mediaRect || mediaRect.width <= 0 || mediaRect.height <= 0) {
      return null
    }
    const vw = Number(win?.innerWidth) || 0
    const vh = Number(win?.innerHeight) || 0
    if (vw <= 0 || vh <= 0) return null

    const x = Math.min(vw - 1, Math.max(0, mediaRect.left + mediaRect.width / 2))
    const centerY = Math.min(vh - 1, Math.max(0, mediaRect.top + mediaRect.height / 2))
    const centerHit = doc.elementFromPoint(x, centerY)
    if (
      centerHit &&
      centerHit !== mediaEl &&
      !mediaEl.contains?.(centerHit) &&
      !centerHit.contains?.(mediaEl)
    ) {
      if (isExternalOverlayLayer(centerHit, mediaEl, win)) {
        return { kind: 'full' }
      }
    }

    const topY = mediaRect.top + 4
    if (topY >= 0 && topY < vh) {
      const topHit = doc.elementFromPoint(x, topY)
      if (topHit && topHit !== mediaEl && !mediaEl.contains?.(topHit) && !topHit.contains?.(mediaEl)) {
        const blockingLayer = findFixedOrStickyAncestor(topHit, mediaEl, win)
        if (blockingLayer) {
          const blockRect = blockingLayer.getBoundingClientRect?.()
          if (blockRect && blockRect.bottom > mediaRect.top && blockRect.bottom < mediaRect.bottom) {
            return { kind: 'top', bottom: blockRect.bottom }
          }
          if (blockRect && blockRect.bottom >= mediaRect.bottom) {
            return { kind: 'full' }
          }
        }
      }
    }
    return null
  }

  function findFixedOrStickyAncestor(el, targetMedia, win) {
    let cur = el
    let depth = 0
    while (cur && cur.nodeType === 1 && depth < 12) {
      if (cur === targetMedia || cur.contains?.(targetMedia)) return null
      const style = win?.getComputedStyle?.(cur)
      const pos = style?.position
      if (pos === 'fixed' || pos === 'sticky' || cur.getAttribute?.('role') === 'dialog') {
        return cur
      }
      cur = cur.parentElement
      depth += 1
    }
    return null
  }

  function isExternalOverlayLayer(el, targetMedia, win) {
    return Boolean(findFixedOrStickyAncestor(el, targetMedia, win))
  }

  function createOverlayManager({
    doc = typeof document !== 'undefined' ? document : null,
    win = typeof window !== 'undefined' ? window : null,
    minSize = MIN_MEDIA_SIZE,
    preset = 'dimmed-badge',
  } = {}) {
    let currentPreset = preset
    let host = null
    let shadow = null
    let layer = null
    let rafId = null
    let listenersAttached = false
    let intersectionObserver = null
    let resizeObserver = null

    /** @type {Map<Element, { owner: Element, status: 'downloaded' | 'queued', itemEl: HTMLElement, badgeEl: HTMLElement, intersecting: boolean }>} */
    const entries = new Map()

    function buildShadowCss() {
      return `
      :host {
        pointer-events: none;
      }
      .layer {
        position: fixed;
        inset: 0;
        width: 100vw;
        height: 100vh;
        pointer-events: none;
        overflow: hidden;
      }
      .item {
        position: fixed;
        box-sizing: border-box;
        pointer-events: none;
        margin: 0;
        padding: 0;
        display: none;
      }
      .item[data-visible="1"] {
        display: block;
      }
      .item[data-preset="outline-badge"][data-status="downloaded"] {
        box-shadow: inset 0 0 0 2.5px #15803d;
      }
      .item[data-preset="outline-badge"][data-status="queued"] {
        box-shadow: inset 0 0 0 2.5px #165e83;
      }
      .badge {
        position: absolute;
        top: 6px;
        right: 6px;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        min-width: 18px;
        height: 18px;
        padding: 0 5px;
        box-sizing: border-box;
        border-radius: 9999px;
        font-family: 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif;
        font-size: 11px;
        font-weight: 700;
        line-height: 1;
        color: #ffffff;
        box-shadow: 0 1px 4px rgba(0, 0, 0, 0.42);
        pointer-events: none;
      }
      .item[data-compact="1"] .badge {
        top: 4px;
        right: 4px;
      }
      .item[data-status="downloaded"] .badge {
        background: #15803d;
      }
      .item[data-status="queued"] .badge {
        background: #165e83;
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
        'position:fixed!important;inset:0!important;width:100vw!important;height:100vh!important;pointer-events:none!important;overflow:hidden!important;margin:0!important;padding:0!important;border:0!important;background:transparent!important;z-index:2147483640!important;contain:layout style!important;'
      shadow = host.attachShadow({ mode: 'closed' })
      const styleEl = doc.createElement('style')
      styleEl.textContent = buildShadowCss()
      layer = doc.createElement('div')
      layer.className = 'layer'
      shadow.append(styleEl, layer)
      parent.append(host)
      return layer
    }

    function teardownHost() {
      if (host) {
        host.remove?.()
      }
      host = null
      shadow = null
      layer = null
    }

    function ensureObservers() {
      if (!intersectionObserver && typeof IntersectionObserver === 'function') {
        intersectionObserver = new IntersectionObserver(
          (ioEntries) => {
            let changed = false
            for (const ioEntry of ioEntries) {
              const tracked = entries.get(ioEntry.target)
              if (!tracked) continue
              const nextIntersecting = ioEntry.isIntersecting === true
              if (tracked.intersecting !== nextIntersecting) {
                tracked.intersecting = nextIntersecting
                if (!nextIntersecting) {
                  tracked.itemEl.removeAttribute('data-visible')
                }
                changed = true
              }
            }
            if (changed) scheduleSync()
          },
          { root: null, rootMargin: '0px', threshold: 0 },
        )
      }
      if (!resizeObserver && typeof ResizeObserver === 'function') {
        resizeObserver = new ResizeObserver(() => {
          scheduleSync()
        })
        if (doc?.documentElement) resizeObserver.observe(doc.documentElement)
      }
    }

    function onViewportChange() {
      scheduleSync()
    }

    function ensureListeners() {
      if (listenersAttached || !doc || !win) return
      win.addEventListener('scroll', onViewportChange, { capture: true, passive: true })
      win.addEventListener('resize', onViewportChange, { passive: true })
      doc.addEventListener('fullscreenchange', onViewportChange, true)
      listenersAttached = true
    }

    function detachListeners() {
      if (!listenersAttached || !doc || !win) return
      win.removeEventListener('scroll', onViewportChange, true)
      win.removeEventListener('resize', onViewportChange)
      doc.removeEventListener('fullscreenchange', onViewportChange, true)
      listenersAttached = false
    }

    function scheduleSync() {
      if (rafId !== null || entries.size === 0 || !win) return
      const raf = typeof win.requestAnimationFrame === 'function' ? win.requestAnimationFrame.bind(win) : null
      if (!raf) {
        syncNow()
        return
      }
      let executedSync = false
      const id = raf(() => {
        executedSync = true
        rafId = null
        syncNow()
      })
      if (!executedSync) {
        rafId = id
      }
    }

    function cancelScheduledSync() {
      if (rafId === null || !win) return
      const cancel =
        typeof win.cancelAnimationFrame === 'function' ? win.cancelAnimationFrame.bind(win) : null
      if (cancel) cancel(rafId)
      rafId = null
    }

    function hideItem(entry) {
      entry.itemEl.removeAttribute('data-visible')
    }

    function syncNow() {
      if (!doc || !win || entries.size === 0) {
        detachListeners()
        teardownHost()
        return
      }

      const fullscreenEl = doc.fullscreenElement ?? null
      const viewport = {
        width: Number(win.innerWidth) || 0,
        height: Number(win.innerHeight) || 0,
      }
      let anyVisible = false

      for (const [mediaEl, entry] of Array.from(entries.entries())) {
        if (!mediaEl.isConnected || !entry.owner.isConnected) {
          removeTarget(mediaEl)
          continue
        }
        if (fullscreenEl && !fullscreenEl.contains?.(mediaEl)) {
          hideItem(entry)
          continue
        }
        if (!entry.intersecting) {
          hideItem(entry)
          continue
        }

        const mediaRect = mediaEl.getBoundingClientRect?.()
        const style = win.getComputedStyle?.(mediaEl)
        const mediaRadii = readRadiiFromStyle(style)
        const clipAncestors = collectClipAncestors(mediaEl, win)
        const blocker = detectOverlayBlocker(doc, win, mediaEl, mediaRect)

        const layout = computeOverlayLayout({
          mediaRect,
          mediaRadii,
          clipAncestors,
          viewport,
          minSize,
          blocker,
        })

        if (!layout.visible) {
          hideItem(entry)
          continue
        }

        anyVisible = true
        const targetLayer = ensureHost()
        if (targetLayer && entry.itemEl.parentNode !== targetLayer) {
          targetLayer.append(entry.itemEl)
        }

        entry.itemEl.setAttribute('data-status', entry.status)
        entry.itemEl.setAttribute('data-preset', currentPreset)
        entry.itemEl.setAttribute('data-visible', '1')
        if (layout.compact) entry.itemEl.setAttribute('data-compact', '1')
        else entry.itemEl.removeAttribute('data-compact')
        entry.badgeEl.textContent = entry.status === 'downloaded' ? '\u2713' : '\u22ef'

        entry.itemEl.style.left = `${layout.left}px`
        entry.itemEl.style.top = `${layout.top}px`
        entry.itemEl.style.width = `${layout.width}px`
        entry.itemEl.style.height = `${layout.height}px`
        entry.itemEl.style.borderRadius = layout.borderRadius
        entry.itemEl.style.clipPath = layout.clipPath ?? ''
      }

      if (!anyVisible && entries.size === 0) {
        detachListeners()
        teardownHost()
      } else if (!anyVisible) {
        teardownHost()
      }
    }

    function setTarget(mediaEl, ownerEl, status) {
      if (!doc || !mediaEl || !ownerEl || (status !== 'downloaded' && status !== 'queued')) return
      const existing = entries.get(mediaEl)
      if (existing) {
        existing.owner = ownerEl
        existing.status = status
        existing.itemEl.setAttribute('data-status', status)
        existing.itemEl.setAttribute('data-preset', currentPreset)
        existing.badgeEl.textContent = status === 'downloaded' ? '\u2713' : '\u22ef'
        mediaEl.setAttribute?.(MEDIA_MARKER_ATTR, '1')
        scheduleSync()
        return
      }

      ensureObservers()
      ensureListeners()
      const targetLayer = ensureHost()
      if (!targetLayer) return

      const itemEl = doc.createElement('div')
      itemEl.className = 'item'
      itemEl.setAttribute('data-status', status)
      itemEl.setAttribute('data-preset', currentPreset)

      const badgeEl = doc.createElement('span')
      badgeEl.className = 'badge'
      badgeEl.textContent = status === 'downloaded' ? '\u2713' : '\u22ef'
      itemEl.append(badgeEl)
      targetLayer.append(itemEl)

      mediaEl.setAttribute?.(MEDIA_MARKER_ATTR, '1')
      entries.set(mediaEl, {
        owner: ownerEl,
        status,
        itemEl,
        badgeEl,
        intersecting: true,
      })

      intersectionObserver?.observe(mediaEl)
      resizeObserver?.observe(mediaEl)
      scheduleSync()
    }

    function removeTarget(mediaEl) {
      const existing = entries.get(mediaEl)
      if (!existing) return
      entries.delete(mediaEl)
      existing.itemEl.remove?.()
      mediaEl.removeAttribute?.(MEDIA_MARKER_ATTR)
      intersectionObserver?.unobserve(mediaEl)
      resizeObserver?.unobserve(mediaEl)
      if (entries.size === 0) {
        cancelScheduledSync()
        detachListeners()
        teardownHost()
      }
    }

    function removeOwner(ownerEl) {
      for (const [mediaEl, entry] of Array.from(entries.entries())) {
        if (entry.owner === ownerEl) {
          removeTarget(mediaEl)
        }
      }
    }

    function pruneDisconnected() {
      let removed = 0
      for (const [mediaEl, entry] of Array.from(entries.entries())) {
        if (!mediaEl.isConnected || !entry.owner.isConnected) {
          removeTarget(mediaEl)
          removed += 1
        }
      }
      if (removed > 0 && entries.size > 0) scheduleSync()
      return removed
    }

    function setPreset(nextPreset) {
      if (typeof nextPreset === 'string' && nextPreset !== currentPreset) {
        currentPreset = nextPreset
        for (const entry of entries.values()) {
          entry.itemEl.setAttribute('data-preset', currentPreset)
        }
        scheduleSync()
      }
    }

    function clear() {
      cancelScheduledSync()
      for (const mediaEl of Array.from(entries.keys())) {
        const entry = entries.get(mediaEl)
        entry?.itemEl.remove?.()
        mediaEl.removeAttribute?.(MEDIA_MARKER_ATTR)
      }
      entries.clear()
      intersectionObserver?.disconnect()
      intersectionObserver = null
      resizeObserver?.disconnect()
      resizeObserver = null
      detachListeners()
      teardownHost()
    }

    function size() {
      return entries.size
    }

    return {
      setPreset,
      setTarget,
      removeTarget,
      removeOwner,
      pruneDisconnected,
      scheduleSync,
      syncNow,
      clear,
      size,
    }
  }

  /**
   * Diffs canonical `checkUrls` statuses against previously cached statuses so additions, upgrades, downgrades, and
   * removals (live unmarking) all apply accurately.
   * @param {Iterable<string>} trackedUrls
   * @param {Map<string, 'downloaded' | 'queued' | null>} previousCache
   * @param {Record<string, unknown> | null | undefined} incomingStatuses
   * @returns {{ toStamp: Array<{ url: string, status: 'downloaded' | 'queued' }>, toUnmark: string[], unchanged: string[] }}
   */
  function diffCanonicalStatuses(trackedUrls, previousCache, incomingStatuses) {
    const toStamp = []
    const toUnmark = []
    const unchanged = []
    for (const url of trackedUrls) {
      const raw = incomingStatuses ? incomingStatuses[url] : null
      const nextStatus = raw === 'downloaded' || raw === 'queued' ? raw : null
      const prevRaw = previousCache.get(url)
      const prevStatus = prevRaw === 'downloaded' || prevRaw === 'queued' ? prevRaw : null
      if (nextStatus !== null && nextStatus !== prevStatus) {
        toStamp.push({ url, status: nextStatus })
      } else if (nextStatus === null && prevStatus !== null) {
        toUnmark.push(url)
      } else {
        unchanged.push(url)
      }
    }
    return { toStamp, toUnmark, unchanged }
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
    computeOverlayLayout,
    classifyCandidateElement,
    createOverlayManager,
    diffCanonicalStatuses,
    createVisibilityRefreshController,
  }
})()
