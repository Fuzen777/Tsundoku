import { TOOLTIP_CLASSES, classes } from "./components/styles"

/*
  The app's tooltips, in place of the system's: every element with a `data-tooltip` (its hover text) shows it in one
  dark chip drawn over everything, with an arrow pointing at the element, so it never passes for Windows' own.
  `data-tooltip-keys` adds the element's shortcut as key caps after its first line. `components/Tooltip.tsx` puts one
  on a wrapper, to name an icon-only control; anything else that has a hover text carries the attributes itself, where
  a native `title` would have gone. `trackTooltips` (main.tsx) listens for them on the whole document.
*/

/** The attribute holding an element's hover text. */
const TOOLTIP_ATTRIBUTE = "data-tooltip"
/** The attribute holding its shortcut ("Ctrl+1", "Ctrl+V Anywhere"), shown as key caps. */
const KEYS_ATTRIBUTE = "data-tooltip-keys"
const WITH_TOOLTIP = `[${TOOLTIP_ATTRIBUTE}]:not([${TOOLTIP_ATTRIBUTE}=""])`

/** How long the pointer rests on an element, or the keyboard's focus stays on it, before its tooltip shows. */
const SHOW_AFTER_MS = 500
/** Moving to another element this soon after a tooltip closed shows the next one at once. */
const STAYS_WARM_FOR_MS = 300
/** Space between an element and its tooltip, which its arrow reaches into. */
const GAP_PX = 8
/** Space between a tooltip and the window's edges. */
const EDGE_PX = 8
/** Taller than this (a picture, a card), an element has its tooltip by the pointer rather than under it. */
const NEAR_POINTER_ABOVE_PX = 48
/** Space between the pointer and a tooltip under it, past the arrow cursor. */
const POINTER_GAP_PX = 24
/** How far the arrow stays from the tooltip's ends, so it never sits on a rounded corner. */
const ARROW_INSET_PX = 12
/** Where the arrow points on an element wider than its tooltip, which starts at the element's left edge: near the
 * start of its text. */
const ARROW_FROM_START_PX = 16
/** How often a shown tooltip checks that its element is still there and still says the same. */
const RECHECK_MS = 200

/** Up to 28 rem wide (a long title, a path), its lines kept: a picture's hover text gives its title and details a line
 * each. `tooltip` draws its arrow (index.css). */
