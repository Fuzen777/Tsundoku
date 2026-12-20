import { useSyncExternalStore } from "react"
import type { Accent } from "./bindings/Accent"
import type { AppInfo } from "./bindings/AppInfo"
import type { AppearanceSettings } from "./bindings/AppearanceSettings"
import type { ProgressBarHeight } from "./bindings/ProgressBarHeight"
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

export type ResolvedTheme = "light" | "dark"

/** Resolves a theme setting (`light`, `dark`, `auto`, or unset) against Windows' own dark mode state. */
export function resolveTheme(theme: Theme | string | undefined, windowsDark: boolean): ResolvedTheme {
  if (theme === "dark") return "dark"
  if (theme === "light") return "light"
  return windowsDark ? "dark" : "light"
}

/**
 * The theme a click on the title bar's theme button switches to: the other one of light and dark, from the one on
 * screen. Under Auto, that's Windows' own (`windowsDark`).
 */
export function toggledTheme(theme: Theme, windowsDark: boolean): "light" | "dark" {
  return resolveTheme(theme, windowsDark) === "dark" ? "light" : "dark"
}

const WINDOWS_DARK = "(prefers-color-scheme: dark)"

function subscribeResolvedTheme(changed: () => void): () => void {
  const observer = new MutationObserver(changed)
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] })
  const query = typeof window.matchMedia === "function" ? window.matchMedia(WINDOWS_DARK) : null
  query?.addEventListener("change", changed)
  return () => {
    observer.disconnect()
    query?.removeEventListener("change", changed)
  }
}

function getResolvedThemeSnapshot(): ResolvedTheme {
  const windowsDark = typeof window.matchMedia === "function" ? window.matchMedia(WINDOWS_DARK).matches : false
  return resolveTheme(document.documentElement.dataset.theme, windowsDark)
}

/** The currently shown theme (`"light"` or `"dark"`), reacting live to `data-theme` and Windows theme changes. */
export function useResolvedTheme(): ResolvedTheme {
  return useSyncExternalStore(subscribeResolvedTheme, getResolvedThemeSnapshot)
}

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

/** Resolves the configured border-hugging progress bar height to its CSS pixel value. */
export function progressBarHeightPx(height?: ProgressBarHeight): string {
  switch (height) {
    case "medium":
      return "6px"
    case "tall":
      return "8px"
    case "normal":
    case undefined:
      return "4px"
  }
}

/** Updates `:root`'s `--progress-bar-height` custom property live so every progress bar resizes together. */
export function applyProgressBarHeight(height?: ProgressBarHeight) {
  const root = document.documentElement
  root.style.setProperty("--progress-bar-height", progressBarHeightPx(height))
  root.dataset.progressBarHeight = height ?? "normal"
}

/** The theme, window backdrop, accent, and progress bar height, as Settings → Appearance has them. */
export function applyAppearance(
  { theme, backdrop, accent, customAccent, progressBarHeight }: AppearanceSettings,
  support?: BackdropSupport,
) {
  applyTheme(theme)
  applyBackdrop(backdrop, support)
  applyAccent(accent, customAccent)
  applyProgressBarHeight(progressBarHeight)
}
