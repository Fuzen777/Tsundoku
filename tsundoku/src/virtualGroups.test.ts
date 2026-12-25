import { describe, expect, it } from "vitest"
import { NO_GROUP, type ItemGroup } from "./arrange"
import {
  activeStickyHeadings,
  chapterPlaceOf,
  flattenGroupedSections,
  virtualDropZonePosition,
  virtualEntrySpacing,
} from "./virtualGroups"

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

    const continuousMasonry = flattenGroupedSections({
      sections: [{ groups, grouped: false }],
      collapsed: new Set(),
      keyOf: (entry) => entry.id,
      perBlock: Number.POSITIVE_INFINITY,
    })
    expect(continuousMasonry).toHaveLength(1)
    expect(continuousMasonry[0]).toMatchObject({
      kind: "tiles",
      key: "tiles:s0:r0:masonry",
      items: [item(1), item(2), item(3), item(4), item(5)],
    })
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
    expect(chapterPlaceOf(entries, starts, 50, "/b", 32, true)).toBe(166)
    expect(chapterPlaceOf(entries, starts, 50, "/missing")).toBeNull()
    expect(virtualEntrySpacing(entries[0], 0)).toBe("pb-3")
    expect(virtualEntrySpacing(entries[2], 2)).toBe("pt-2 pb-3")
  })
})

