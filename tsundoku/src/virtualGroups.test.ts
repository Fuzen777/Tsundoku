import { describe, expect, it } from "vitest"
import { NO_GROUP, type ItemGroup } from "./arrange"
import { chapterPlaceOf, flattenGroupedSections, virtualEntrySpacing } from "./virtualGroups"

interface SampleItem {
  id: number
  source: string | null
}

function item(id: number, source: string | null = null): SampleItem {
  return { id, source }
}

describe("flattenGroupedSections", () => {
  it("flattens ungrouped items as rows or tile blocks keyed by perBlock", () => {
    const groups: ItemGroup<SampleItem>[] = [
      { key: "", label: "", rank: 0, items: [item(1), item(2), item(3), item(4), item(5)] },
    ]

    const rowEntries = flattenGroupedSections({
      sections: [{ groups, grouped: false }],
      collapsed: new Set(),
      keyOf: (entry) => entry.id,
      perBlock: null,
    })
    expect(rowEntries.map((entry) => entry.key)).toEqual(["row:1", "row:2", "row:3", "row:4", "row:5"])

    const tileEntries4 = flattenGroupedSections({
      sections: [{ groups, grouped: false }],
      collapsed: new Set(),
      keyOf: (entry) => entry.id,
      perBlock: 4,
    })
    expect(tileEntries4).toHaveLength(2)
    expect(tileEntries4.map((entry) => (entry.kind === "tiles" ? entry.items.map((x) => x.id) : []))).toEqual([
      [1, 2, 3, 4],
      [5],
    ])

    const tileEntries2 = flattenGroupedSections({
      sections: [{ groups, grouped: false }],
      collapsed: new Set(),
      keyOf: (entry) => entry.id,
      perBlock: 2,
    })
    expect(tileEntries2[0].key).not.toBe(tileEntries4[0].key)
  })

  it("handles 2-level nested groups, NO_GROUP, and folded groups", () => {
    const groups: ItemGroup<SampleItem>[] = [
      {
        key: "waiting",
        label: "Waiting",
        rank: 0,
        items: [item(1), item(2), item(3)],
        subgroups: [
          { ...NO_GROUP, items: [item(1)] },
          { key: "youtube", label: "YouTube", rank: 0, items: [item(2)] },
          { key: "vimeo", label: "Vimeo", rank: 1, items: [item(3)] },
        ],
      },
    ]

    const entries = flattenGroupedSections({
      sections: [{ groups, grouped: true }],
      collapsed: new Set(["/waiting/vimeo"]),
      keyOf: (entry) => entry.id,
      perBlock: null,
    })

    expect(
      entries.map((entry) =>
        entry.kind === "heading" ? `h:${entry.path}:${entry.nested}` : `r:${entry.kind === "row" ? entry.item.id : ""}`,
      ),
    ).toEqual(["h:/waiting:false", "r:1", "h:/waiting/youtube:true", "r:2", "h:/waiting/vimeo:true"])
  })

  it("bundles sources with 2+ items globally while keeping 1-item sources unbundled", () => {
    const groups: ItemGroup<SampleItem>[] = [
      {
        key: "running",
        label: "Running",
        rank: 0,
        items: [item(1, "chA"), item(2, "solo")],
      },
      {
        key: "waiting",
        label: "Waiting",
        rank: 1,
        items: [item(3, "chA")],
      },
    ]

    const entries = flattenGroupedSections({
      sections: [{ groups, grouped: true }],
      collapsed: new Set(),
      keyOf: (entry) => entry.id,
      bundleKeyOf: (entry) => entry.source,
      perBlock: null,
    })

    expect(
      entries.map((entry) => {
        if (entry.kind === "heading") return `h:${entry.path}`
        if (entry.kind === "bundleHeader") return `bh:${entry.bundleKey}:${entry.items.length}`
        if (entry.kind === "row") return `r:${entry.item.id}:${entry.inBundle}:${entry.bundleLast}`
        return ""
      }),
    ).toEqual(["h:/running", "bh:chA:1", "r:1:true:true", "r:2:false:false", "h:/waiting", "bh:chA:1", "r:3:true:true"])
  })

  it("computes chapter offsets and spacing cleanly", () => {
    const groups: ItemGroup<SampleItem>[] = [
      { key: "a", label: "A", rank: 0, items: [item(1)] },
      { key: "b", label: "B", rank: 1, items: [item(2)] },
    ]
    const entries = flattenGroupedSections({
      sections: [{ groups, grouped: true }],
      collapsed: new Set(),
      keyOf: (entry) => entry.id,
      perBlock: null,
    })
    const starts = [0, 40, 140, 180]
    expect(chapterPlaceOf(entries, starts, 50, "/b")).toBe(190)
    expect(chapterPlaceOf(entries, starts, 50, "/missing")).toBeNull()
    expect(virtualEntrySpacing(entries[0], 0)).toBe("pb-3")
    expect(virtualEntrySpacing(entries[2], 2)).toBe("pt-2 pb-3")
  })
})
