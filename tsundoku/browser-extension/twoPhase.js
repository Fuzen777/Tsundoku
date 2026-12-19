// Pure two-phase browser hand-over helpers shared by `handover.js` and Vitest tests.

/** How long a direct download's headers are held for Tsundoku's answer in Take mode. */
export const HOLD_MS = 3000
/** How long a redirected download's headers are held in Take mode. */
export const REDIRECT_HOLD_MS = 6000
/** How long Tsundoku has to answer in Phase 2 (or when nothing is held for it) before timing out. */
export const LATE_TAKE_MS = 30_000
/** How long Tsundoku has to answer when nothing is held at headers (`via: 'downloads'` or Look mode). */
export const ANSWER_MS = LATE_TAKE_MS
/** How long recent header offers remain matchable by `downloads.onCreated` / `downloads.onChanged`. */
export const RECENT_HEADER_MS = 35_000
/** How long Phase 2 waits for `downloads.onCreated` if Tsundoku replies right as Phase 1 releases headers. */
export const DOWNLOAD_CREATE_WAIT_MS = 2000

/**
 * Tracks browser downloads spawned after a header-held download resumes into Phase 2, resolving waiters if
 * `downloads.onCreated` arrives milliseconds after Tsundoku's `offer` reply.
 * @param {{ maxEntries?: number }} [options]
 */
export function createHeaderDownloadTracker({ maxEntries = 300 } = {}) {
  /** @type {Map<string, { downloadId: number | null, state: string | null, error: string | null, filename: string | null, fileSize: number | null, waiters: Set<(entry: any) => void> }>} */
  const entries = new Map()

  function trimEntries() {
    while (entries.size > maxEntries) {
      const oldestKey = entries.keys().next().value
      if (oldestKey === undefined) break
      const oldest = entries.get(oldestKey)
      entries.delete(oldestKey)
      if (oldest) resolveWaiters(oldest, null)
    }
  }

  function resolveWaiters(entry, value) {
    if (entry.waiters.size === 0) return
    const pending = [...entry.waiters]
    entry.waiters.clear()
    for (const resolve of pending) resolve(value)
  }

  function snapshot(entry) {
    if (!entry || entry.downloadId === null) return null
    return {
      downloadId: entry.downloadId,
      state: entry.state,
      error: entry.error,
      filename: entry.filename,
      fileSize: entry.fileSize,
    }
  }

  function ensureEntry(offerId) {
    let entry = entries.get(offerId)
    if (!entry) {
      entry = {
        downloadId: null,
        state: null,
        error: null,
        filename: null,
        fileSize: null,
        waiters: new Set(),
      }
      entries.set(offerId, entry)
      trimEntries()
    }
    return entry
  }

  return {
    track(offerId) {
      ensureEntry(offerId)
    },

    noteCreated(offerId, item) {
      if (!offerId || !item || typeof item.id !== 'number') return
      const entry = ensureEntry(offerId)
      entry.downloadId = item.id
      entry.state = item.state ?? 'in_progress'
      entry.error = item.error ?? null
      entry.filename = item.filename || entry.filename
      entry.fileSize = typeof item.fileSize === 'number' ? item.fileSize : entry.fileSize
      resolveWaiters(entry, snapshot(entry))
    },

    noteChanged(offerId, delta, item) {
      if (!offerId) return
      const entry = entries.get(offerId)
      if (!entry) return
      const downloadId = typeof item?.id === 'number' ? item.id : delta?.id
      if (typeof downloadId === 'number') entry.downloadId = downloadId
      if (delta?.state?.current) entry.state = delta.state.current
      else if (item?.state) entry.state = item.state
      if (item?.error !== undefined) entry.error = item.error ?? null
      if (item?.filename) entry.filename = item.filename
      if (typeof item?.fileSize === 'number') entry.fileSize = item.fileSize
      if (entry.downloadId !== null) resolveWaiters(entry, snapshot(entry))
    },

    get(offerId) {
      return snapshot(entries.get(offerId))
    },

    waitForDownload(offerId, timeoutMs = DOWNLOAD_CREATE_WAIT_MS) {
      const entry = entries.get(offerId)
      if (!entry) return Promise.resolve(null)
      const current = snapshot(entry)
      if (current) return Promise.resolve(current)
      return new Promise((resolve) => {
        let timer = null
        const finish = (value) => {
          if (timer !== null) clearTimeout(timer)
          entry.waiters.delete(finish)
          resolve(value)
        }
        timer = setTimeout(() => finish(snapshot(entry)), timeoutMs)
        entry.waiters.add(finish)
      })
    },

    forget(offerId) {
      const entry = entries.get(offerId)
      if (!entry) return
      entries.delete(offerId)
      resolveWaiters(entry, null)
    },
  }
}

/**
 * Runs Tsundoku's two-phase Take decision on `onHeadersReceived`:
 * - Phase 1 waits up to `holdMs`. If Tsundoku answers in time, `onPhase1Result(verdict, cancelAtHeaders)` runs
 *   immediately and `phase2` resolves right away.
 * - If `holdMs` elapses first, headers are released cleanly (`cancelAtHeaders: false`) with zero warning toast, while
 *   `verdictPromise` keeps running in Phase 2 to take (`onPhase2Take`) or settle quietly (`onPhase2Settled`).
 * @param {{
 *   offer: { id: string },
 *   holdMs: number,
 *   verdictPromise: Promise<any>,
 *   onPhase1Result: (verdict: any, cancelAtHeaders: boolean) => Promise<void> | void,
 *   onPhase2Take: (offer: any, verdict: any) => Promise<any>,
 *   onPhase2Settled: (verdict: any, outcome: any) => Promise<void> | void,
 *   isAlreadyAdopted?: (offerId: string) => boolean,
 * }} params
 */