const BOX_CLASSES = classes(
  "tooltip pointer-events-none fixed z-[1100] max-w-md whitespace-pre-line wrap-break-word",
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

/** Where a tooltip goes, which side of what it names, and where along it its arrow points. */
export interface TooltipPlace extends Point {
  side: "below" | "above"
  /** From the tooltip's left edge. */
  arrowX: number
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
 * edges either way, its arrow still pointing at the element's middle, the start of a wide one's text, or the pointer.
 */
export function placeTooltip({ around, box, window, pointer }: Placement): TooltipPlace {
  const nearPointer = pointer !== undefined && around.height > NEAR_POINTER_ABOVE_PX
  const fitsBelow = (top: number) => top + box.height + EDGE_PX <= window.height
  let x: number
  let below: number
  let above: number
  let pointsAt: number
  if (nearPointer) {
    below = pointer.y + POINTER_GAP_PX
    above = pointer.y - GAP_PX - box.height
    x = pointer.x - box.width / 2
    pointsAt = pointer.x
  } else {
    below = around.top + around.height + GAP_PX
    above = around.top - GAP_PX - box.height
    const wide = around.width > box.width
    x = wide ? around.left : around.left + around.width / 2 - box.width / 2
    pointsAt = wide ? around.left + ARROW_FROM_START_PX : around.left + around.width / 2
  }
  const side = fitsBelow(below) ? "below" : "above"
  const left = Math.min(Math.max(x, EDGE_PX), window.width - box.width - EDGE_PX)
  const arrowX =
    box.width < 2 * ARROW_INSET_PX
      ? box.width / 2
      : Math.min(Math.max(pointsAt - left, ARROW_INSET_PX), box.width - ARROW_INSET_PX)
  return { x: left, y: Math.max(side === "below" ? below : above, EDGE_PX), side, arrowX }
}

/** A tooltip's text, its first line in medium weight when details follow (a picture's title, then its details in a
 * softer color), and its shortcut's keys as key caps after the first line: "Ctrl+V Anywhere" as Ctrl, V, then
 * "Anywhere". */
function fillTooltip(box: HTMLElement, text: string, keys: string) {
  const [first, ...details] = text.split("\n")
  const head = document.createElement("div")
  head.className = classes("flex items-center gap-2", details.length > 0 && "font-medium")
  const title = document.createElement("span")
  title.className = "min-w-0"
  title.textContent = first
  head.append(title)
  if (keys) {
    const [combination, ...words] = keys.split(" ")
    const caps = document.createElement("span")
    caps.className = "flex shrink-0 items-center gap-0.5 font-normal"
    for (const key of combination.split("+")) {
      const cap = document.createElement("kbd")
      cap.className = "rounded bg-tooltip-key px-1.5 font-sans text-[11px] leading-4"
      cap.textContent = key
      caps.append(cap)
    }
    if (words.length > 0) {
      const rest = document.createElement("span")
      rest.className = "ml-1 text-on-tooltip-secondary"
      rest.textContent = words.join(" ")
      caps.append(rest)
    }
    head.append(caps)
  }
  box.append(head)
  if (details.length > 0) {
    const more = document.createElement("div")
    more.className = "mt-0.5 text-on-tooltip-secondary"
    more.textContent = details.join("\n")
    box.append(more)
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

/** What an element's tooltip says, with its keys. */
function saysNow(element: HTMLElement): string {
  return `${element.getAttribute(TOOLTIP_ATTRIBUTE) ?? ""}\u0000${element.getAttribute(KEYS_ATTRIBUTE) ?? ""}`
}

/** The element whose tooltip an event concerns: the nearest with a hover text, from the event's target up. */
function withTooltip(target: EventTarget | null): HTMLElement | null {
  return target instanceof Element ? target.closest<HTMLElement>(WITH_TOOLTIP) : null
}

let showElementNow: ((element: HTMLElement) => void) | null = null

/** Immediately shows `element`'s tooltip, e.g. when a click arms a two-step confirm icon whose label just changed. */
export function showTooltipNow(element: HTMLElement | null) {
  const target = withTooltip(element)
  if (target) showElementNow?.(target)
}

/** Starts showing tooltips. Called once, before the first render. */
export function trackTooltips() {
  /** The element the pointer is on, or the keyboard's focus is on, whose tooltip shows or is about to. */
  let current: HTMLElement | null = null
  /** Whether `current` came from the keyboard's focus rather than the pointer. */
  let fromFocus = false
  let pointer: Point = { x: 0, y: 0 }
  let box: HTMLDivElement | null = null
  /** What the shown tooltip says, its keys included, to see whether its element now says something else. */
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
    const keys = element.getAttribute(KEYS_ATTRIBUTE) ?? ""
    // A shortcut is something the element doesn't show, so its tooltip shows even when its text fits.
    if (!text || (!keys && showsInFull(element, text))) return
    box = document.createElement("div")
    box.className = BOX_CLASSES
    box.setAttribute("aria-hidden", "true")
    box.style.left = "0px"
    box.style.top = "0px"
    box.style.visibility = "hidden"
    fillTooltip(box, text, keys)
    document.body.append(box)
    shownText = saysNow(element)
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
    box.style.setProperty("--tooltip-arrow-x", `${place.arrowX}px`)
    box.dataset.side = place.side
    box.style.visibility = "visible"
    recheck = setInterval(() => {
      if (!element.isConnected || saysNow(element) !== shownText) show()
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
  showElementNow = (element) => {
    current = element
    fromFocus = false
    show()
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
