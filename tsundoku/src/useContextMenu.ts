import { useRef, useState, type KeyboardEvent, type MouseEvent, type RefObject } from "react"
import type { MenuClose, MenuPlace } from "./components/ContextMenu"
import { keepsPageMenu } from "./shortcuts"

/**
 * A right-click menu's place while it's open, and what opens and closes it: a right-click opens it at the pointer, the
 * menu key or Shift+F10 at the corner of what has the focus. A choice or Escape gives the focus back to what had it
 * when the keyboard opened it, else to `focusBack`; a click elsewhere leaves it there.
 */
export function useContextMenu(focusBack?: RefObject<HTMLElement | null>) {
  const [at, setAt] = useState<MenuPlace | null>(null)
  const opener = useRef<HTMLElement | null>(null)
  const onContextMenu = (event: MouseEvent<HTMLElement>) => {
    if (keepsPageMenu(event.target, window.getSelection()?.toString() ?? "")) return
    event.preventDefault()
    event.stopPropagation()
    opener.current = null
    setAt({ x: event.clientX, y: event.clientY })
  }
  /** Opens it when the key is the menu's, and says whether it did. */
  const openFromKey = (event: KeyboardEvent<HTMLElement>): boolean => {
    if (event.key !== "ContextMenu" && !(event.shiftKey && event.key === "F10")) return false
    event.preventDefault()
    const target = event.target instanceof HTMLElement ? event.target : event.currentTarget
    opener.current = target
    const box = target.getBoundingClientRect()
    setAt({ x: box.left + 8, y: box.top + 8 })
    return true
  }
  const close = (why: MenuClose) => {
    setAt(null)
    if (why !== "elsewhere") (opener.current ?? focusBack?.current)?.focus()
  }
  return { at, onContextMenu, openFromKey, close }
}
