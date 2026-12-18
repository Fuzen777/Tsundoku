import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from "react"
import { createPortal } from "react-dom"
import { ChevronRight, type LucideIcon } from "lucide-react"
import { menuConfirmTarget, stepTwoStepConfirm, TWO_STEP_CONFIRM_MS } from "../twoStepConfirm"
import type { MenuItem } from "./Menu"
import { classes, DANGER_ARMED_CLASSES } from "./styles"

/** The room a menu keeps from the window's edges, in pixels. */
const EDGE = 8
/** How long the pointer may cross other items on its way into an open submenu before it closes, in milliseconds. */
const SUBMENU_CLOSE_DELAY_MS = 300
/** The panel's padding and border above its first item, in pixels: a submenu goes up by as much, so its first item is
 * level with the one that opened it. */
const PANEL_INSET_PX = 5

/** The room between a button and the menu it opens, in pixels. */
const BUTTON_GAP_PX = 4

/** Why a menu closed: a choice or Escape gives the focus back to what opened it; a click elsewhere leaves it there. */
export type MenuClose = "chosen" | "escape" | "elsewhere"

/** Where a right-click menu opens: the pointer, or for the keyboard, the corner of what opened it. */
export type MenuPlace = { x: number; y: number }

/** An item of a right-click menu that opens more beside it (Copy), when the pointer rests on it, it's clicked, or the
 * right arrow key or Enter is pressed on it. */
export interface Submenu {
  label: string
  icon?: LucideIcon
  items: readonly ContextMenuItem[]
}

/** An action of a right-click menu, or a submenu of them. */
export type ContextMenuItem = MenuItem | Submenu

function isSubmenu(item: ContextMenuItem): item is Submenu {
  return "items" in item
}

type ContextMenuProps = {
  /** What the menu is for, for screen readers. */
  label: string
  items: readonly ContextMenuItem[]
  onClose: (why: MenuClose) => void
} & (
  | { at: MenuPlace; under?: never }
  /** A button's box (`MenuButton`): the menu opens under it, right-aligned to it, or over it without room below. */
  | { under: DOMRect; at?: never }
)

/**
 * A right-click menu: the actions of what was clicked, opened where the pointer is and kept inside the window. Its
 * first action has the focus; the arrow keys, Home and End move through them, Enter picks one, and Escape, Tab, a click
 * elsewhere, scrolling or resizing the window closes it. A submenu opens on its right, or its left when there's no
 * room; the left arrow key or Escape closes it again. It looks like Menu's panel.
 */
export function ContextMenu({ label, items, at, under, onClose }: ContextMenuProps) {
  const menus = useRef<HTMLDivElement>(null)
  // The same while it stays open, so the panel isn't placed and focused again each time its owner draws itself anew.
  const anchor = useMemo<Anchor>(() => (under ? { under } : { point: at }), [at, under])

  // Kept in a ref, so a new onClose from each render doesn't add the listeners again.
  const close = useRef(onClose)
  useLayoutEffect(() => {
    close.current = onClose
  })
  useEffect(() => {
    const outside = (event: Event) => !menus.current?.contains(event.target as Node)
    const closeOnOutsideClick = (event: MouseEvent) => {
      if (outside(event)) close.current("elsewhere")
    }
    const closeAway = () => close.current("elsewhere")
    const closeOnScroll = (event: Event) => {
      if (outside(event)) close.current("elsewhere")
    }
    document.addEventListener("mousedown", closeOnOutsideClick)
    document.addEventListener("scroll", closeOnScroll, true)
    window.addEventListener("resize", closeAway)
    window.addEventListener("blur", closeAway)
    return () => {
      document.removeEventListener("mousedown", closeOnOutsideClick)
      document.removeEventListener("scroll", closeOnScroll, true)
      window.removeEventListener("resize", closeAway)
      window.removeEventListener("blur", closeAway)
    }
  }, [])

  return createPortal(
    // A right-click on the menu itself opens nothing more, and neither it nor a key pressed in it reaches what holds
    // the menu (a torrent's row, which has a right-click menu and keys of its own), since a portal's events still go
    // up through its owners.
    <div
      ref={menus}
      className="contents"
      onContextMenu={(event) => {
        event.preventDefault()
        event.stopPropagation()
      }}
      onKeyDown={(event) => event.stopPropagation()}
    >
      <MenuPanel label={label} items={items} anchor={anchor} focusFirst onClose={onClose} />
    </div>,
    document.body,
  )
}

/** What a panel opens by: the menu's point, the button it opens under, or for a submenu, the item that opened it. */
type Anchor = { point: MenuPlace } | { under: DOMRect } | { beside: DOMRect }

/** Where a panel of this size goes: at its point; under its button, right-aligned to it, unless there's room only
 * over it; or beside its item, on the right unless there's no room there. Kept inside the window either way. */
