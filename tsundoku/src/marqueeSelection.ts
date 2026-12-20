import { useCallback, useEffect, useLayoutEffect, useRef, useState, type RefCallback, type RefObject } from "react"

export const DRAG_THRESHOLD_PX = 6
export const EDGE_SCROLL_ZONE_PX = 44
export const EDGE_SCROLL_MAX_PX_PER_FRAME = 18

export interface Rect {
  left: number
  top: number
  right: number
  bottom: number
}

/** Builds an axis-aligned normalized rectangle from two points. */
export function rectFromPoints(ax: number, ay: number, bx: number, by: number): Rect {
  return {
    left: Math.min(ax, bx),
    top: Math.min(ay, by),
    right: Math.max(ax, bx),
    bottom: Math.max(ay, by),
  }
}

/** Returns whether two rectangles intersect (edges touching counts as non-zero overlap only when interior meets). */
export function rectsIntersect(a: Rect, b: Rect): boolean {
  return a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

/**
 * Returns the keys spanned between `anchorKey` and `targetKey` inside `orderedKeys`, filtering disabled items.
 * Falls back to `[targetKey]` when either endpoint is missing or disabled.
 */
export function computeRangeKeys(
  orderedKeys: readonly string[],
  anchorKey: string | null,
  targetKey: string,
  isDisabled?: (key: string) => boolean,
): string[] {
  const disabled = (key: string) => isDisabled?.(key) ?? false
  const targetIndex = orderedKeys.indexOf(targetKey)
  if (targetIndex === -1 || disabled(targetKey)) {
    return disabled(targetKey) ? [] : [targetKey]
  }
  const anchorIndex = anchorKey === null ? -1 : orderedKeys.indexOf(anchorKey)
  if (anchorIndex === -1) return [targetKey]
  const start = Math.min(anchorIndex, targetIndex)
  const end = Math.max(anchorIndex, targetIndex)
  const range: string[] = []
  for (let index = start; index <= end; index += 1) {
    const key = orderedKeys[index]
    if (!disabled(key)) range.push(key)
  }
  return range
}

/** Vertical pixels to scroll per animation frame when the pointer is inside the top/bottom edge auto-scroll zone. */
export function edgeScrollDelta(clientY: number, containerTop: number, containerBottom: number): number {
  const height = containerBottom - containerTop
  if (height <= 0) return 0
  const zone = Math.min(EDGE_SCROLL_ZONE_PX, height / 3)
  if (zone <= 0) return 0
  if (clientY < containerTop + zone) {
    const ratio = Math.min(1, Math.max(0, (containerTop + zone - clientY) / zone))
    return -Math.ceil(ratio * EDGE_SCROLL_MAX_PX_PER_FRAME)
  }
  if (clientY > containerBottom - zone) {
    const ratio = Math.min(1, Math.max(0, (clientY - (containerBottom - zone)) / zone))
    return Math.ceil(ratio * EDGE_SCROLL_MAX_PX_PER_FRAME)
  }
  return 0
}

/** Interactive controls where clicking or dragging should act on the control instead of starting a marquee box. */
const INTERACTIVE_SELECTOR =
  'button, a, input, select, textarea, summary, [role="menuitem"], [contenteditable="true"], [data-marquee-ignore]'

/** Returns whether `target` sits inside an interactive control that owns its own pointer gesture. */
export function isInteractiveTarget(target: EventTarget | null): boolean {
  if (!target || typeof (target as Element).closest !== "function") return false
  return (target as Element).closest(INTERACTIVE_SELECTOR) !== null
}

function pointDistanceSq(x: number, y: number, rect: Rect): number {
  const dx = x < rect.left ? rect.left - x : x > rect.right ? x - rect.right : 0
  const dy = y < rect.top ? rect.top - y : y > rect.bottom ? y - rect.bottom : 0
  return dx * dx + dy * dy
}

/** Chooses the item touched first by a marquee sweep: preferring one under `start`, else closest to `start`. */
export function pickFirstTouchedKey(
  start: { x: number; y: number },
  intersectingKeys: readonly string[],
  rects: ReadonlyMap<string, Rect>,
): string | null {
  let bestKey: string | null = null
  let bestDist = Infinity
  for (const key of intersectingKeys) {
    const rect = rects.get(key)
    if (!rect) continue
    const dist = pointDistanceSq(start.x, start.y, rect)
    if (dist === 0) return key
    if (dist < bestDist) {
      bestDist = dist
      bestKey = key
    }
  }
  return bestKey
}

/**
 * Locks the target state (`true` = select, `false` = deselect) once the first item is touched during a drag: opposite
 * of that first touched item's current selection state.
 */
export function resolveSweepTarget(
  firstKey: string | null,
  lockedTarget: boolean | null,
  isSelected: (key: string) => boolean,
): boolean | null {
  if (lockedTarget !== null) return lockedTarget
  if (firstKey === null) return null
  return !isSelected(firstKey)
}

/** Finds the nearest scrollable container for `element` (or `element` itself if none). */
export function findScrollContainer(element: HTMLElement): HTMLElement {
  let current: HTMLElement | null = element
  while (current) {
    const style = window.getComputedStyle(current)
    const overflowY = style.overflowY
    if ((overflowY === "auto" || overflowY === "scroll" || overflowY === "overlay") && current.scrollHeight > current.clientHeight + 1) {
      return current
    }
    current = current.parentElement
  }
  return element
}

export interface UseMarqueeSelectionOptions {
  enabled?: boolean
  scrollRef?: RefObject<HTMLElement | null>
  /** Optional shared range-selection anchor ref synchronized with external click/keyboard handlers. */
  anchorRef?: RefObject<string | null>
  orderedKeys: readonly string[]
  isSelected: (key: string) => boolean
  isDisabled?: (key: string) => boolean
  ignorePointerDown?: (target: EventTarget | null) => boolean
  onCommit: (keys: string[], selected: boolean, lastTouchedKey?: string | null) => void
}

export interface MarqueeSelection {
  bindContainer: RefCallback<HTMLElement>
  bindOverlay: RefCallback<HTMLDivElement>
  handleToggle: (key: string, checked: boolean) => void
}

/**
 * Reusable pointer-based marquee box selection + Shift-click range selection across both List and Tile layouts
 * (including virtualized scroll containers and nested scopes via `data-marquee-scope`).
 */
export function useMarqueeSelection(options: UseMarqueeSelectionOptions): MarqueeSelection {
  const { anchorRef: externalAnchorRef } = options
  const [container, setContainer] = useState<HTMLElement | null>(null)
  const bindContainer = useCallback<RefCallback<HTMLElement>>((node) => {
    setContainer((current) => (current === node ? current : node))
  }, [])
  const overlayElRef = useRef<HTMLDivElement | null>(null)
  const bindOverlay = useCallback<RefCallback<HTMLDivElement>>((node) => {
    overlayElRef.current = node
  }, [])
  const optionsRef = useRef(options)
  useLayoutEffect(() => {
    optionsRef.current = options
  })

  const internalAnchorKeyRef = useRef<string | null>(null)
  const shiftHeldRef = useRef(false)

  useEffect(() => {
    if (!container) return
    container.setAttribute("data-marquee-scope", "")

    let dragging = false
    let active = false
    let pointerId = -1
    let scrollEl: HTMLElement = container
    let startClientX = 0
    let startClientY = 0
    let curClientX = 0
    let curClientY = 0
    let anchorContentX = 0
    let anchorContentY = 0
    let lockedTarget: boolean | null = null
    let touchedKeys = new Set<string>()
    let lastTouchedKey: string | null = null
    let rafId = 0
    const seenRects = new Map<string, Rect>()

    const getScrollOrigin = (el: HTMLElement) => {
      const rect = el.getBoundingClientRect()
      return {
        left: rect.left - el.scrollLeft,
        top: rect.top - el.scrollTop,
        rect,
      }
    }

    const clearPreviews = () => {
      for (const el of container.querySelectorAll<HTMLElement>("[data-marquee-preview]")) {
        el.removeAttribute("data-marquee-preview")
      }
    }

    const hideOverlay = () => {
      const box = overlayElRef.current
      if (box) box.style.display = "none"
    }

    const updateSweep = () => {
      const origin = getScrollOrigin(scrollEl)
      const currentContentX = curClientX - origin.left
      const currentContentY = curClientY - origin.top
      const contentBox = rectFromPoints(anchorContentX, anchorContentY, currentContentX, currentContentY)

      // Collect and cache content-space rects for all items belonging directly to this scope.
      const mountedByKey = new Map<string, HTMLElement>()
      for (const el of container.querySelectorAll<HTMLElement>("[data-select-key]")) {
        if (el.closest("[data-marquee-scope]") !== container) continue
        if (el.dataset.selectDisabled === "true") continue
        const key = el.dataset.selectKey
        if (!key) continue
        if (optionsRef.current.isDisabled?.(key)) continue
        const rect = el.getBoundingClientRect()
        if (rect.width === 0 && rect.height === 0) continue
        seenRects.set(key, {
          left: rect.left - origin.left,
          top: rect.top - origin.top,
          right: rect.right - origin.left,
          bottom: rect.bottom - origin.top,
        })
        mountedByKey.set(key, el)
      }

      const nextTouched = new Set<string>()
      const orderedIntersecting: string[] = []
      for (const [key, rect] of seenRects) {
        if (rectsIntersect(contentBox, rect)) {
          nextTouched.add(key)
          orderedIntersecting.push(key)
        }
      }

      if (lockedTarget === null && orderedIntersecting.length > 0) {
        const firstKey = pickFirstTouchedKey(
          { x: anchorContentX, y: anchorContentY },
          orderedIntersecting,
          seenRects,
        )
        lockedTarget = resolveSweepTarget(firstKey, lockedTarget, optionsRef.current.isSelected)
      }
      if (orderedIntersecting.length > 0) {
        lastTouchedKey = orderedIntersecting[orderedIntersecting.length - 1]
      }
      touchedKeys = nextTouched

      const previewMode = lockedTarget === false ? "deselect" : "select"
      for (const [key, el] of mountedByKey) {
        if (nextTouched.has(key)) el.setAttribute("data-marquee-preview", previewMode)
        else el.removeAttribute("data-marquee-preview")
      }

      // Position fixed portal overlay clipped to viewport + scroll container bounds when overflowed.
      const box = overlayElRef.current
      if (box) {
        const viewStartX = anchorContentX + origin.left
        const viewStartY = anchorContentY + origin.top
        const raw = rectFromPoints(viewStartX, viewStartY, curClientX, curClientY)
        const clipTop = scrollEl === document.documentElement ? 0 : Math.max(0, origin.rect.top)
        const clipBottom =
          scrollEl === document.documentElement ? window.innerHeight : Math.min(window.innerHeight, origin.rect.bottom)
        const clipLeft = scrollEl === document.documentElement ? 0 : Math.max(0, origin.rect.left)
        const clipRight =
          scrollEl === document.documentElement ? window.innerWidth : Math.min(window.innerWidth, origin.rect.right)
        const left = Math.max(clipLeft, raw.left)
        const top = Math.max(clipTop, raw.top)
        const right = Math.min(clipRight, raw.right)
        const bottom = Math.min(clipBottom, raw.bottom)
        box.style.display = "block"
        box.style.left = `${left}px`
        box.style.top = `${top}px`
        box.style.width = `${Math.max(0, right - left)}px`
        box.style.height = `${Math.max(0, bottom - top)}px`
      }
    }

    const tickAutoScroll = () => {
      if (!active) return
      const rect = scrollEl.getBoundingClientRect()
      const delta = edgeScrollDelta(curClientY, rect.top, rect.bottom)
      if (delta !== 0) {
        const prevTop = scrollEl.scrollTop
        scrollEl.scrollTop = prevTop + delta
        if (scrollEl.scrollTop !== prevTop) updateSweep()
      }
      rafId = window.requestAnimationFrame(tickAutoScroll)
    }

    const cleanupDrag = () => {
      dragging = false
      active = false
      lockedTarget = null
      touchedKeys = new Set()
      seenRects.clear()
      if (rafId) {
        window.cancelAnimationFrame(rafId)
        rafId = 0
      }
      if (pointerId !== -1 && container.hasPointerCapture(pointerId)) {
        try {
          container.releasePointerCapture(pointerId)
        } catch {
          // Ignore if element detached mid-drag.
        }
      }
      pointerId = -1
      clearPreviews()
      hideOverlay()
      window.removeEventListener("pointermove", onPointerMove)
      window.removeEventListener("pointerup", onPointerUp)
      window.removeEventListener("pointercancel", onPointerCancel)
      window.removeEventListener("keydown", onKeyDown)
    }

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && active) {
        event.preventDefault()
        cleanupDrag()
      }
    }

    const onPointerCancel = () => {
      cleanupDrag()
    }

    const onPointerMove = (event: PointerEvent) => {
      if (!dragging || event.pointerId !== pointerId) return
      curClientX = event.clientX
      curClientY = event.clientY
      if (!active) {
        const dx = curClientX - startClientX
        const dy = curClientY - startClientY
        if (Math.hypot(dx, dy) < DRAG_THRESHOLD_PX) return
        active = true
        window.getSelection()?.removeAllRanges()
        try {
          container.setPointerCapture(pointerId)
        } catch {
          // Best effort capture.
        }
        rafId = window.requestAnimationFrame(tickAutoScroll)
      }
      updateSweep()
    }

    const onPointerUp = (event: PointerEvent) => {
      if (!dragging || event.pointerId !== pointerId) return
      const wasActive = active
      const committedKeys = [...touchedKeys]
      const target = lockedTarget
      const nextAnchor = lastTouchedKey
      cleanupDrag()
      if (!wasActive) return

      // Suppress the synthetic click generated by releasing inside a `<label>` or `<div role="button">` tile.
      const stopClick = (clickEvent: MouseEvent) => {
        clickEvent.preventDefault()
        clickEvent.stopPropagation()
      }
      window.addEventListener("click", stopClick, true)
      window.setTimeout(() => window.removeEventListener("click", stopClick, true), 0)

      if (committedKeys.length > 0 && target !== null) {
        if (nextAnchor !== null) {
          if (externalAnchorRef) {
            externalAnchorRef.current = nextAnchor
          } else {
            internalAnchorKeyRef.current = nextAnchor
          }
        }
        optionsRef.current.onCommit(committedKeys, target, nextAnchor)
      }
    }

    const onPointerDown = (event: PointerEvent) => {
      if (optionsRef.current.enabled === false) return
      const targetEl = event.target as Element | null
      if (targetEl?.closest("[data-marquee-scope]") !== container) return
      // Capture Shift state before interactive-control checks so Shift-clicking `<input type="checkbox">` works.
      shiftHeldRef.current = event.shiftKey
      if (event.button !== 0 || event.pointerType === "touch") return
      if (isInteractiveTarget(event.target)) return
      if (optionsRef.current.ignorePointerDown?.(event.target)) return

      dragging = true
      active = false
      pointerId = event.pointerId
      scrollEl = optionsRef.current.scrollRef?.current ?? findScrollContainer(container)
      startClientX = event.clientX
      startClientY = event.clientY
      curClientX = event.clientX
      curClientY = event.clientY
      const origin = getScrollOrigin(scrollEl)
      anchorContentX = startClientX - origin.left
      anchorContentY = startClientY - origin.top
      lockedTarget = null
      touchedKeys = new Set()
      lastTouchedKey = null
      seenRects.clear()

      window.addEventListener("pointermove", onPointerMove)
      window.addEventListener("pointerup", onPointerUp)
      window.addEventListener("pointercancel", onPointerCancel)
      window.addEventListener("keydown", onKeyDown)
    }

    container.addEventListener("pointerdown", onPointerDown, true)
    return () => {
      cleanupDrag()
      container.removeEventListener("pointerdown", onPointerDown, true)
      container.removeAttribute("data-marquee-scope")
    }
  }, [container, externalAnchorRef])

  const handleToggle = useCallback(
    (key: string, checked: boolean) => {
      const shifted = shiftHeldRef.current
      shiftHeldRef.current = false
      const currentAnchor = externalAnchorRef ? externalAnchorRef.current : internalAnchorKeyRef.current
      const { orderedKeys, isDisabled, onCommit } = optionsRef.current
      if (shifted && currentAnchor !== null && orderedKeys.includes(currentAnchor)) {
        const range = computeRangeKeys(orderedKeys, currentAnchor, key, isDisabled)
        if (range.length > 0) {
          onCommit(range, checked, key)
          return
        }
      }
      if (externalAnchorRef) {
        externalAnchorRef.current = key
      } else {
        internalAnchorKeyRef.current = key
      }
      onCommit([key], checked, key)
    },
    [externalAnchorRef],
  )

  return { bindContainer, bindOverlay, handleToggle }
}