describe("activeStickyHeadings", () => {
  it("tracks pinned top-level and nested headings with push offsets and respects folded groups", () => {
    const groups: ItemGroup<SampleItem>[] = [
      {
        key: "downloading",
        label: "Downloading",
        rank: 0,
        items: [item(1), item(2)],
        subgroups: [
          { key: "t1", label: "Tracker 1", rank: 0, items: [item(1)] },
          { key: "t2", label: "Tracker 2", rank: 1, items: [item(2)] },
        ],
      },
      {
        key: "seeding",
        label: "Seeding",
        rank: 1,
        items: [item(3)],
      },
      {
        key: "finished",
        label: "Finished",
        rank: 2,
        items: [item(4)],
      },
    ]

    const entries = flattenGroupedSections({
      sections: [{ groups, grouped: true }],
      collapsed: new Set(["/seeding"]),
      keyOf: (entry) => entry.id,
      perBlock: null,
    })
    // Entries:
    // 0: h:/downloading (start 0, pad 0)
    // 1: h:/downloading/t1 (start 44, pad 4 -> visual 48)
    // 2: r:1 (start 80)
    // 3: h:/downloading/t2 (start 160, pad 4 -> visual 164)
    // 4: r:2 (start 196)
    // 5: h:/seeding (start 280, pad 8 -> visual 288; folded!)
    // 6: h:/finished (start 328, pad 8 -> visual 336)
    // 7: r:4 (start 372)
    const starts = [0, 44, 80, 160, 196, 280, 328, 372]
    const total = 460
    const listTop = 50

    // Unscrolled: nothing pinned
    expect(activeStickyHeadings(entries, starts, total, listTop, 50, 0)).toEqual({
      top: null,
      topPush: 0,
      nested: null,
      nestedPush: 0,
    })

    // Scrolled into /downloading before /downloading/t1 reaches probeNested:
    const early = activeStickyHeadings(entries, starts, total, listTop, 60, 0)
    expect(early.top?.path).toBe("/downloading")
    expect(early.topPush).toBe(0)
    expect(early.nested).toBeNull()

    // Scrolled past /downloading/t1 (visual 48): probeTop = 50, probeNested = 82
    const insideT1 = activeStickyHeadings(entries, starts, total, listTop, 100, 0)
    expect(insideT1.top?.path).toBe("/downloading")
    expect(insideT1.nested?.path).toBe("/downloading/t1")
    expect(insideT1.nestedPush).toBe(0)

    // Nested push as /downloading/t2 (visual 164) approaches probeNested: scrollTop=198 -> probeTop=148, probeNested=180 -> wait test scrollTop=168 -> probeTop=118, probeNested=150 (dist = 14 < 28 -> push -14)
    const pushingNested = activeStickyHeadings(entries, starts, total, listTop, 168, 0)
    expect(pushingNested.nested?.path).toBe("/downloading/t1")
    expect(pushingNested.nestedPush).toBe(-14)

    // Compact stickyTop = 32: probeTop = 272 - 50 + 32 = 254 -> nextTopVisual = 288 -> dist=34 -> no push; at scrollTop=290 -> probeTop=272 -> dist=16 < 32 -> topPush=-16
    const pushingTopCompact = activeStickyHeadings(entries, starts, total, listTop, 290, 32)
    expect(pushingTopCompact.top?.path).toBe("/downloading")
    expect(pushingTopCompact.topPush).toBe(-16)

    // Over folded /seeding (visual 288..336): folded group never pins
    const overFolded = activeStickyHeadings(entries, starts, total, listTop, 350, 0)
    expect(overFolded.top).toBeNull()

    // Inside /finished (visual 336..460)
    const insideFinished = activeStickyHeadings(entries, starts, total, listTop, 400, 0)
    expect(insideFinished.top?.path).toBe("/finished")
    expect(insideFinished.nested).toBeNull()
  })

  it("propagates dropId onto headings, rows, tiles, and bundles with inner-over-outer precedence", () => {
    const groups: ItemGroup<SampleItem>[] = [
      {
        key: "rule:2",
        label: "Nat Geo",
        rank: 0,
        items: [item(1, null), item(2, "pkg:5")],
      },
      {
        key: "site:youtube",
        label: "youtube.com",
        rank: 1,
        items: [item(3, null)],
      },
    ]

    const rowEntries = flattenGroupedSections({
      sections: [{ groups, grouped: true }],
      collapsed: new Set(),
      keyOf: (entry) => entry.id,
      bundleKeyOf: (entry) => entry.source,
      keepSingle: (key) => key.startsWith("pkg:"),
      dropTargetId: (group, path) => (group.key.startsWith("rule:") ? path : undefined),
      bundleDropTargetId: (bundleKey) => (bundleKey === "pkg:5" ? "package-card:5" : undefined),
      perBlock: null,
    })

    expect(rowEntries.map((entry) => [entry.key, entry.dropId])).toEqual([
      ["heading:0:/rule:2", "/rule:2"],
      ["row:1", "/rule:2"],
      ["bundle:/rule:2/bundle:pkg:5", "package-card:5"],
      ["row:2", "package-card:5"],
      ["heading:0:/site:youtube", undefined],
      ["row:3", undefined],
    ])
    expect(rowEntries.map((_, index) => virtualDropZonePosition(rowEntries, index))).toEqual([
      "start",
      "end",
      "start",
      "end",
      undefined,
      undefined,
    ])

    const tileEntries = flattenGroupedSections({
      sections: [{ groups: [{ key: "", label: "", rank: 0, items: [item(10, "pkg:5"), item(11, null)] }], grouped: false }],
      collapsed: new Set(),
      keyOf: (entry) => entry.id,
      bundleKeyOf: (entry) => entry.source,
      keepSingle: (key) => key.startsWith("pkg:"),
      bundleDropTargetId: (bundleKey) => (bundleKey === "pkg:5" ? "package-card:5" : undefined),
      perBlock: 4,
    })
    expect(tileEntries.map((entry) => [entry.kind, entry.dropId])).toEqual([
      ["bundleHeader", "package-card:5"],
      ["tiles", "package-card:5"],
      ["tiles", undefined],
    ])
    expect(virtualDropZonePosition([{ dropId: "/only" }], 0)).toBe("single")
    expect(virtualDropZonePosition([{ dropId: "/a" }, { dropId: "/a" }, { dropId: "/a" }], 1)).toBe("middle")
  })
})
