import { computeRangeKeys } from "./marqueeSelection"

/** Selection state for the Torrents view (Explorer/qBittorrent-style single/modifier/range selection). */
export interface TorrentSelectionState {
  ids: ReadonlySet<number>
  detailsId: number | null
  anchorId: number | null
}

/** Keyboard event shape for pure shortcut tests (matches Windows `VK_A = 0x41` on split layouts). */
export interface TorrentKeyPress {
  key: string
  keyCode?: number
  ctrlKey: boolean
  altKey: boolean
  shiftKey: boolean
  metaKey: boolean
}

export interface ClickTorrentRowOptions {
  ctrl: boolean
  shift: boolean
  orderedIds: readonly number[]
}

/** Empty selection with no open Details panel or range anchor. */
export function clearTorrentSelection(): TorrentSelectionState {
  return { ids: new Set(), detailsId: null, anchorId: null }
}

/** Returns the sole selected torrent ID so Details stays open for 1 selection and switches to Batch for 2+. */
export function syncDetailsForSelection(ids: ReadonlySet<number>): number | null {
  if (ids.size !== 1) return null
  const [only] = ids
  return only ?? null
}

/** Applies a plain, Ctrl/Meta, or Shift click on a torrent row card. */
export function clickTorrentRow(
  state: TorrentSelectionState,
  id: number,
  options: ClickTorrentRowOptions,
): TorrentSelectionState {
  if (options.shift) {
    const orderedKeys = options.orderedIds.map(String)
    const anchor = state.anchorId !== null && options.orderedIds.includes(state.anchorId) ? state.anchorId : id
    const rangeIds = computeRangeKeys(orderedKeys, String(anchor), String(id)).map(Number)
    const nextIds = options.ctrl ? new Set(state.ids) : new Set<number>()
    for (const rangeId of rangeIds) nextIds.add(rangeId)
    return {
      ids: nextIds,
      detailsId: syncDetailsForSelection(nextIds),
      anchorId: anchor,
    }
  }

  if (options.ctrl) {
    const nextIds = new Set(state.ids)
    if (nextIds.has(id)) nextIds.delete(id)
    else nextIds.add(id)
    return {
      ids: nextIds,
      detailsId: syncDetailsForSelection(nextIds),
      anchorId: id,
    }
  }

  if (state.ids.size === 1 && state.ids.has(id)) {
    if (state.detailsId === id) return clearTorrentSelection()
    return { ids: new Set([id]), detailsId: id, anchorId: id }
  }

  return { ids: new Set([id]), detailsId: id, anchorId: id }
}

/** Applies a marquee drag-box commit and syncs Details / Batch panel and shared anchor. */
export function applyTorrentMarquee(
  state: TorrentSelectionState,
  committedIds: readonly number[],
  on: boolean,
  lastTouchedId: number | null,
): TorrentSelectionState {
  const nextIds = new Set(state.ids)
  for (const id of committedIds) {
    if (on) nextIds.add(id)
    else nextIds.delete(id)
  }
  return {
    ids: nextIds,
    detailsId: syncDetailsForSelection(nextIds),
    anchorId: lastTouchedId ?? state.anchorId,
  }
}

/** Adds or removes all torrents in a group from selection and syncs Details / Batch panel. */
export function toggleTorrentGroupSelection(
  state: TorrentSelectionState,
  groupIds: readonly number[],
  on: boolean,
): TorrentSelectionState {
  const nextIds = new Set(state.ids)
  for (const id of groupIds) {
    if (on) nextIds.add(id)
    else nextIds.delete(id)
  }
  const anchorId = on
    ? (state.anchorId !== null && nextIds.has(state.anchorId) ? state.anchorId : (groupIds[0] ?? null))
    : state.anchorId !== null && nextIds.has(state.anchorId)
      ? state.anchorId
      : null
  return {
    ids: nextIds,
    detailsId: syncDetailsForSelection(nextIds),
    anchorId,
  }
}

/** Selects all currently shown torrents (opening Details when only 1 is shown, else Batch panel). */
export function selectAllTorrents(shownIds: readonly number[]): TorrentSelectionState {
  const nextIds = new Set(shownIds)
  return {
    ids: nextIds,
    detailsId: syncDetailsForSelection(nextIds),
    anchorId: shownIds[0] ?? null,
  }
}

/** Drops IDs that are no longer visible under the active filter/search without clearing remaining ones. */
export function reconcileTorrentSelection(
  state: TorrentSelectionState,
  visibleIds: readonly number[],
): TorrentSelectionState {
  const visible = new Set(visibleIds)
  const nextIds = new Set<number>()
  for (const id of state.ids) {
    if (visible.has(id)) nextIds.add(id)
  }
  const detailsId = state.detailsId !== null && visible.has(state.detailsId) ? state.detailsId : null
  const anchorId = state.anchorId !== null && visible.has(state.anchorId) ? state.anchorId : null
  return { ids: nextIds, detailsId, anchorId }
}

/** Whether a key press is `Ctrl+A` (prioritizing Windows `VK_A = 0x41` for split layouts like `BÉPO azerty-ctrl`). */
export function isTorrentSelectAllKey(press: TorrentKeyPress): boolean {
  if (!press.ctrlKey || press.altKey || press.metaKey || press.shiftKey) return false
  if (press.keyCode === 0x41) return true
  return press.key.toLowerCase() === "a"
}

/** Whether a key press is bare `Escape`. */
export function isTorrentEscapeKey(press: TorrentKeyPress): boolean {
  return press.key === "Escape" && !press.ctrlKey && !press.altKey && !press.metaKey && !press.shiftKey
}
