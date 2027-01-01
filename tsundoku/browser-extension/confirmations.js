// Pure confirmation payload builders for in-page toasts and toolbar badge fallbacks.

/** @typedef {'success' | 'info' | 'warning' | 'error'} ToastTone */

/** @typedef {'pending' | 'queue' | 'torrents' | 'watched'} ToastTarget */

/**
 * @typedef {object} ConfirmationToast
 * @property {ToastTone} tone
 * @property {string} badge
 * @property {string} title
 * @property {string} detail
 * @property {ToastTarget} [target]
 * @property {string} [kind]
 * @property {boolean} [overlayOwnedByApp]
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
 * folders, user-cancelled downloads, torrent hand-overs announced by Tsundoku, or offers already adopted).
 * @param {{
 *   name?: string | null,
 *   answered: boolean,
 *   taken: boolean,
 *   duplicate?: boolean,
 *   isTorrent?: boolean,
 *   browserFinished?: boolean,
 *   pickedFolder?: boolean,
 *   userCancelled?: boolean,
 *   alreadyAdopted?: boolean,
 *   verdict?: { take?: boolean, match?: boolean, adopt?: boolean, torrent?: boolean, error?: string } | null,
 *   reason?: string | null,
 * }} input
 * @returns {ConfirmationToast | null}
 */
