// Pure confirmation payload builders for in-page toasts and toolbar badge fallbacks.

/** @typedef {'success' | 'info' | 'warning' | 'error'} ToastTone */

/**
 * @typedef {object} ConfirmationToast
 * @property {ToastTone} tone
 * @property {string} badge
 * @property {string} title
 * @property {string} detail
 */

export const BADGE_COLORS = {
  success: '#0f7b0f',
  info: '#165e83',
  warning: '#9a5b00',
  error: '#b3261e',
}

export const DEFAULT_ACTION_TITLE = 'Tsundoku'

export const UPDATE_BADGE = {
  text: '↑',
  color: BADGE_COLORS.warning,
  textColor: '#ffffff',
  title: 'Tsundoku — Extension update available',
}

/**
 * Whether semantic version `left` is strictly older than `right` ("0.5.4" < "0.5.5").
 * @param {string | null | undefined} left
 * @param {string | null | undefined} right
 * @returns {boolean}
 */
export function isOlderVersion(left, right) {
  if (!left || !right) return false
  const parts = (version) =>
    String(version)
      .split('.')
      .map((part) => Number.parseInt(part, 10) || 0)
  const [a, b] = [parts(left), parts(right)]
  for (let index = 0; index < Math.max(a.length, b.length); index += 1) {
    if ((a[index] ?? 0) !== (b[index] ?? 0)) return (a[index] ?? 0) < (b[index] ?? 0)
  }
  return false
}

/**
 * Resolves the toolbar badge state: temporary confirmation flashes take precedence over per-tab detected stream counts,
 * which take precedence over the persistent extension-update badge.
 * @param {{
 *   flash?: { badge: string, tone: ToastTone } | null,
 *   streamCount?: number,
 *   updateAvailable?: boolean,
 * }} state
 * @returns {{ text: string, color: string | null, textColor: string | null }}
 */
export function resolveActionBadge({ flash = null, streamCount = 0, updateAvailable = false } = {}) {
  if (flash?.badge) {
    return {
      text: flash.badge,
      color: BADGE_COLORS[flash.tone] ?? BADGE_COLORS.info,
      textColor: '#ffffff',
    }
  }
  if (streamCount > 0) {
    return {
      text: String(streamCount),
      color: BADGE_COLORS.info,
      textColor: '#ffffff',
    }
  }
  if (updateAvailable) {
    return {
      text: UPDATE_BADGE.text,
      color: UPDATE_BADGE.color,
      textColor: UPDATE_BADGE.textColor,
    }
  }
  return {
    text: '',
    color: null,
    textColor: null,
  }
}

/**
 * Confirmation payload for Take-mode download offers; null stays silent (Leave rules, non-matching Rules mode, picked
 * folders, user-cancelled downloads, or offers already adopted in the meantime).
 * @param {{
 *   name?: string | null,
 *   answered: boolean,
 *   taken: boolean,
 *   duplicate?: boolean,
 *   browserFinished?: boolean,
 *   pickedFolder?: boolean,
 *   userCancelled?: boolean,
 *   alreadyAdopted?: boolean,
 *   verdict?: { take?: boolean, match?: boolean, adopt?: boolean, error?: string } | null,
 *   reason?: string | null,
 * }} input
 * @returns {ConfirmationToast | null}
 */
export function downloadToast({
  name,
  answered,
  taken,
  duplicate,
  browserFinished,
  pickedFolder,
  userCancelled,
  alreadyAdopted,
  verdict,
  reason,
}) {
  if (alreadyAdopted || pickedFolder || userCancelled) return null
  const itemName = name || 'Download'
  const matched = verdict?.take === true && verdict?.match === true
  if ((taken || (!taken && browserFinished && matched)) && duplicate) {
    return {
      tone: 'warning',
      badge: '!',
      title: 'Already downloaded — sent to Pending',
      detail: itemName,
    }
  }
  if (taken || (!taken && browserFinished && matched)) {
    return {
      tone: 'success',
      badge: '✓',
      title: 'Taken by Tsundoku',
      detail: itemName,
    }
  }
  if (!answered) {
    const noApp = verdict?.error === 'noApp'
    return {
      tone: 'error',
      badge: '!',
      title: noApp ? "Tsundoku isn't running" : 'Left to the browser',
      detail: noApp ? 'Left to the browser' : reason || 'No answer in time',
    }
  }
  if (verdict?.take !== true) return null
  if (verdict?.match === false || !taken) {
    return {
      tone: 'warning',
      badge: '!',
      title: 'Left to the browser',
      detail: reason ? `${itemName} (${reason})` : itemName,
    }
  }
  return null
}

/**
 * Formats one popup `records` entry into its human-readable sentence, or null if omitted.
 * @param {Record<string, any>} entry
 * @returns {string | null}
 */
