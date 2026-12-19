import { describe, expect, it } from "vitest"
import {
  ACCENTS,
  DEFAULT_APPEARANCE,
  DEFAULT_CUSTOM_ACCENT,
  THEMES,
  appearanceFromSearch,
  applyAppearanceToRoot,
  normalizeAppearance,
} from "../browser-extension/theme.js"

describe("extension appearance helpers", () => {
  it("normalizes theme, accent, and custom hex values safely", () => {
    expect(THEMES).toEqual(["auto", "light", "dark"])
    expect(ACCENTS).toEqual(["indigo", "teal", "green", "amber", "rose", "purple", "custom"])

    expect(normalizeAppearance(undefined)).toEqual(DEFAULT_APPEARANCE)
    expect(
      normalizeAppearance({
        theme: "dark",
        accent: "custom",
        customAccent: "  #A1B2C3 ",
      }),
    ).toEqual({
      theme: "dark",
      accent: "custom",
      customAccent: "#a1b2c3",
    })

    expect(
      normalizeAppearance({
        theme: "sepia",
        accent: "orange",
        customAccent: "not-hex",
      }),
    ).toEqual({
      theme: "auto",
      accent: "indigo",
      customAccent: DEFAULT_CUSTOM_ACCENT,
    })
  })

  it("applies dataset theme, accent, and custom accent CSS property onto root elements", () => {
    const props = new Map<string, string>()
    const root = {
      dataset: {} as Record<string, string>,
      style: {
        setProperty: (key: string, value: string) => {
          props.set(key, value)
        },
      },
    }

    const applied = applyAppearanceToRoot(root as unknown as HTMLElement, {
      theme: "light",
      accent: "rose",
      customAccent: "#445566",
    })

    expect(applied).toEqual({ theme: "light", accent: "rose", customAccent: "#445566" })
    expect(root.dataset.theme).toBe("light")
    expect(root.dataset.accent).toBe("rose")
    expect(props.get("--accent-custom")).toBe("#445566")
  })

  it("parses standalone preview search params when provided", () => {
    expect(appearanceFromSearch("")).toBeNull()
    expect(appearanceFromSearch("?foo=bar")).toBeNull()
    expect(appearanceFromSearch("?theme=dark&accent=teal")).toEqual({
      theme: "dark",
      accent: "teal",
      customAccent: DEFAULT_CUSTOM_ACCENT,
    })
    expect(appearanceFromSearch("?accent=custom&customAccent=%23FF5500")).toEqual({
      theme: "auto",
      accent: "custom",
      customAccent: "#ff5500",
    })
  })
})
