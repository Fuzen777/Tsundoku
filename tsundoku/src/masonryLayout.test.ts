import { describe, expect, it } from "vitest"
import { layoutMasonry, pruneMasonryHeights, visibleMasonryPlacements } from "./masonryLayout"

interface TestItem {
  id: number
  ratio: number
}

describe("layoutMasonry", () => {
  it("packs continuously into the shortest column without horizontal block seams", () => {
    const items: TestItem[] = [
      { id: 1, ratio: 0.5 }, // tall in col 0 (h = 200)
      { id: 2, ratio: 2 }, // short in col 1 (h = 50)
      { id: 3, ratio: 1 }, // square in col 2 (h = 100)
      { id: 4, ratio: 1 }, // goes into shortest col 1 (top = 58), NOT forced into a new row below col 0
      { id: 5, ratio: 1 }, // goes into col 2 (top = 108)
    ]
    // 3 columns at size 1 (min 88px): width = 88*3 + 8*2 = 280 -> tileWidth = 88 -> test width = 316 gives 100px tiles.
    const layout = layoutMasonry({
      items,
      width: 316,
      size: 1,
      gap: 8,
      keyOf: (item) => item.id,
      measuredHeights: new Map(),
      estimateHeight: (item, tw) => tw / item.ratio,
    })

    expect(layout.columns).toBe(3)
    expect(layout.tileWidth).toBe(100)
    expect(layout.placements.map((p) => ({ id: p.key, col: p.column, top: p.top, bottom: p.bottom }))).toEqual([
      { id: 1, col: 0, top: 0, bottom: 200 },
      { id: 2, col: 1, top: 0, bottom: 50 },
      { id: 3, col: 2, top: 0, bottom: 100 },
      { id: 4, col: 1, top: 58, bottom: 158 },
      { id: 5, col: 2, top: 108, bottom: 208 },
    ])
    expect(layout.totalHeight).toBe(208)
  })

  it("prefers measured heights over estimates and breaks equal ties left to right", () => {
    const items: TestItem[] = [
      { id: 1, ratio: 1 },
      { id: 2, ratio: 1 },
      { id: 3, ratio: 1 },
    ]
    const layout = layoutMasonry({
      items,
      width: 208,
      size: 1,
      gap: 8,
      keyOf: (item) => item.id,
      measuredHeights: new Map([["1", 120]]),
      estimateHeight: () => 80,
    })

    expect(layout.columns).toBe(2)
    expect(layout.placements[0].height).toBe(120)
    expect(layout.placements[1]).toMatchObject({ column: 1, top: 0, height: 80 })
    expect(layout.placements[2]).toMatchObject({ column: 1, top: 88, height: 80 })
  })

  it("windows visible tiles cleanly while preserving original index order", () => {
    const items: TestItem[] = Array.from({ length: 12 }, (_, index) => ({
      id: index + 1,
      ratio: index % 3 === 0 ? 0.5 : 1.5,
    }))
    const layout = layoutMasonry({
      items,
      width: 316,
      size: 1,
      gap: 8,
      keyOf: (item) => item.id,
      measuredHeights: new Map(),
      estimateHeight: (item, tw) => tw / item.ratio,
    })

    const visible = visibleMasonryPlacements(layout.placements, 200, 420)
    expect(visible.length).toBeGreaterThan(0)
    expect(visible.length).toBeLessThan(layout.placements.length)
    for (const p of visible) {
      expect(p.bottom).toBeGreaterThanOrEqual(200)
      expect(p.top).toBeLessThanOrEqual(420)
    }
    expect(visible.map((p) => p.index)).toEqual([...visible].map((p) => p.index).sort((a, b) => a - b))
  })

  it("prunes stale measured heights only when inactive keys exist", () => {
    const map = new Map([
      ["1", 100],
      ["2", 120],
    ])
    expect(pruneMasonryHeights(map, [1, 2, 3])).toBe(map)
    const pruned = pruneMasonryHeights(map, [2])
    expect(pruned).not.toBe(map)
    expect([...pruned.entries()]).toEqual([["2", 120]])
  })
})