export function downloadToast({
  name,
  answered,
  taken,
  duplicate,
  isTorrent,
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
  const succeeded = taken || (!taken && browserFinished && matched)
  if (succeeded && (isTorrent === true || verdict?.torrent === true)) return null
  if (succeeded && duplicate) {
    return {
      tone: 'warning',
      badge: '!',
      title: 'Already downloaded — sent to Pending',
      detail: itemName,
      target: 'pending',
      kind: 'alreadyDownloaded',
      overlayOwnedByApp: true,
    }
  }
  if (succeeded) {
    return {
      tone: 'success',
      badge: '✓',
      title: 'Taken by Tsundoku',
      detail: itemName,
      target: 'queue',
      kind: 'browserTaken',
    }
  }
  if (!answered) {
    const noApp = verdict?.error === 'noApp'
    return {
      tone: 'error',
      badge: '!',
      title: noApp ? "Tsundoku isn't running" : 'Left to the browser',
      detail: noApp ? 'Left to the browser' : reason || 'No answer in time',
      target: 'queue',
      kind: 'extensionNotice',
    }
  }
  if (verdict?.take !== true) return null
  if (verdict?.match === false || !taken) {
    return {
      tone: 'warning',
      badge: '!',
      title: 'Left to the browser',
      detail: reason ? `${itemName} (${reason})` : itemName,
      target: 'queue',
      kind: 'extensionNotice',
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
 * Returns null for adopted `.torrent` files since Tsundoku itself announces them once added to Torrents.
 * @param {{ name?: string | null, duplicate?: boolean, torrent?: boolean }} input
 * @returns {ConfirmationToast | null}
 */
export function adoptedToast({ name, duplicate, torrent = false }) {
  if (torrent) return null
  const itemName = name || 'Download'
  if (duplicate) {
    return {
      tone: 'warning',
      badge: '!',
      title: 'Already downloaded — sent to Pending',
      detail: itemName,
      target: 'pending',
      kind: 'alreadyDownloaded',
      overlayOwnedByApp: true,
    }
  }
  return {
    tone: 'success',
    badge: '✓',
    title: 'Adopted by Tsundoku',
    detail: itemName,
    target: 'queue',
    kind: 'browserAdopted',
  }
}

/**
 * Confirmation payload for intercepted magnet clicks/redirects. Handled magnets stay silent so Tsundoku's desktop
 * `Added to Torrents` notification is the single authoritative toast.
 * @param {{
 *   name?: string | null,
 *   answered: boolean,
 *   handled: boolean,
 *   reply?: { error?: string } | null,
 * }} input
 * @returns {ConfirmationToast | null}
 */
export function magnetToast({ name, answered, handled, reply }) {
  if (handled) return null
  const itemName = name || 'Magnet Link'
  if (!answered) {
    const noApp = reply?.error === 'noApp'
    return {
      tone: 'error',
      badge: '!',
      title: noApp ? "Tsundoku isn't running" : 'Left to the browser',
      detail: noApp ? 'Left to the browser' : itemName,
      target: 'torrents',
      kind: 'extensionNotice',
    }
  }
  return null
}

/**
 * Confirmation payload for context menu Send Link / Send Media / Send Page actions. Returns null when `outcome` is
 * `'torrents'` so Tsundoku's desktop notification is the single authoritative toast.
 * @param {{
 *   name?: string | null,
 *   ok: boolean,
 *   outcome?: string | null,
 *   error?: string | null,
 *   target?: ToastTarget,
 * }} input
 * @returns {ConfirmationToast | null}
 */
export function sendLinkToast({ name, ok, outcome, error, target }) {
  const itemName = name || 'Link'
  if (!ok) {
    return {
      tone: 'error',
      badge: '!',
      title: error === 'noApp' ? "Tsundoku isn't running" : error || "Tsundoku didn't answer",
      detail: itemName,
      target: target ?? 'pending',
      kind: 'extensionNotice',
    }
  }
  if (outcome === 'torrents') return null
  if (outcome === 'pending') {
    return {
      tone: 'success',
      badge: '✓',
      title: 'Sent to Pending',
      detail: itemName,
      target: 'pending',
      kind: 'addedToPending',
    }
  }
  if (outcome === 'alreadyHere') {
    return {
      tone: 'info',
      badge: '✓',
      title: 'Already in Tsundoku',
      detail: itemName,
      target: target ?? 'pending',
      kind: 'extensionNotice',
    }
  }
  return {
    tone: 'warning',
    badge: '!',
    title: 'Nothing to download',
    detail: itemName,
    target: 'pending',
    kind: 'nothingToAdd',
  }
}

/**
 * Confirmation payload for a file host page's link copied as the page opened (`hostPages.js`).
 * @param {{ name: string, ok: boolean }} copied
 * @returns {ConfirmationToast}
 */
export function copiedLinkToast({ name, ok }) {
  return {
    tone: ok ? 'success' : 'error',
    badge: ok ? '✓' : '!',
    title: ok ? 'Link Copied' : "The link couldn't be copied",
    detail: name,
    target: 'pending',
    kind: 'extensionNotice',
  }
}

/**
 * Confirmation payload for a file host page's download that couldn't be started (`hostPages.js`).
 * @param {{ name: string }} page
 * @returns {ConfirmationToast}
 */
export function notStartedToast({ name }) {
  return {
    tone: 'warning',
    badge: '!',
    title: "The download didn't start. Click Download on the page.",
    detail: name,
    target: 'pending',
    kind: 'extensionNotice',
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
 * @returns {ConfirmationToast | null}
 */
export function streamToast({ name, ok, outcome, error, drm, drmSystem, noneDetected }) {
  const itemName = name || 'Video'
  if (drm) {
    return {
      tone: 'warning',
      badge: '!',
      title: drmSystem ? `DRM protected (${drmSystem})` : 'DRM protected — unsupported',
      detail: itemName,
      target: 'pending',
      kind: 'extensionNotice',
    }
  }
  if (noneDetected) {
    return {
      tone: 'warning',
      badge: '!',
      title: 'No video stream detected yet',
      detail: 'Start playing the video first, or use Send Page.',
      target: 'pending',
      kind: 'extensionNotice',
    }
  }
  return sendLinkToast({ name: itemName, ok: Boolean(ok), outcome, error })
}

/**
 * Routes a confirmation toast: prefers Tsundoku's unified stacking overlay when connected with Custom Notifications
 * enabled (skipping app-owned duplicates such as `AlreadyDownloaded`), otherwise falls back to the in-page toast and
 * finally the toolbar badge.
 * @param {ConfirmationToast | null} toast
 * @param {{
 *   confirmInPage: boolean,
 *   useAppOverlay: boolean,
 *   sendToAppOverlay: (payload: {
 *     tone: ToastTone,
 *     title: string,
 *     body: string,
 *     target: ToastTarget,
 *     kind: string,
 *   }) => Promise<boolean> | boolean,
 *   sendToPage: (toast: ConfirmationToast) => Promise<boolean> | boolean,
 *   flashBadge: (toast: ConfirmationToast) => void,
 * }} deps
 * @returns {Promise<'skipped' | 'appOwned' | 'overlay' | 'page' | 'badge'>}
 */
export async function deliverConfirmation(toast, deps) {
  if (!toast || !deps.confirmInPage) return 'skipped'
  if (deps.useAppOverlay) {
    if (toast.overlayOwnedByApp) return 'appOwned'
    const shownInOverlay = await deps.sendToAppOverlay({
      tone: toast.tone,
      title: toast.title,
      body: toast.detail || '',
      target: toast.target || 'pending',
      kind: toast.kind || 'extensionNotice',
    })
    if (shownInOverlay) return 'overlay'
  }
  const shownInPage = await deps.sendToPage(toast)
  if (shownInPage) return 'page'
  deps.flashBadge(toast)
  return 'badge'
}