function placed(anchor: Anchor, width: number, height: number): MenuPlace {
  let x: number
  let y: number
  if ("point" in anchor) {
    ;({ x, y } = anchor.point)
  } else if ("under" in anchor) {
    const { right, top, bottom } = anchor.under
    x = right - width
    const below = bottom + BUTTON_GAP_PX
    y = below + height <= window.innerHeight - EDGE || top - EDGE < height ? below : top - BUTTON_GAP_PX - height
  } else {
    const { left, right, top } = anchor.beside
    x = right + width <= window.innerWidth - EDGE ? right : left - width
    y = top - PANEL_INSET_PX
  }
  return {
    x: Math.max(EDGE, Math.min(x, window.innerWidth - width - EDGE)),
    y: Math.max(EDGE, Math.min(y, window.innerHeight - height - EDGE)),
  }
}

interface MenuPanelProps {
  label: string
  items: readonly ContextMenuItem[]
  anchor: Anchor
  /** Whether its first item takes the focus once it's placed: the menu's always, a submenu's when the keyboard opened
   * it. */
  focusFirst: boolean
  onClose: (why: MenuClose) => void
  /** A submenu's: closes it, the focus back on its item. */
  onBack?: () => void
  /** A submenu's: the pointer reached it, so it stays open. */
  onPointerIn?: () => void
}

