// Shared appearance normalization and live theme/accent application for popup, options, and handover.

export const APPEARANCE_STORAGE_KEY = 'tsundokuAppearance'
export const THEME_OVERRIDE_STORAGE_KEY = 'tsundokuThemeOverride'

export const THEMES = ['auto', 'light', 'dark']
export const RESOLVED_THEMES = ['light', 'dark']
export const THEME_OVERRIDES = ['follow', 'light', 'dark', 'auto']
export const DEFAULT_THEME_OVERRIDE = 'follow'
export const ACCENTS = ['indigo', 'teal', 'green', 'amber', 'rose', 'purple', 'custom']
export const DEFAULT_CUSTOM_ACCENT = '#165e83'

export const DEFAULT_APPEARANCE = {
  theme: 'auto',
  resolvedTheme: null,
  accent: 'indigo',
  customAccent: DEFAULT_CUSTOM_ACCENT,
}

/**
 * Normalizes the extension-local Theme override (`follow`, `light`, `dark`, `auto`).
 * @param {unknown} raw
 * @returns {'follow' | 'light' | 'dark' | 'auto'}
 */
export function normalizeThemeOverride(raw) {
  return typeof raw === 'string' && THEME_OVERRIDES.includes(raw) ? raw : DEFAULT_THEME_OVERRIDE
}

/**
 * Normalizes a persisted or IPC-received appearance payload into safe Tsundoku theme tokens.
 * @param {Record<string, unknown> | null | undefined} raw
 * @returns {{ theme: string, resolvedTheme: string | null, accent: string, customAccent: string }}
 */
export function normalizeAppearance(raw) {
  const theme = typeof raw?.theme === 'string' && THEMES.includes(raw.theme) ? raw.theme : DEFAULT_APPEARANCE.theme
  const resolvedTheme =
    theme === 'light' || theme === 'dark'
      ? theme
      : typeof raw?.resolvedTheme === 'string' && RESOLVED_THEMES.includes(raw.resolvedTheme)
        ? raw.resolvedTheme
        : null
  const accent =
    typeof raw?.accent === 'string' && ACCENTS.includes(raw.accent) ? raw.accent : DEFAULT_APPEARANCE.accent
  const rawHex = typeof raw?.customAccent === 'string' ? raw.customAccent.trim().toLowerCase() : ''
  const customAccent = /^#[0-9a-f]{6}$/.test(rawHex) ? rawHex : DEFAULT_CUSTOM_ACCENT
  return { theme, resolvedTheme, accent, customAccent }
}

/**
 * Resolves the `data-theme` value to apply from Tsundoku's synced appearance and the extension's Theme override.
 * @param {Record<string, unknown> | null | undefined} rawAppearance
 * @param {unknown} [rawOverride]
 * @returns {string}
 */
export function effectiveThemeFor(rawAppearance, rawOverride = DEFAULT_THEME_OVERRIDE) {
  const override = normalizeThemeOverride(rawOverride)
  if (override !== 'follow') return override
  const appearance = normalizeAppearance(rawAppearance)
  return appearance.resolvedTheme ?? appearance.theme
}

/**
 * Applies resolved `data-theme`, `data-accent`, and `--accent-custom` to a root element (`document.documentElement` or
 * Shadow DOM host). Accent color always syncs with Tsundoku across every Theme override mode.
 * @param {HTMLElement | null | undefined} root
 * @param {Record<string, unknown> | null | undefined} raw
 * @param {unknown} [rawOverride]
 */
export function applyAppearanceToRoot(root, raw, rawOverride = DEFAULT_THEME_OVERRIDE) {
  const appearance = normalizeAppearance(raw)
  const themeOverride = normalizeThemeOverride(rawOverride)
  const effectiveTheme = effectiveThemeFor(appearance, themeOverride)
  if (!root) return { ...appearance, effectiveTheme, themeOverride }
  if (root.dataset) {
    root.dataset.theme = effectiveTheme
    root.dataset.accent = appearance.accent
  } else {
    root.setAttribute?.('data-theme', effectiveTheme)
    root.setAttribute?.('data-accent', appearance.accent)
  }
  root.style?.setProperty('--accent-custom', appearance.customAccent)
  return { ...appearance, effectiveTheme, themeOverride }
}

/**
 * Parses standalone preview query parameters (`?theme=...&resolvedTheme=...&accent=...&customAccent=...`) when opened
 * outside a browser extension.
 * @param {string | null | undefined} search
 * @returns {{ theme: string, resolvedTheme: string | null, accent: string, customAccent: string } | null}
 */
export function appearanceFromSearch(search) {
  if (typeof search !== 'string' || !search) return null
  const params = new URLSearchParams(search)
  const hasAny =
    params.has('theme') || params.has('resolvedTheme') || params.has('accent') || params.has('customAccent')
  if (!hasAny) return null
  return normalizeAppearance({
    theme: params.get('theme') ?? undefined,
    resolvedTheme: params.get('resolvedTheme') ?? undefined,
    accent: params.get('accent') ?? undefined,
    customAccent: params.get('customAccent') ?? undefined,
  })
}

/**
 * Parses optional `?themeOverride=...` preview query parameter when opened outside a browser extension.
 * @param {string | null | undefined} search
 * @returns {'follow' | 'light' | 'dark' | 'auto' | null}
 */
export function themeOverrideFromSearch(search) {
  if (typeof search !== 'string' || !search) return null
  const params = new URLSearchParams(search)
  if (!params.has('themeOverride')) return null
  return normalizeThemeOverride(params.get('themeOverride'))
}
