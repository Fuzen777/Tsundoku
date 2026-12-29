import { useEffect, useSyncExternalStore } from "react"
import { saveBackdropChoice, setBackdrop } from "@fuzen/ui/tauri/react"
import type { Accent } from "./bindings/Accent"
import type { AppearanceSettings } from "./bindings/AppearanceSettings"
import type { BackdropChoices } from "./bindings/BackdropChoices"
import type { ProgressBarHeight } from "./bindings/ProgressBarHeight"
import type { Theme } from "./bindings/Theme"

/**
 * Hands Fuzen-Kit what each theme shows behind the window. settings.json holds the choices, so a backup has them;
 * Fuzen-Kit's own copy is what its theme change reads to know the backdrop that comes next.
 */
export function shareBackdropChoices({ dark, light }: BackdropChoices) {
  saveBackdropChoice("dark", dark)
  saveBackdropChoice("light", light)
}

/** Shows what `theme` has behind the window, once the page's change of theme, if any, covers it. */
export async function showBackdrop(backdrops: BackdropChoices, theme: ResolvedTheme): Promise<void> {
  const { backdrop, strength } = backdrops[theme]
  await setBackdrop(backdrop, strength)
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

/** The theme the page shows now. */
export function currentTheme(): ResolvedTheme {
  const windowsDark = typeof window.matchMedia === "function" ? window.matchMedia(WINDOWS_DARK).matches : false
  return resolveTheme(document.documentElement.dataset.theme, windowsDark)
}

/** The currently shown theme (`"light"` or `"dark"`), reacting live to `data-theme` and Windows theme changes. */
export function useResolvedTheme(): ResolvedTheme {
  return useSyncExternalStore(subscribeResolvedTheme, currentTheme)
}

/** Keeps what's behind the window at the shown theme's choice, as either changes. */
export function useWindowBackdrop(backdrops: BackdropChoices | undefined) {
  const theme = useResolvedTheme()
  useEffect(() => {
    if (backdrops) void showBackdrop(backdrops, theme)
  }, [backdrops, theme])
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

/** The theme, each theme's backdrop, the accent, and progress bar height, as Settings → Appearance has them. */
export function applyAppearance({ theme, backdrops, accent, customAccent, progressBarHeight }: AppearanceSettings) {
  shareBackdropChoices(backdrops)
  applyTheme(theme)
  applyAccent(accent, customAccent)
  applyProgressBarHeight(progressBarHeight)
}
