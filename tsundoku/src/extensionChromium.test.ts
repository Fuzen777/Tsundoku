import { beforeEach, describe, expect, it, vi } from "vitest"
import source from "../browser-extension/chromium.js?raw"

type Listener = (...args: unknown[]) => unknown

const event = () => {
  const listeners: Listener[] = []
  return {
    listeners,
    addListener: vi.fn((listener: Listener) => void listeners.push(listener)),
  }
}

/** Runs the script as the browser would, in a place of its own, and answers the `browser` left there. */
function load(place: Record<string, unknown>, page?: EventTarget) {
  const run = new Function("globalThis", "document", source) as Listener
  run(place, page)
  return place.browser as Record<string, Record<string, Listener>> & {
    runtime: { onMessage: { addListener: (listener: Listener) => void }; sendMessage: Listener }
    storage: { onChanged: { addListener: (listener: Listener) => void } }
    webRequest: Record<string, { addListener: Listener }>
  }
}

const chromium = () => ({
  runtime: { id: "abc" as string | undefined, onMessage: event(), sendMessage: vi.fn(async () => "answer") },
  storage: { onChanged: event(), local: { get: vi.fn() } },
  action: { setBadgeBackgroundColor: vi.fn(), setBadgeTextColor: vi.fn(), setBadgeText: vi.fn() },
  webRequest: {
    onSendHeaders: event(),
    onHeadersReceived: event(),
    onCompleted: event(),
    onErrorOccurred: event(),
  },
})

describe("the extension in a Chromium-based browser", () => {
  let chrome: ReturnType<typeof chromium>
  const background = () => load({ chrome, location: { protocol: "chrome-extension:" } })

  beforeEach(() => {
    chrome = chromium()
  })

  it("leaves Firefox as it is, and a page that isn't in a browser's extension", () => {
    const firefox = { runtime: { getBrowserInfo: () => null } }
    expect(load({ chrome, browser: firefox })).toBe(firefox)
    expect(load({})).toBeUndefined()
  })

  it("answers a message with what the listener's promise gives", async () => {
    const browser = background()
    browser.runtime.onMessage.addListener((message) => (message === "asked" ? Promise.resolve("told") : undefined))
    const [listener] = chrome.runtime.onMessage.listeners
    const answer = vi.fn()
    expect(listener("asked", {}, answer)).toBe(true)
    await Promise.resolve()
    expect(answer).toHaveBeenCalledWith("told")
    expect(listener("else", {}, answer)).toBeUndefined()
    expect(answer).toHaveBeenCalledTimes(1)
  })

  it("asks for the headers Chromium leaves out, and never to hold a request", () => {
    const browser = background()
    const listener = () => null
    const filter = { urls: ["<all_urls>"] }
    browser.webRequest.onHeadersReceived.addListener(listener, filter, ["blocking", "responseHeaders"])
    expect(chrome.webRequest.onHeadersReceived.addListener).toHaveBeenCalledWith(listener, filter, [
      "responseHeaders",
      "extraHeaders",
    ])
    browser.webRequest.onCompleted.addListener(listener, filter)
    expect(chrome.webRequest.onCompleted.addListener).toHaveBeenCalledWith(listener, filter)
  })

  it("puts a badge's color back to the one every tab has", () => {
    const browser = background()
    const set = chrome.action.setBadgeBackgroundColor
    browser.action.setBadgeBackgroundColor({ color: "#111111" })
    browser.action.setBadgeBackgroundColor({ color: null, tabId: 4 })
    expect(set).toHaveBeenLastCalledWith({ color: "#111111", tabId: 4 })
    browser.action.setBadgeBackgroundColor({ color: null })
    expect(set).toHaveBeenLastCalledWith({ color: "#236e98" })
  })

  it("turns a page's scripts off once newer ones replace them, and only then", async () => {
    const document = new EventTarget()
    const place = { chrome, document, location: { protocol: "https:" } }
    const older = load(place, document)
    const changed = vi.fn()
    older.storage.onChanged.addListener(changed)
    await expect(older.runtime.sendMessage({ type: "checkUrls" })).resolves.toBe("answer")

    document.dispatchEvent(new Event("tsundoku:replaced"))
    expect(changed).not.toHaveBeenCalled()

    chrome.runtime.id = undefined
    load({ chrome: chromium(), document, location: { protocol: "https:" } }, document)
    expect(changed).toHaveBeenCalledWith(
      {
        enabled: { newValue: false },
        restyleEnabled: { newValue: false },
        floatingVideoButton: { newValue: false },
      },
      "local",
    )
    await expect(older.runtime.sendMessage({ type: "restyleConfig" })).resolves.toEqual({ active: false })
  })
})
