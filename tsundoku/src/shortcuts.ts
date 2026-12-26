import { useEffect, useEffectEvent } from "react"
import { mainNavItems, settingsNavItem, type ViewId } from "./navigation"
import { strings } from "./strings"

/**
 * The window's keyboard shortcuts: Ctrl+V anywhere outside a text field adds what was copied, Ctrl+L opens the add
 * bar's field to type a link, Ctrl+1 to Ctrl+8 open the views in the tabs' order, Delete removes the links ticked in
 * Pending, and F2 renames an item. Each
 * needs Ctrl alone or no modifier, so none is one of the clipboard shortcuts Settings offers (Ctrl+Alt+V and the
 * like), which Windows takes before the window sees them anyway.
 */

/** The views Ctrl+1, Ctrl+2… open: the sidebar's, in its order, Settings last. */
export const SHORTCUT_VIEWS: readonly ViewId[] = [...mainNavItems.map((item) => item.id), settingsNavItem.id]

/** The keys that open a view ("Ctrl+1"), for its hover text. */
export function viewKeys(view: ViewId): string {
  return strings.shortcuts.view(SHORTCUT_VIEWS.indexOf(view) + 1)
}

export type Shortcut = { kind: "typeLink" } | { kind: "view"; view: ViewId }

/** What a key press holds, as a KeyboardEvent has it. */
export interface KeyPress {
  key: string
  code: string
  ctrlKey: boolean
  altKey: boolean
  shiftKey: boolean
  metaKey: boolean
}

/**
 * The shortcut a key press is, if any: Ctrl alone with L, or with a digit for a view. Digits go by the key's place,
 * since on an AZERTY keyboard Ctrl+1 is the key that types "&"; L goes by the letter typed.
 */
export function shortcutFor(press: KeyPress): Shortcut | null {
  if (!press.ctrlKey || press.altKey || press.shiftKey || press.metaKey) return null
  if (press.key.toLowerCase() === "l") return { kind: "typeLink" }
  const digit = /^(?:Digit|Numpad)([1-9])$/.exec(press.code)
  const view = digit ? SHORTCUT_VIEWS[Number(digit[1]) - 1] : undefined
  return view ? { kind: "view", view } : null
}

/** Whether a key press is Delete on its own. */
export function isDeleteKey(press: KeyPress): boolean {
  return press.key === "Delete" && !press.ctrlKey && !press.altKey && !press.shiftKey && !press.metaKey
}

/** Whether a key press is F2 on its own. */
export function isRenameKey(press: KeyPress): boolean {
  return press.key === "F2" && !press.ctrlKey && !press.altKey && !press.shiftKey && !press.metaKey
}

/** Inputs that take no typing, where Ctrl+V and Delete stay the window's. */
const NON_TEXT_INPUTS = new Set(["checkbox", "radio", "button", "submit", "reset", "range", "color", "file", "image"])

/**
 * Whether the focused element takes typing (a text field, a select, anything editable), where Ctrl+V and Delete keep
 * their usual meaning. Looks only at the fields it needs, so tests can pass a stand-in.
 */
export function isTextEntry(focused: unknown): boolean {
  if (typeof focused !== "object" || focused === null) return false
  const { tagName, type, isContentEditable } = focused as { tagName?: string; type?: string; isContentEditable?: boolean }
  if (isContentEditable) return true
  switch (tagName) {
    case "TEXTAREA":
    case "SELECT":
      return true
    case "INPUT":
      return !NON_TEXT_INPUTS.has((type ?? "text").toLowerCase())
    default:
      return false
  }
}

/**
 * Calls `onPaste` with the text pasted outside a text field (Ctrl+V, or Shift+Insert), to add as the add bar's Paste
 * Link adds what was copied. Chromium fires `paste` at the focused element, or the page, even when nothing there is
 * editable, and the event carries the text without asking for clipboard access.
 */
export function useWindowPaste(onPaste: (text: string) => void, enabled: boolean) {
  const pasted = useEffectEvent((event: ClipboardEvent) => {
    if (event.defaultPrevented || isTextEntry(document.activeElement)) return
    const text = event.clipboardData?.getData("text/plain").trim()
    if (!text) return
    event.preventDefault()
    onPaste(text)
  })
  useEffect(() => {
    if (!enabled) return
    document.addEventListener("paste", pasted)
    return () => document.removeEventListener("paste", pasted)
  }, [enabled])
}