export function recordSentence(entry) {
  const name = entry?.name ?? 'A download'
  if (entry?.kind === 'adopted') {
    return entry.duplicate ? `${name}: downloaded before (sent to Pending)` : `${name}: adopted by Tsundoku`
  }
  if (entry?.kind === 'decision') {
    if (!entry.answered) return `${name}: left to the browser (${entry.reason})`
    if (entry.taken && entry.duplicate) return `${name}: downloaded before (sent to Pending)`
    if (entry.taken) return `${name}: taken by Tsundoku (answered in ${entry.ms} ms)`
    if (entry.browserFinished && entry.match) return `${name}: adopted by Tsundoku (answered in ${entry.ms} ms)`
    if (entry.match && entry.late) return `${name}: Tsundoku could take it, but answered too late (${entry.ms} ms)`
    if (entry.match) return `${name}: Tsundoku would take it (answered in ${entry.ms} ms)`
    return `${name}: left to the browser (${entry.reason})`
  }
  if (entry?.kind === 'notOffered') return `${name}: left to the browser (a ${entry.method} request)`
  if (entry?.kind === 'bypassed') return `${name}: left to the browser (Alt+click)`
  if (entry?.kind === 'sent') {
    const target = entry.outcome === 'torrents' ? 'Torrents' : 'Pending'
    return `${name}: sent to ${target}`
  }
  return null
}

/**
 * Confirmation payload for a finished browser download adopted (or caught as a duplicate) by Tsundoku.
 * @param {{ name?: string | null, duplicate?: boolean }} input
 * @returns {ConfirmationToast}
 */
export function adoptedToast({ name, duplicate }) {
  const itemName = name || 'Download'
  if (duplicate) {
    return {
      tone: 'warning',
      badge: '!',
      title: 'Already downloaded — sent to Pending',
      detail: itemName,
    }
  }
  return {
    tone: 'success',
    badge: '✓',
    title: 'Adopted by Tsundoku',
    detail: itemName,
  }
}

/**
 * Confirmation payload for intercepted magnet clicks/redirects.
 * @param {{
 *   name?: string | null,
 *   answered: boolean,
 *   handled: boolean,
 *   reply?: { error?: string } | null,
 * }} input
 * @returns {ConfirmationToast | null}
 */
export function magnetToast({ name, answered, handled, reply }) {
  const itemName = name || 'Magnet Link'
  if (handled) {
    return {
      tone: 'success',
      badge: '✓',
      title: 'Sent to Torrents',
      detail: itemName,
    }
  }
  if (!answered) {
    const noApp = reply?.error === 'noApp'
    return {
      tone: 'error',
      badge: '!',
      title: noApp ? "Tsundoku isn't running" : 'Left to the browser',
      detail: noApp ? 'Left to the browser' : itemName,
    }
  }
  return null
}

/**
 * Confirmation payload for context menu Send Link / Send Media / Send Page actions.
 * @param {{
 *   name?: string | null,
 *   ok: boolean,
 *   outcome?: string | null,
 *   error?: string | null,
 * }} input
 * @returns {ConfirmationToast}
 */
export function sendLinkToast({ name, ok, outcome, error }) {
  const itemName = name || 'Link'
  if (!ok) {
    return {
      tone: 'error',
      badge: '!',
      title: error === 'noApp' ? "Tsundoku isn't running" : error || "Tsundoku didn't answer",
      detail: itemName,
    }
  }
  if (outcome === 'torrents') {
    return {
      tone: 'success',
      badge: '✓',
      title: 'Sent to Torrents',
      detail: itemName,
    }
  }
  if (outcome === 'pending') {
    return {
      tone: 'success',
      badge: '✓',
      title: 'Sent to Pending',
      detail: itemName,
    }
  }
  if (outcome === 'alreadyHere') {
    return {
      tone: 'info',
      badge: '✓',
      title: 'Already in Tsundoku',
      detail: itemName,
    }
  }
  return {
    tone: 'warning',
    badge: '!',
    title: 'Nothing to download',
    detail: itemName,
  }
}

/**
 * Confirmation payload for video stream hand-offs (`Try This Video` / `Send Media to Tsundoku` on `blob:` `<video>`).
 * @param {{
 *   name?: string | null,
 *   ok?: boolean,
 *   outcome?: string | null,
 *   error?: string | null,
 *   drm?: boolean,
 *   drmSystem?: string | null,
 *   noneDetected?: boolean,
 * }} input
 * @returns {ConfirmationToast}
 */
export function streamToast({ name, ok, outcome, error, drm, drmSystem, noneDetected }) {
  const itemName = name || 'Video'
  if (drm) {
    return {
      tone: 'warning',
      badge: '!',
      title: drmSystem ? `DRM protected (${drmSystem})` : 'DRM protected — unsupported',
      detail: itemName,
    }
  }
  if (noneDetected) {
    return {
      tone: 'warning',
      badge: '!',
      title: 'No video stream detected yet',
      detail: 'Start playing the video first, or use Send Page.',
    }
  }
  return sendLinkToast({ name: itemName, ok: Boolean(ok), outcome, error })
}
