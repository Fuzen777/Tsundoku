import { describe, expect, it } from "vitest"
import { toggledTheme } from "./theme"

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