interface ShortcutActions {
  typeLink: () => void
  navigate: (view: ViewId) => void
}

/** Ctrl+L and Ctrl+1 to Ctrl+8, wherever the focus is. The WebView does nothing of its own with them. */
export function useAppShortcuts(actions: ShortcutActions, enabled: boolean) {
  const pressed = useEffectEvent((event: KeyboardEvent) => {
    if (event.defaultPrevented) return
    const shortcut = shortcutFor(event)
    if (!shortcut) return
    event.preventDefault()
    if (shortcut.kind === "typeLink") actions.typeLink()
    else actions.navigate(shortcut.view)
  })
  useEffect(() => {
    if (!enabled) return
    window.addEventListener("keydown", pressed)
    return () => window.removeEventListener("keydown", pressed)
  }, [enabled])
}

/** Delete outside a text field, while `onDelete` is given. */
export function useDeleteKey(onDelete: (() => void) | null) {
  const enabled = onDelete !== null
  const pressed = useEffectEvent((event: KeyboardEvent) => {
    if (event.defaultPrevented || !isDeleteKey(event) || isTextEntry(document.activeElement)) return
    event.preventDefault()
    onDelete?.()
  })
  useEffect(() => {
    if (!enabled) return
    window.addEventListener("keydown", pressed)
    return () => window.removeEventListener("keydown", pressed)
  }, [enabled])
}

/** The attributes that carry an item's ID: a picture's, a row's that can be ticked, and a Downloads row's. */
const ITEM_ID_ATTRIBUTES = ["data-tile", "data-select-key", "data-item"] as const

/**
 * The ID of the item holding the focus (a row or a picture, or a button in it), if any. A tick box doesn't count: it
 * keeps the focus once clicked, and what's ticked is a choice of its own. Looks only at what it needs, so tests can
 * pass a stand-in.
 */
export function focusedItemId(focused: unknown): number | null {
  const element = focused as Partial<Pick<HTMLInputElement, "closest" | "type">> | null
  if (!element?.closest || element.type === "checkbox") return null
  const item = element.closest(ITEM_ID_ATTRIBUTES.map((name) => `[${name}]`).join(", "))
  const value = item && ITEM_ID_ATTRIBUTES.map((name) => item.getAttribute(name)).find((id) => id !== null)
  return value && /^\d+$/.test(value) ? Number(value) : null
}

/** The item F2 renames: the one whose details are open, else the one with the focus, else the only one ticked. */
export function itemToRename(open: number | null, focused: number | null, ticked: readonly number[]): number | null {
  return open ?? focused ?? (ticked.length === 1 ? (ticked[0] ?? null) : null)
}

/**
 * F2 outside a text field, a dialog and a menu: calls `rename` with the item it names (`itemToRename`), from the
 * details open in the view and the items ticked there. `rename` leaves alone an item that can't be renamed.
 */
export function useRenameKey(open: number | null, ticked: readonly number[], rename: (id: number) => void) {
  const pressed = useEffectEvent((event: KeyboardEvent) => {
    if (event.defaultPrevented || !isRenameKey(event) || isTextEntry(document.activeElement)) return
    // A picker over the whole window stays in the page, hidden, while another view is open.
    if (document.querySelector('[role="dialog"]:not([hidden]), [role="menu"]')) return
    const id = itemToRename(open, focusedItemId(document.activeElement), ticked)
    if (id === null) return
    event.preventDefault()
    rename(id)
  })
  useEffect(() => {
    window.addEventListener("keydown", pressed)
    return () => window.removeEventListener("keydown", pressed)
  }, [])
}

/**
 * Whether a right-click keeps the WebView's own menu: in a text field, where it offers Cut, Copy and Paste, or over
 * selected text, where it offers Copy. Anywhere else its Back, Reload, Save As and Print would act on the app's page
 * as if it were a website, so the click opens nothing.
 */
export function keepsPageMenu(clicked: unknown, selectedText: string): boolean {
  if (selectedText.trim() !== "") return true
  return isTextEntry(clicked) && (clicked as { tagName?: string }).tagName !== "SELECT"
}

/** Turns off the WebView's right-click menu outside text fields and selected text, for the whole window. */
export function limitPageMenu() {
  document.addEventListener("contextmenu", (event) => {
    if (!keepsPageMenu(event.target, window.getSelection()?.toString() ?? "")) event.preventDefault()
  })
}