/** One panel of a right-click menu, with the submenu open beside it, if any. */
function MenuPanel({ label, items, anchor, focusFirst, onClose, onBack, onPointerIn }: MenuPanelProps) {
  const panel = useRef<HTMLDivElement>(null)
  const [place, setPlace] = useState<MenuPlace | null>(null)
  const [open, setOpen] = useState<{ index: number; anchor: Anchor; focus: boolean } | null>(null)
  const [armedKey, setArmedKey] = useState<string | null>(null)
  const closing = useRef<number | undefined>(undefined)

  const armedIndex = useMemo(() => {
    if (armedKey === null) return null
    const found = items.findIndex((item, index) => !isSubmenu(item) && menuConfirmTarget(index, item) === armedKey)
    return found >= 0 ? found : null
  }, [armedKey, items])
  if (armedKey !== null && armedIndex === null) setArmedKey(null)

  // Placed before it's painted, then its first action focused.
  useLayoutEffect(() => {
    const element = panel.current
    if (!element) return
    const { width, height } = element.getBoundingClientRect()
    setPlace(placed(anchor, width, height))
    if (focusFirst) element.querySelector<HTMLElement>('[role="menuitem"]')?.focus()
  }, [anchor, focusFirst])
  // Keep a menu inside the window if an armed confirmation label widens it.
  useLayoutEffect(() => {
    if (armedIndex === null) return
    const element = panel.current
    if (!element) return
    const { width, height } = element.getBoundingClientRect()
    setPlace((current) =>
      current
        ? {
            x: Math.max(EDGE, Math.min(current.x, window.innerWidth - width - EDGE)),
            y: Math.max(EDGE, Math.min(current.y, window.innerHeight - height - EDGE)),
          }
        : current,
    )
  }, [armedIndex])
  useEffect(() => {
    if (armedIndex === null || armedKey === null) return
    const timer = window.setTimeout(() => setArmedKey(null), TWO_STEP_CONFIRM_MS)
    return () => window.clearTimeout(timer)
  }, [armedIndex, armedKey])
  useEffect(() => () => window.clearTimeout(closing.current), [])

  const itemAt = (index: number) => panel.current?.querySelectorAll<HTMLElement>('[role="menuitem"]')[index]
  const openSubmenu = (index: number, focus: boolean) => {
    window.clearTimeout(closing.current)
    const item = itemAt(index)
    if (!item) return
    // Already open beside it, it stays as it is, unless the keyboard asks to go into it.
    setOpen((before) =>
      before?.index === index && (before.focus || !focus)
        ? before
        : { index, anchor: { beside: item.getBoundingClientRect() }, focus },
    )
  }
  const closeSubmenuSoon = () => {
    window.clearTimeout(closing.current)
    closing.current = window.setTimeout(() => setOpen(null), SUBMENU_CLOSE_DELAY_MS)
  }

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const actions = [...(panel.current?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])]
    const current = actions.indexOf(document.activeElement as HTMLElement)
    const focus = (index: number) => actions.at(index % actions.length)?.focus()
    const item = items[current]
    switch (event.key) {
      case "Escape":
        if (onBack) onBack()
        else onClose("escape")
        break
      case "ArrowLeft":
        if (!onBack) return
        onBack()
        break
      case "ArrowRight":
      case "Enter":
      case " ":
        if (!item || !isSubmenu(item)) return
        setArmedKey(null)
        openSubmenu(current, true)
        break
      case "Tab":
        onClose("elsewhere")
        break
      case "ArrowDown":
        setArmedKey(null)
        focus(current + 1)
        break
      case "ArrowUp":
        setArmedKey(null)
        focus(current < 0 ? -1 : current - 1)
        break
      case "Home":
        setArmedKey(null)
        focus(0)
        break
      case "End":
        setArmedKey(null)
        focus(-1)
        break
      default:
        return
    }
    event.preventDefault()
    event.stopPropagation()
  }

  const submenu = open && items[open.index]
  return (
    <>
      <div
        ref={panel}
        role="menu"
        aria-label={label}
        onKeyDown={onKeyDown}
        onMouseDown={(event) => {
          if (armedIndex !== null && !itemAt(armedIndex)?.contains(event.target as Node)) setArmedKey(null)
        }}
        onMouseEnter={onPointerIn}
        style={{ left: place?.x ?? 0, top: place?.y ?? 0 }}
        className={classes(
          "fixed z-50 flex max-h-[calc(100vh-16px)] w-max max-w-[calc(100vw-16px)] min-w-44 flex-col overflow-y-auto rounded-md border border-line-strong bg-bg p-1 shadow-lg",
          // Unseen until placed, yet focusable (`invisible` isn't), so its first item takes the focus at once.
          !place && "opacity-0",
        )}
      >
        {items.flatMap((item, index) => {
          const { label: itemLabel, icon: Icon } = item
          const opens = isSubmenu(item)
          const previous = index > 0 ? items[index - 1] : undefined
          const previousGroup = previous && !isSubmenu(previous) ? previous.group : undefined
          const heading =
            !opens && item.group !== undefined && item.group !== previousGroup ? (
              <p
                key={`group-${index}`}
                role="presentation"
                className={classes(
                  "px-3 pb-1 text-xs font-medium text-fg-muted",
                  index > 0 ? "mt-1 border-t border-line pt-2.5" : "pt-1.5",
                )}
              >
                {item.group}
              </p>
            ) : !opens && ((item.group === undefined && previousGroup !== undefined) || (item.separatorBefore && index > 0)) ? (
              <div key={`divider-${index}`} role="separator" className="my-1 border-t border-line" />
            ) : null
          const isDisabled = !opens && Boolean(item.disabled)
          const isArmed = !opens && !isDisabled && armedIndex === index
          const shownLabel = isArmed && !opens && item.confirmLabel ? item.confirmLabel : itemLabel
          return [
            heading,
            <button
              // Two items can share a label (two rules with one name), so their place tells them apart.
              key={index}
              type="button"
              role="menuitem"
              tabIndex={-1}
              aria-disabled={isDisabled || undefined}
              aria-haspopup={opens ? "menu" : undefined}
              aria-expanded={opens ? open?.index === index : undefined}
              data-tooltip={!opens ? item.tooltip : undefined}
              onMouseEnter={() => (opens ? openSubmenu(index, false) : open && closeSubmenuSoon())}
              onClick={() => {
                if (isDisabled) return
                if (opens) {
                  setArmedKey(null)
                  openSubmenu(index, false)
                } else if (item.confirmLabel) {
                  const { next, confirmed } = stepTwoStepConfirm(armedKey, menuConfirmTarget(index, item), true)
                  setArmedKey(next)
                  if (confirmed) {
                    onClose("chosen")
                    item.onSelect()
                  }
                } else {
                  setArmedKey(null)
                  onClose("chosen")
                  item.onSelect()
                }
              }}
              className={classes(
                "flex items-center gap-2 rounded px-3 py-1.5 text-left transition-colors focus-visible:outline-2 focus-visible:outline-accent",
                isDisabled
                  ? "cursor-default text-fg-muted opacity-50"
                  : isArmed
                    ? `${DANGER_ARMED_CLASSES} focus-visible:bg-danger/25`
                    : "hover:bg-input focus-visible:bg-input",
                !isDisabled && !isArmed && (!opens && item.danger ? "text-danger" : "text-fg"),
                opens && open?.index === index && "bg-input",
              )}
            >
              {Icon && <Icon size={14} className="shrink-0" />}
              <span className="flex-1">{shownLabel}</span>
              {opens && <ChevronRight size={14} className="-mr-1 shrink-0 text-fg-muted" />}
            </button>,
          ]
        })}
      </div>
      {submenu && isSubmenu(submenu) && (
        <MenuPanel
          label={submenu.label}
          items={submenu.items}
          anchor={open.anchor}
          focusFirst={open.focus}
          onClose={onClose}
          onBack={() => {
            const index = open.index
            setOpen(null)
            itemAt(index)?.focus()
          }}
          onPointerIn={() => window.clearTimeout(closing.current)}
        />
      )}
    </>
  )
}
