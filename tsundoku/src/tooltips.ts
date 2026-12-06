import { TOOLTIP_CLASSES, classes } from "./components/styles"

/*
  The app's tooltips, in place of the system's: every element with a `data-tooltip` (its hover text) shows it in one
  small box drawn over everything, styled like a `Menu`'s list, so it follows both themes. `components/Tooltip.tsx`
  puts one on a wrapper, to name an icon-only control; anything else that has a hover text carries the attribute
  itself, where a native `title` would have gone. `trackTooltips` (main.tsx) listens for them on the whole document.
*/

/** The attribute holding an element's hover text. */
const TOOLTIP_ATTRIBUTE = "data-tooltip"
const WITH_TOOLTIP = `[${TOOLTIP_ATTRIBUTE}]:not([${TOOLTIP_ATTRIBUTE}=""])`

/** How long the pointer rests on an element, or the keyboard's focus stays on it, before its tooltip shows. */
const SHOW_AFTER_MS = 500
/** Moving to another element this soon after a tooltip closed shows the next one at once. */
const STAYS_WARM_FOR_MS = 300
/** Space between an element and its tooltip. */
const GAP_PX = 6
/** Space between a tooltip and the window's edges. */
const EDGE_PX = 8
/** Taller than this (a picture, a card), an element has its tooltip by the pointer rather than under it. */
const NEAR_POINTER_ABOVE_PX = 48
/** Space between the pointer and a tooltip under it, past the arrow cursor's tip. */
const POINTER_GAP_PX = 20
/** How often a shown tooltip checks that its element is still there and still says the same. */
const RECHECK_MS = 200

/** Up to 28 rem wide (a long title, a path), its lines kept: a picture's hover text gives its title and details a line
 * each. */
const BOX_CLASSES = classes(
  "pointer-events-none fixed z-50 max-w-md whitespace-pre-line wrap-break-word",
  TOOLTIP_CLASSES,
)

interface Point {
  x: number
  y: number
}

interface Size {
  width: number
  height: number
}

interface Rect extends Size {
  left: number
  top: number
}

interface Placement {
  /** The element whose tooltip it is. */
  around: Rect
  box: Size
  window: Size
  /** Where the pointer rests, for an element taller than a line (a picture), whose tooltip then sits by it. */
  pointer?: Point
}

/**
 * Where a tooltip goes: under its element (over it when there's no room below), centered on it, or starting at its
 * left edge when the element is wider than the tooltip, so a cut-short title's whole text starts where it does. A
 * tall element's tooltip sits under the pointer instead (over it when there's no room). Kept 8 px from the window's
 * edges either way.
 */
export function placeTooltip({ around, box, window, pointer }: Placement): Point {
  const nearPointer = pointer !== undefined && around.height > NEAR_POINTER_ABOVE_PX
  const fitsBelow = (top: number) => top + box.height + EDGE_PX <= window.height
  let x: number
  let y: number
  if (nearPointer) {
    const below = pointer.y + POINTER_GAP_PX
    y = fitsBelow(below) ? below : pointer.y - GAP_PX - box.height
    x = pointer.x - box.width / 2
  } else {
    const below = around.top + around.height + GAP_PX
    y = fitsBelow(below) ? below : around.top - GAP_PX - box.height
    x = around.width > box.width ? around.left : around.left + around.width / 2 - box.width / 2
  }
  return {
    x: Math.min(Math.max(x, EDGE_PX), window.width - box.width - EDGE_PX),
    y: Math.max(y, EDGE_PX),
  }
}

/** Whether a hover text only repeats what its element already shows in full (a title that fits), so it's not shown. */
function showsInFull(element: HTMLElement, text: string): boolean {
  const shown = (element instanceof HTMLInputElement ? element.value : element.textContent) ?? ""
  if (shown.trim() !== text.trim()) return false
  return ![element, ...element.querySelectorAll<HTMLElement>("*")].some(
    (part) => part.scrollWidth > part.clientWidth || part.scrollHeight > part.clientHeight,
  )
}

