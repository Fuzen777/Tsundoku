import { describe, expect, it } from "vitest"
import {
  focusedItemId,
  isDeleteKey,
  isRenameKey,
  isTextEntry,
  itemToRename,
  keepsPageMenu,
  shortcutFor,
  SHORTCUT_VIEWS,
  type KeyPress,
  viewKeys,
} from "./shortcuts"

function press(key: string, code: string, modifiers: Partial<KeyPress> = {}): KeyPress {
  return { key, code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...modifiers }
}

describe("the window's shortcuts", () => {
  it("opens the sidebar's views with Ctrl and a digit, in its order, Settings last", () => {
    expect(SHORTCUT_VIEWS).toEqual(["queue", "pending", "torrents", "watched", "history", "presets", "rules", "settings"])
    expect(shortcutFor(press("1", "Digit1", { ctrlKey: true }))).toEqual({ kind: "view", view: "queue" })
    expect(shortcutFor(press("3", "Digit3", { ctrlKey: true }))).toEqual({ kind: "view", view: "torrents" })
    expect(shortcutFor(press("4", "Digit4", { ctrlKey: true }))).toEqual({ kind: "view", view: "watched" })
    expect(shortcutFor(press("8", "Numpad8", { ctrlKey: true }))).toEqual({ kind: "view", view: "settings" })
    expect(shortcutFor(press("9", "Digit9", { ctrlKey: true }))).toBeNull()
    expect(viewKeys("pending")).toBe("Ctrl+2")
  })

  it("goes by a digit key's place, so an AZERTY keyboard's Ctrl+1 works", () => {
    expect(shortcutFor(press("&", "Digit1", { ctrlKey: true }))).toEqual({ kind: "view", view: "queue" })
    expect(shortcutFor(press("é", "Digit2", { ctrlKey: true }))).toEqual({ kind: "view", view: "pending" })
  })

  it("opens the field to type a link with Ctrl+L, by the letter typed", () => {
    expect(shortcutFor(press("l", "KeyL", { ctrlKey: true }))).toEqual({ kind: "typeLink" })
    expect(shortcutFor(press("L", "KeyL", { ctrlKey: true }))).toEqual({ kind: "typeLink" })
    expect(shortcutFor(press("l", "KeyL"))).toBeNull()
  })

  it("leaves any other modifier alone, such as the clipboard shortcuts' Ctrl+Alt and AltGr", () => {
    expect(shortcutFor(press("l", "KeyL", { ctrlKey: true, altKey: true }))).toBeNull()
    expect(shortcutFor(press("1", "Digit1", { ctrlKey: true, shiftKey: true }))).toBeNull()
    expect(shortcutFor(press("1", "Digit1", { ctrlKey: true, metaKey: true }))).toBeNull()
  })

  it("takes Delete only on its own", () => {
    expect(isDeleteKey(press("Delete", "Delete"))).toBe(true)
    expect(isDeleteKey(press("Delete", "Delete", { shiftKey: true }))).toBe(false)
    expect(isDeleteKey(press("Backspace", "Backspace"))).toBe(false)
  })
})

describe("F2", () => {
  it("is taken only on its own", () => {
    expect(isRenameKey(press("F2", "F2"))).toBe(true)
    expect(isRenameKey(press("F2", "F2", { ctrlKey: true }))).toBe(false)
    expect(isRenameKey(press("F3", "F3"))).toBe(false)
  })

  it("renames the item whose details are open, else the focused one, else the only one ticked", () => {
    expect(itemToRename(1, 2, [3])).toBe(1)
    expect(itemToRename(null, 2, [3, 4])).toBe(2)
    expect(itemToRename(null, null, [3])).toBe(3)
    expect(itemToRename(null, null, [3, 4])).toBeNull()
    expect(itemToRename(null, null, [])).toBeNull()
  })

  it("finds the item holding the focus by its row's or picture's ID", () => {
    const within = (attributes: Record<string, string>, type?: string) => ({
      type,
      closest: () => ({ getAttribute: (name: string) => attributes[name] ?? null }),
    })
    expect(focusedItemId(within({ "data-tile": "7" }))).toBe(7)
    expect(focusedItemId(within({ "data-select-key": "8" }, "button"))).toBe(8)
    expect(focusedItemId(within({ "data-item": "9" }))).toBe(9)
    // A tick box keeps the focus once clicked, and a picker's rows have keys that aren't IDs.
    expect(focusedItemId(within({ "data-select-key": "8" }, "checkbox"))).toBeNull()
    expect(focusedItemId(within({ "data-select-key": "youtube:abc" }))).toBeNull()
    expect(focusedItemId({ closest: () => null })).toBeNull()
    expect(focusedItemId(null)).toBeNull()
  })
})

describe("text entry", () => {
  it("is a text field, a select or anything editable", () => {
    expect(isTextEntry({ tagName: "INPUT", type: "text" })).toBe(true)
    expect(isTextEntry({ tagName: "INPUT", type: "search" })).toBe(true)
    expect(isTextEntry({ tagName: "TEXTAREA" })).toBe(true)
    expect(isTextEntry({ tagName: "SELECT" })).toBe(true)
    expect(isTextEntry({ tagName: "DIV", isContentEditable: true })).toBe(true)
  })

  it("isn't a checkbox, a button or the page", () => {
    expect(isTextEntry({ tagName: "INPUT", type: "checkbox" })).toBe(false)
    expect(isTextEntry({ tagName: "BUTTON", type: "button" })).toBe(false)
    expect(isTextEntry({ tagName: "BODY", isContentEditable: false })).toBe(false)
    expect(isTextEntry(null)).toBe(false)
  })

  it("keeps the right-click menu only in text fields and over selected text", () => {
    expect(keepsPageMenu({ tagName: "INPUT", type: "text" }, "")).toBe(true)
    expect(keepsPageMenu({ tagName: "TEXTAREA" }, "")).toBe(true)
    expect(keepsPageMenu({ tagName: "DIV" }, "Some title")).toBe(true)
    expect(keepsPageMenu({ tagName: "DIV" }, "")).toBe(false)
    expect(keepsPageMenu({ tagName: "DIV" }, "  ")).toBe(false)
    expect(keepsPageMenu({ tagName: "SELECT" }, "")).toBe(false)
    expect(keepsPageMenu({ tagName: "BUTTON", type: "button" }, "")).toBe(false)
    expect(keepsPageMenu(null, "")).toBe(false)
  })
})