export async function runTwoPhaseHeaderTake({
  offer,
  holdMs,
  verdictPromise,
  onPhase1Result,
  onPhase2Take,
  onPhase2Settled,
  isAlreadyAdopted,
}) {
  let holdTimer = null
  const raceResult = await Promise.race([
    verdictPromise.then((verdict) => ({ kind: 'verdict', verdict })),
    new Promise((resolve) => {
      holdTimer = setTimeout(() => resolve({ kind: 'holdExpired' }), holdMs)
    }),
  ])

  if (raceResult.kind === 'verdict') {
    if (holdTimer !== null) clearTimeout(holdTimer)
    const verdict = raceResult.verdict
    const cancelAtHeaders = verdict?.take === true && verdict?.match === true
    await onPhase1Result(verdict, cancelAtHeaders)
    return { phase: 1, cancelAtHeaders, phase2: Promise.resolve() }
  }

  const phase2 = verdictPromise.then(async (verdict) => {
    if (isAlreadyAdopted?.(offer.id)) {
      await onPhase2Settled(verdict, { cancelled: false, alreadyAdopted: true })
      return
    }
    const outcome =
      verdict?.take === true && verdict?.match === true
        ? await onPhase2Take(offer, verdict)
        : { cancelled: false }
    await onPhase2Settled(verdict, outcome)
  })

  return { phase: 2, cancelAtHeaders: false, phase2 }
}

/** Returns true when another browser extension initiated the download (`downloadItem.byExtensionId`). */
export function isExtensionInitiatedDownload(item) {
  return typeof item?.byExtensionId === 'string' && item.byExtensionId.trim().length > 0
}

/**
 * Classifies an in-browser download item before cancelling it in Phase 2 / `via: 'downloads'`.
 * @param {any} latest
 * @param {{ isPickedFolder?: ((filePath: string) => Promise<boolean> | boolean) | null }} [options]
 */
export async function classifyBrowserDownload(latest, { isPickedFolder = null } = {}) {
  if (!latest) return { action: 'leave', outcome: { cancelled: false } }
  if (isExtensionInitiatedDownload(latest)) {
    return { action: 'leave', outcome: { cancelled: false, byExtension: true } }
  }
  if (latest.state === 'in_progress') {
    if (isPickedFolder && latest.filename && (await isPickedFolder(latest.filename))) {
      return { action: 'leave', outcome: { cancelled: false, pickedFolder: true } }
    }
    return { action: 'cancel', outcome: { cancelled: true } }
  }
  if (latest.state === 'complete') {
    return {
      action: 'adopt',
      outcome: {
        cancelled: false,
        browserFinished: true,
        path: latest.filename || null,
        bytes: latest.fileSize,
        downloadId: latest.id,
      },
    }
  }
  if (latest.state === 'interrupted' && latest.error === 'USER_CANCELED') {
    return { action: 'leave', outcome: { cancelled: false, userCancelled: true } }
  }
  return { action: 'leave', outcome: { cancelled: false } }
}

/**
 * Only success/duplicate-caught notifications suppress a subsequent `"Adopted by Tsundoku"` toast; warning or error
 * `"Left to the browser"` toasts must never mask a later adoption confirmation.
 * @param {{ tone?: string } | null} toast
 * @param {{ taken?: boolean, duplicate?: boolean, browserFinished?: boolean, verdict?: { take?: boolean, match?: boolean } | null }} context
 * @returns {boolean}
 */
export function isSuccessNotification(toast, { taken = false, duplicate = false, browserFinished = false, verdict = null } = {}) {
  if (!toast) return false
  if (toast.tone === 'success') return true
  const adoptedOrTaken = taken || (browserFinished && verdict?.take === true && verdict?.match === true)
  return Boolean(adoptedOrTaken && duplicate)
}

/**
 * Whether an incoming `"adopted"` confirmation for `offerId` should be suppressed because a success/duplicate toast
 * already announced taking it. Consumes the suppression flag if present.
 * @param {string} offerId
 * @param {Set<string>} notifiedSuccessOffers
 * @returns {boolean}
 */
export function shouldSuppressAdoptedToast(offerId, notifiedSuccessOffers) {
  return notifiedSuccessOffers.delete(offerId)
}

/**
 * Updates popup `records` in place when an offer is later adopted by Tsundoku (avoiding a stale `"left to the
 * browser"` line), or appends a new `adopted` record if none exists yet.
 * @param {Array<Record<string, any>>} records
 * @param {{ offerId: string, name?: string | null, duplicate?: boolean, at?: number, maxRecords?: number }} details
 * @returns {Array<Record<string, any>>}
 */
export function upsertAdoptedRecord(records, { offerId, name = null, duplicate = false, at = Date.now(), maxRecords = 60 }) {
  const index = records.findIndex((entry) => entry.offerId === offerId)
  if (index >= 0) {
    const existing = records[index]
    const updated = {
      ...existing,
      at,
      kind: 'adopted',
      offerId,
      name: name || existing.name,
      duplicate: Boolean(duplicate),
    }
    return [...records.slice(0, index), updated, ...records.slice(index + 1)]
  }
  return [...records, { at, kind: 'adopted', offerId, name, duplicate: Boolean(duplicate) }].slice(-maxRecords)
}
