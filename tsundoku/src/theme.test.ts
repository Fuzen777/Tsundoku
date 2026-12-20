import { describe, expect, it } from "vitest"
import {
  backdropAttribute,
  effectiveWindowBackdrop,
  progressBarHeightPx,
  resolveTheme,
  toggledTheme,
} from "./theme"

const WIN_11 = { supportsMicaBackdrop: true, supportsTranslucentBackdrop: true }
const WIN_10 = { supportsMicaBackdrop: false, supportsTranslucentBackdrop: true }
const LEGACY = { supportsMicaBackdrop: false, supportsTranslucentBackdrop: false }

describe("resolveTheme", () => {
  it("returns explicit light or dark themes regardless of Windows", () => {
    expect(resolveTheme("light", false)).toBe("light")
    expect(resolveTheme("light", true)).toBe("light")
    expect(resolveTheme("dark", false)).toBe("dark")
    expect(resolveTheme("dark", true)).toBe("dark")
  })

  it("follows Windows for auto or unset theme", () => {
    expect(resolveTheme("auto", true)).toBe("dark")
    expect(resolveTheme("auto", false)).toBe("light")
    expect(resolveTheme(undefined, true)).toBe("dark")
    expect(resolveTheme(undefined, false)).toBe("light")
  })
})

describe("toggledTheme", () => {
  it("switches a picked theme to the other one, whatever Windows shows", () => {
    expect(toggledTheme("light", false)).toBe("dark")
    expect(toggledTheme("light", true)).toBe("dark")
    expect(toggledTheme("dark", false)).toBe("light")
    expect(toggledTheme("dark", true)).toBe("light")
  })

  it("switches Auto away from Windows' own theme, the one on screen", () => {
    expect(toggledTheme("auto", true)).toBe("light")
    expect(toggledTheme("auto", false)).toBe("dark")
  })
})

describe("backdropAttribute & effectiveWindowBackdrop", () => {
  it("maps Off to solid and honors Mica & Translucent on Windows 11", () => {
    expect(effectiveWindowBackdrop("off", WIN_11)).toBe("off")
    expect(backdropAttribute("off", WIN_11)).toBe("solid")

    expect(effectiveWindowBackdrop("mica", WIN_11)).toBe("mica")
    expect(backdropAttribute("mica", WIN_11)).toBe("mica")

    expect(effectiveWindowBackdrop("translucent", WIN_11)).toBe("translucent")
    expect(backdropAttribute("translucent", WIN_11)).toBe("translucent")
  })

  it("falls back from Mica to solid on Windows 10 while keeping Translucent working", () => {
    expect(effectiveWindowBackdrop("mica", WIN_10)).toBe("off")
    expect(backdropAttribute("mica", WIN_10)).toBe("solid")

    expect(effectiveWindowBackdrop("translucent", WIN_10)).toBe("translucent")
    expect(backdropAttribute("translucent", WIN_10)).toBe("translucent")
  })

  it("falls back to solid when neither effect is supported", () => {
    expect(effectiveWindowBackdrop("mica", LEGACY)).toBe("off")
    expect(effectiveWindowBackdrop("translucent", LEGACY)).toBe("off")
    expect(backdropAttribute("mica", LEGACY)).toBe("solid")
    expect(backdropAttribute("translucent", LEGACY)).toBe("solid")
  })
})

describe("progressBarHeightPx", () => {
  it("maps Normal, Medium, Tall, and unset heights to CSS pixels", () => {
    expect(progressBarHeightPx(undefined)).toBe("4px")
    expect(progressBarHeightPx("normal")).toBe("4px")
    expect(progressBarHeightPx("medium")).toBe("6px")
    expect(progressBarHeightPx("tall")).toBe("8px")
  })
})
