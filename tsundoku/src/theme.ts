import { useSyncExternalStore } from "react"
import type { Accent } from "./bindings/Accent"
import type { AppInfo } from "./bindings/AppInfo"
import type { AppearanceSettings } from "./bindings/AppearanceSettings"
import type { Theme } from "./bindings/Theme"
import type { WindowBackdrop } from "./bindings/WindowBackdrop"

export type BackdropSupport = Pick<AppInfo, "supportsMicaBackdrop" | "supportsTranslucentBackdrop">
export type AppliedBackdrop = "solid" | "mica" | "translucent"

/**
 * Resolves the requested window backdrop against the running OS's DWM capabilities, falling back to `off`
 * (`solid`) when Mica or Acrylic isn't supported.
 */
export function effectiveWindowBackdrop(backdrop: WindowBackdrop, support?: BackdropSupport): WindowBackdrop {
  if (!support) return backdrop
  if (backdrop === "mica" && !support.supportsMicaBackdrop) return "off"
  if (backdrop === "translucent" && !support.supportsTranslucentBackdrop) return "off"
  return backdrop
}

/** Maps a requested backdrop + OS support tuple to the `<html data-backdrop="...">` token used by `index.css`. */
export function backdropAttribute(backdrop: WindowBackdrop, support?: BackdropSupport): AppliedBackdrop {
  const effective = effectiveWindowBackdrop(backdrop, support)
  return effective === "off" ? "solid" : effective
}

/** Sets `<html data-backdrop="...">` so `index.css` shows a solid `--color-bg` or lets Mica / Acrylic show through. */
export function applyBackdrop(backdrop: WindowBackdrop, support?: BackdropSupport) {
  document.documentElement.dataset.backdrop = backdropAttribute(backdrop, support)
}

/**
 * Makes the UI light, dark, or follow Windows (Settings → Appearance): index.css sets `color-scheme` from
 * `data-theme`, so every light-dark() token, form control and scrollbar follows. The window's title bar and Mica follow
 * through the core, which sets the window's theme when the choice is saved and at startup.
 */
export function applyTheme(theme: Theme) {
  document.documentElement.dataset.theme = theme
}

/**
 * Colors primary buttons, selections and links with the accent picked in Settings → Appearance (`data-accent`).
 * The color picked for Custom is always set (`--accent-custom`), so its swatch shows it whichever accent is on.
 */
export function applyAccent(accent: Accent, customAccent: string) {
  const root = document.documentElement
  root.dataset.accent = accent
  root.style.setProperty("--accent-custom", customAccent)
}

/**
 * The theme a click on the title bar's theme button switches to: the other one of light and dark, from the one on
 * screen. Under Auto, that's Windows' own (`windowsDark`).
 */
export function toggledTheme(theme: Theme, windowsDark: boolean): "light" | "dark" {
  const shownDark = theme === "auto" ? windowsDark : theme === "dark"
  return shownDark ? "light" : "dark"
}

const WINDOWS_DARK = "(prefers-color-scheme: dark)"

/**
 * Whether Windows is in dark mode, kept current while it changes: what Auto shows. Only meaningful under Auto: with a
 * theme picked, the window's theme (`appearance::apply_theme`) sets the WebView's preferred color scheme to it.
 */
export function useWindowsDark(): boolean {
  return useSyncExternalStore(
    (changed) => {
      const query = window.matchMedia(WINDOWS_DARK)
      query.addEventListener("change", changed)
      return () => query.removeEventListener("change", changed)
    },
    () => window.matchMedia(WINDOWS_DARK).matches,
  )
}

/** The theme, window backdrop and accent, as Settings → Appearance has them. */
export function applyAppearance(
  { theme, backdrop, accent, customAccent }: AppearanceSettings,
  support?: BackdropSupport,
) {
  applyTheme(theme)
  applyBackdrop(backdrop, support)
  applyAccent(accent, customAccent)
}
