import { describe, expect, it } from "vitest"
import { getBackdropChoices } from "@fuzen/ui/core"
import { progressBarHeightPx, resolveTheme, shareBackdropChoices } from "./theme"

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

describe("shareBackdropChoices", () => {
  it("gives Fuzen-Kit each theme's own choice", () => {
    const backdrops = {
      dark: { backdrop: "mica", strength: 80 },
      light: { backdrop: "micaAlt", strength: 35 },
    } as const
    shareBackdropChoices(backdrops)
    expect(getBackdropChoices()).toEqual(backdrops)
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
