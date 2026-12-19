// Shared appearance normalization and live theme/accent application for popup, options, and handover.

export const APPEARANCE_STORAGE_KEY = 'tsundokuAppearance'

export const THEMES = ['auto', 'light', 'dark']
export const ACCENTS = ['indigo', 'teal', 'green', 'amber', 'rose', 'purple', 'custom']
export const DEFAULT_CUSTOM_ACCENT = '#165e83'

export const DEFAULT_APPEARANCE = {
  theme: 'auto',
  accent: 'indigo',
  customAccent: DEFAULT_CUSTOM_ACCENT,
}

/**
 * Normalizes a persisted or IPC-received appearance payload into safe Tsundoku theme tokens.
 * @param {Record<string, unknown> | null | undefined} raw
 * @returns {{ theme: string, accent: string, customAccent: string }}
 */
export function normalizeAppearance(raw) {
  const theme = typeof raw?.theme === 'string' && THEMES.includes(raw.theme) ? raw.theme : DEFAULT_APPEARANCE.theme
  const accent =
    typeof raw?.accent === 'string' && ACCENTS.includes(raw.accent) ? raw.accent : DEFAULT_APPEARANCE.accent
  const rawHex = typeof raw?.customAccent === 'string' ? raw.customAccent.trim().toLowerCase() : ''
  const customAccent = /^#[0-9a-f]{6}$/.test(rawHex) ? rawHex : DEFAULT_CUSTOM_ACCENT
  return { theme, accent, customAccent }
}

/**
 * Applies `theme`, `accent`, and `--accent-custom` to a root element (`document.documentElement` or Shadow DOM host).
 * @param {HTMLElement | null | undefined} root
 * @param {Record<string, unknown> | null | undefined} raw
 */
export function applyAppearanceToRoot(root, raw) {
  if (!root) return normalizeAppearance(raw)
  const appearance = normalizeAppearance(raw)
  if (root.dataset) {
    root.dataset.theme = appearance.theme
    root.dataset.accent = appearance.accent
  } else {
    root.setAttribute?.('data-theme', appearance.theme)
    root.setAttribute?.('data-accent', appearance.accent)
  }
  root.style?.setProperty('--accent-custom', appearance.customAccent)
  return appearance
}

/**
 * Parses standalone preview query parameters (`?theme=...&accent=...&customAccent=...`) when opened outside a browser extension.
 * @param {string | null | undefined} search
 * @returns {{ theme: string, accent: string, customAccent: string } | null}
 */
export function appearanceFromSearch(search) {
  if (typeof search !== 'string' || !search) return null
  const params = new URLSearchParams(search)
  const hasAny = params.has('theme') || params.has('accent') || params.has('customAccent')
  if (!hasAny) return null
  return normalizeAppearance({
    theme: params.get('theme') ?? undefined,
    accent: params.get('accent') ?? undefined,
    customAccent: params.get('customAccent') ?? undefined,
  })
}
