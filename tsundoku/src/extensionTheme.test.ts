import { describe, expect, it } from "vitest"
import {
  ACCENTS,
  DEFAULT_APPEARANCE,
  DEFAULT_CUSTOM_ACCENT,
  DEFAULT_THEME_OVERRIDE,
  THEMES,
  THEME_OVERRIDES,
  appearanceFromSearch,
  applyAppearanceToRoot,
  effectiveThemeFor,
  normalizeAppearance,
  normalizeThemeOverride,
  themeOverrideFromSearch,
} from "../browser-extension/theme.js"

describe("extension appearance helpers", () => {
  it("normalizes theme, resolvedTheme, accent, and custom hex values safely", () => {
    expect(THEMES).toEqual(["auto", "light", "dark"])
    expect(THEME_OVERRIDES).toEqual(["follow", "light", "dark", "auto"])
    expect(ACCENTS).toEqual(["indigo", "teal", "green", "amber", "rose", "purple", "custom"])
    expect(DEFAULT_THEME_OVERRIDE).toBe("follow")

    expect(normalizeAppearance(undefined)).toEqual(DEFAULT_APPEARANCE)
    expect(
      normalizeAppearance({
        theme: "dark",
        resolvedTheme: "light",
        accent: "custom",
        customAccent: "  #A1B2C3 ",
      }),
    ).toEqual({
      theme: "dark",
      resolvedTheme: "dark",
      accent: "custom",
      customAccent: "#a1b2c3",
    })

    expect(
      normalizeAppearance({
        theme: "auto",
        resolvedTheme: "dark",
        accent: "teal",
        customAccent: "#165e83",
      }),
    ).toEqual({
      theme: "auto",
      resolvedTheme: "dark",
      accent: "teal",
      customAccent: "#165e83",
    })

    expect(
      normalizeAppearance({
        theme: "sepia",
        resolvedTheme: "midnight",
        accent: "orange",
        customAccent: "not-hex",
      }),
    ).toEqual({
      theme: "auto",
      resolvedTheme: null,
      accent: "indigo",
      customAccent: DEFAULT_CUSTOM_ACCENT,
    })

    expect(normalizeThemeOverride("light")).toBe("light")
    expect(normalizeThemeOverride("dark")).toBe("dark")
    expect(normalizeThemeOverride("auto")).toBe("auto")
    expect(normalizeThemeOverride("follow")).toBe("follow")
    expect(normalizeThemeOverride("invalid")).toBe("follow")
  })

  it("resolves effective theme precedence while falling back when resolvedTheme is omitted", () => {
    const autoDark = { theme: "auto", resolvedTheme: "dark", accent: "teal", customAccent: "#165e83" }
    expect(effectiveThemeFor(autoDark, "follow")).toBe("dark")
    expect(effectiveThemeFor(autoDark, "light")).toBe("light")
    expect(effectiveThemeFor(autoDark, "dark")).toBe("dark")
    expect(effectiveThemeFor(autoDark, "auto")).toBe("auto")

    const legacyAuto = { theme: "auto", accent: "teal", customAccent: "#165e83" }
    expect(effectiveThemeFor(legacyAuto, "follow")).toBe("auto")
    expect(effectiveThemeFor(legacyAuto, "dark")).toBe("dark")
  })

  it("applies resolved dataset theme, accent, and custom accent CSS property onto root elements", () => {
    const props = new Map<string, string>()
    const root = {
      dataset: {} as Record<string, string>,
      style: {
        setProperty: (key: string, value: string) => {
          props.set(key, value)
        },
      },
    }

    const applied = applyAppearanceToRoot(
      root as unknown as HTMLElement,
      {
        theme: "auto",
        resolvedTheme: "light",
        accent: "rose",
        customAccent: "#445566",
      },
      "follow",
    )

    expect(applied).toEqual({
      theme: "auto",
      resolvedTheme: "light",
      accent: "rose",
      customAccent: "#445566",
      effectiveTheme: "light",
      themeOverride: "follow",
    })
    expect(root.dataset.theme).toBe("light")
    expect(root.dataset.accent).toBe("rose")
    expect(props.get("--accent-custom")).toBe("#445566")

    const overridden = applyAppearanceToRoot(
      root as unknown as HTMLElement,
      {
        theme: "auto",
        resolvedTheme: "light",
        accent: "rose",
        customAccent: "#445566",
      },
      "dark",
    )
    expect(overridden.effectiveTheme).toBe("dark")
    expect(root.dataset.theme).toBe("dark")
    expect(root.dataset.accent).toBe("rose")
    expect(props.get("--accent-custom")).toBe("#445566")
  })

  it("parses standalone preview search params when provided", () => {
    expect(appearanceFromSearch("")).toBeNull()
    expect(appearanceFromSearch("?foo=bar")).toBeNull()
    expect(appearanceFromSearch("?theme=dark&accent=teal")).toEqual({
      theme: "dark",
      resolvedTheme: "dark",
      accent: "teal",
      customAccent: DEFAULT_CUSTOM_ACCENT,
    })
    expect(appearanceFromSearch("?theme=auto&resolvedTheme=dark&accent=teal")).toEqual({
      theme: "auto",
      resolvedTheme: "dark",
      accent: "teal",
      customAccent: DEFAULT_CUSTOM_ACCENT,
    })
    expect(appearanceFromSearch("?accent=custom&customAccent=%23FF5500")).toEqual({
      theme: "auto",
      resolvedTheme: null,
      accent: "custom",
      customAccent: "#ff5500",
    })
    expect(themeOverrideFromSearch("")).toBeNull()
    expect(themeOverrideFromSearch("?theme=dark")).toBeNull()
    expect(themeOverrideFromSearch("?themeOverride=auto")).toBe("auto")
    expect(themeOverrideFromSearch("?themeOverride=bogus")).toBe("follow")
  })
})
