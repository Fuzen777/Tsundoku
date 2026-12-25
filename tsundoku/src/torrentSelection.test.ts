import { describe, expect, it } from "vitest"
import { TORRENT_COLUMNS } from "./components/TorrentRowParts"
import {
  applyTorrentMarquee,
  clearTorrentSelection,
  clickTorrentRow,
  isTorrentEscapeKey,
  isTorrentSelectAllKey,
  reconcileTorrentSelection,
  selectAllTorrents,
  toggleTorrentGroupSelection,
} from "./torrentSelection"

const ORDER = [10, 20, 30, 40, 50]

describe("torrentSelection state machine", () => {
  it("handles plain click, click-again toggle, reopen after Details close, and narrowing multi-select", () => {
    const empty = clearTorrentSelection()
    const single = clickTorrentRow(empty, 20, { ctrl: false, shift: false, orderedIds: ORDER })
    expect([...single.ids]).toEqual([20])
    expect(single.detailsId).toBe(20)
    expect(single.anchorId).toBe(20)

    // Plain click on sole selected row while Details open deselects and closes Details.
    const cleared = clickTorrentRow(single, 20, { ctrl: false, shift: false, orderedIds: ORDER })
    expect(cleared.ids.size).toBe(0)
    expect(cleared.detailsId).toBeNull()
    expect(cleared.anchorId).toBeNull()

    // Plain click on sole selected row while Details was closed via X reopens Details.
    const reopened = clickTorrentRow({ ...single, detailsId: null }, 20, {
      ctrl: false,
      shift: false,
      orderedIds: ORDER,
    })
    expect([...reopened.ids]).toEqual([20])
    expect(reopened.detailsId).toBe(20)

    // Plain click on one of 2+ selected rows narrows selection to that row and opens Details.
    const multi = { ids: new Set([10, 20, 30]), detailsId: null, anchorId: 10 }
    const narrowed = clickTorrentRow(multi, 20, { ctrl: false, shift: false, orderedIds: ORDER })
    expect([...narrowed.ids]).toEqual([20])
    expect(narrowed.detailsId).toBe(20)
    expect(narrowed.anchorId).toBe(20)
  })

  it("handles Ctrl+click toggles and transitions cleanly between Details and Batch panel", () => {
    let state = clickTorrentRow(clearTorrentSelection(), 10, { ctrl: true, shift: false, orderedIds: ORDER })
    expect([...state.ids]).toEqual([10])
    expect(state.detailsId).toBe(10)

    state = clickTorrentRow(state, 30, { ctrl: true, shift: false, orderedIds: ORDER })
    expect([...state.ids]).toEqual([10, 30])
    expect(state.detailsId).toBeNull()
    expect(state.anchorId).toBe(30)

    state = clickTorrentRow(state, 10, { ctrl: true, shift: false, orderedIds: ORDER })
    expect([...state.ids]).toEqual([30])
    expect(state.detailsId).toBe(30)

    state = clickTorrentRow(state, 30, { ctrl: true, shift: false, orderedIds: ORDER })
    expect(state.ids.size).toBe(0)
    expect(state.detailsId).toBeNull()
  })

  it("handles Shift+click contiguous range selection (forward, backward, and Ctrl+Shift additive)", () => {
    const start = clickTorrentRow(clearTorrentSelection(), 20, { ctrl: false, shift: false, orderedIds: ORDER })
    const forward = clickTorrentRow(start, 40, { ctrl: false, shift: true, orderedIds: ORDER })
    expect([...forward.ids]).toEqual([20, 30, 40])
    expect(forward.detailsId).toBeNull()
    expect(forward.anchorId).toBe(20)

    const backward = clickTorrentRow(forward, 10, { ctrl: false, shift: true, orderedIds: ORDER })
    expect([...backward.ids]).toEqual([10, 20])
    expect(backward.detailsId).toBeNull()
    expect(backward.anchorId).toBe(20)

    const additive = clickTorrentRow(forward, 50, { ctrl: true, shift: true, orderedIds: ORDER })
    expect([...additive.ids]).toEqual([20, 30, 40, 50])
    expect(additive.detailsId).toBeNull()

    // Range of 1 opens Details.
    const singleRange = clickTorrentRow(start, 20, { ctrl: false, shift: true, orderedIds: ORDER })
    expect([...singleRange.ids]).toEqual([20])
    expect(singleRange.detailsId).toBe(20)
  })

  it("syncs marquee commits, group toggles, Select All, and filter reconciliation", () => {
    const afterOne = applyTorrentMarquee(clearTorrentSelection(), [30], true, 30)
    expect([...afterOne.ids]).toEqual([30])
    expect(afterOne.detailsId).toBe(30)
    expect(afterOne.anchorId).toBe(30)

    const afterMany = applyTorrentMarquee(afterOne, [40, 50], true, 50)
    expect([...afterMany.ids]).toEqual([30, 40, 50])
    expect(afterMany.detailsId).toBeNull()
    expect(afterMany.anchorId).toBe(50)

    const afterGroupDeselect = toggleTorrentGroupSelection(afterMany, [30, 40], false)
    expect([...afterGroupDeselect.ids]).toEqual([50])
    expect(afterGroupDeselect.detailsId).toBe(50)

    const allMany = selectAllTorrents(ORDER)
    expect(allMany.ids.size).toBe(5)
    expect(allMany.detailsId).toBeNull()

    const allOne = selectAllTorrents([40])
    expect([...allOne.ids]).toEqual([40])
    expect(allOne.detailsId).toBe(40)

    const reconciled = reconcileTorrentSelection(allMany, [20, 40])
    expect([...reconciled.ids]).toEqual([20, 40])
    expect(reconciled.anchorId).toBeNull()
  })

  it("matches Ctrl+A via VK_A and key letter while rejecting AltGr/Shift/Meta, and checks Compact columns", () => {
    // Windows split-layout driver (e.g. BÉPO azerty-ctrl) reports keyCode 0x41 even if event.key differs.
    expect(
      isTorrentSelectAllKey({ key: "q", keyCode: 0x41, ctrlKey: true, altKey: false, shiftKey: false, metaKey: false }),
    ).toBe(true)
    expect(
      isTorrentSelectAllKey({ key: "a", ctrlKey: true, altKey: false, shiftKey: false, metaKey: false }),
    ).toBe(true)
    expect(
      isTorrentSelectAllKey({ key: "a", keyCode: 0x41, ctrlKey: true, altKey: true, shiftKey: false, metaKey: false }),
    ).toBe(false)
    expect(
      isTorrentSelectAllKey({ key: "a", keyCode: 0x41, ctrlKey: true, altKey: false, shiftKey: true, metaKey: false }),
    ).toBe(false)
    expect(
      isTorrentEscapeKey({ key: "Escape", ctrlKey: false, altKey: false, shiftKey: false, metaKey: false }),
    ).toBe(true)

    // Compact grid omits the leading 16px checkbox column and uses progressive @4xl / @6xl tiers.
    expect(TORRENT_COLUMNS).not.toContain("16px_8px")
    expect(TORRENT_COLUMNS).toContain("grid-cols-[8px_16px_36px_minmax(0,1fr)_80px_112px_72px_178px]")
    expect(TORRENT_COLUMNS).toContain(
      "@4xl:grid-cols-[8px_16px_36px_minmax(0,1fr)_80px_112px_72px_68px_56px_178px]",
    )
    expect(TORRENT_COLUMNS).toContain(
      "@6xl:grid-cols-[8px_16px_36px_minmax(0,1fr)_80px_112px_72px_72px_68px_76px_56px_178px]",
    )
  })
})