/** The element whose tooltip an event concerns: the nearest with a hover text, from the event's target up. */
function withTooltip(target: EventTarget | null): HTMLElement | null {
  return target instanceof Element ? target.closest<HTMLElement>(WITH_TOOLTIP) : null
}

/** Starts showing tooltips. Called once, before the first render. */
export function trackTooltips() {
  /** The element the pointer is on, or the keyboard's focus is on, whose tooltip shows or is about to. */
  let current: HTMLElement | null = null
  /** Whether `current` came from the keyboard's focus rather than the pointer. */
  let fromFocus = false
  let pointer: Point = { x: 0, y: 0 }
  let box: HTMLDivElement | null = null
  let shownText = ""
  let timer: ReturnType<typeof setTimeout> | undefined
  let recheck: ReturnType<typeof setInterval> | undefined
  let lastHiddenAt = 0

  const hide = () => {
    clearTimeout(timer)
    clearInterval(recheck)
    if (!box) return
    box.remove()
    box = null
    lastHiddenAt = Date.now()
  }

  // A new box each time, so it fades in again. It's drawn hidden at the top left, measured, then moved, before the
  // browser paints.
  const show = () => {
    hide()
    const element = current
    if (!element?.isConnected) return
    const text = element.getAttribute(TOOLTIP_ATTRIBUTE) ?? ""
    if (!text || showsInFull(element, text)) return
    box = document.createElement("div")
    box.className = BOX_CLASSES
    box.setAttribute("aria-hidden", "true")
    box.style.left = "0px"
    box.style.top = "0px"
    box.style.visibility = "hidden"
    box.textContent = text
    document.body.append(box)
    shownText = text
    const around = element.getBoundingClientRect()
    const { width, height } = box.getBoundingClientRect()
    const place = placeTooltip({
      around,
      box: { width, height },
      window: { width: window.innerWidth, height: window.innerHeight },
      pointer: fromFocus ? undefined : pointer,
    })
    box.style.left = `${place.x}px`
    box.style.top = `${place.y}px`
    box.style.visibility = "visible"
    recheck = setInterval(() => {
      if (!element.isConnected || element.getAttribute(TOOLTIP_ATTRIBUTE) !== shownText) show()
    }, RECHECK_MS)
  }

  const showSoon = (element: HTMLElement, focused: boolean) => {
    hide()
    current = element
    fromFocus = focused
    const delay = Date.now() - lastHiddenAt < STAYS_WARM_FOR_MS ? 0 : SHOW_AFTER_MS
    timer = setTimeout(show, delay)
  }

  const leave = () => {
    hide()
    current = null
  }

  document.addEventListener("pointerover", (event) => {
    pointer = { x: event.clientX, y: event.clientY }
    const element = withTooltip(event.target)
    if (element === current) return
    if (element) showSoon(element, false)
    // A tooltip the keyboard's focus brought stays while the pointer moves about elsewhere.
    else if (!fromFocus) leave()
  })
  document.addEventListener("pointermove", (event) => {
    pointer = { x: event.clientX, y: event.clientY }
  })
  // Leaving the window: nothing else is under the pointer to say so.
  document.addEventListener("pointerout", (event) => {
    if (!event.relatedTarget) leave()
  })
  // After a press, the tooltip stays away until the pointer moves on to another element, so it doesn't cover what the
  // press opened.
  document.addEventListener("pointerdown", hide, true)
  document.addEventListener("focusin", (event) => {
    const element = withTooltip(event.target)
    if (element && event.target instanceof Element && event.target.matches(":focus-visible")) showSoon(element, true)
  })
  document.addEventListener("focusout", () => {
    if (fromFocus) leave()
  })
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") hide()
  })
  window.addEventListener("scroll", hide, true)
  window.addEventListener("resize", hide)
  window.addEventListener("blur", leave)
}
