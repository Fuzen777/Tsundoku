import { describe, expect, it, vi } from "vitest"
import type { HistoryVideo } from "./bindings/HistoryVideo"
import {
  formatHistorySizeSummary,
  historyBatchMenuItems,
  historyChapters,
  historyEntries,
  historyExportButtonLabel,
  historyExportFilename,
  historyGroups,
  storageBarPercents,
} from "./historyList"

/** Stand-ins: only their IDs matter here. */
function videos(count: number, from = 1): HistoryVideo[] {
  return Array.from({ length: count }, (_, index) => ({ id: from + index }) as HistoryVideo)
}

const counts = [
  { key: "youtube", label: "youtube.com", count: 3 },
  { key: "vimeo", label: "vimeo.com", count: 2 },
  { key: "x", label: "x.com", count: 4 },
]

describe("the history's groups", () => {
  it("start where the ones before them end", () => {
    const groups = historyGroups("site", counts)
    expect(groups.map(({ key, label, start, count }) => ({ key, label, start, count }))).toEqual([
      { key: "site:youtube", label: "youtube.com", start: 0, count: 3 },
      { key: "site:vimeo", label: "vimeo.com", start: 3, count: 2 },
      { key: "site:x", label: "x.com", start: 5, count: 4 },
    ])
  })

  it("name folders by their path, with their own name in the sidebar, a drive's with its separator", () => {
    const [videosFolder, drive] = historyGroups("destination", [
      { key: "d:\\videos\\zed", label: "D:\\Videos\\Zed", count: 1 },
      { key: "e:", label: "E:", count: 1 },
    ])
    expect(videosFolder).toMatchObject({ label: "D:\\Videos\\Zed", folder: true, chapter: "Zed" })
    expect(drive).toMatchObject({ label: "E:\\", chapter: "E:" })
  })

  it("name the videos without an uploader, and months in words", () => {
    expect(historyGroups("uploader", [{ key: null, label: null, count: 2 }])[0]).toMatchObject({
      key: "no-uploader",
      label: "No Uploader",
    })
    expect(historyGroups("month", [{ key: "2026-11", label: "2026-11", count: 2 }])[0].label).toMatch(/2026/)
  })

  it("are the sidebar's chapters, with their counts", () => {
    expect(historyChapters(historyGroups("site", counts))[1]).toEqual({
      id: "/site:vimeo",
      title: "vimeo.com",
      hint: "vimeo.com",
      count: 2,
    })
  })
})

describe("the history's entries", () => {
  const groups = historyGroups("site", counts)
  const kinds = (entries: ReturnType<typeof historyEntries>) =>
    entries.map((entry) => (entry.kind === "heading" ? entry.chapter : entry.kind === "row" ? entry.video.id : entry.key))

  it("are a row a video ungrouped", () => {
    expect(kinds(historyEntries({ videos: videos(3), groups: null, folded: new Set(), perBlock: null }))).toEqual([
      1, 2, 3,
    ])
  })

  it("head each group read, and stop at the first group not read whole", () => {
    const entries = historyEntries({ videos: videos(4), groups, folded: new Set(), perBlock: null })
    expect(kinds(entries)).toEqual(["/site:youtube", 1, 2, 3, "/site:vimeo", 4])
  })

  it("leave a folded group's videos out, keeping its heading", () => {
    const entries = historyEntries({ videos: videos(9), groups, folded: new Set(["/site:vimeo"]), perBlock: null })
    expect(kinds(entries)).toEqual(["/site:youtube", 1, 2, 3, "/site:vimeo", "/site:x", 6, 7, 8, 9])
  })

  it("show no heading for a group whose first video isn't read yet", () => {
    const entries = historyEntries({ videos: videos(3), groups, folded: new Set(), perBlock: null })
    expect(kinds(entries)).toEqual(["/site:youtube", 1, 2, 3])
  })

  it("put pictures in blocks within each group, named by their place", () => {
    const entries = historyEntries({ videos: videos(9), groups, folded: new Set(), perBlock: 2 })
    expect(kinds(entries)).toEqual([
      "/site:youtube",
      "tiles:site:youtube:0:2",
      "tiles:site:youtube:1:2",
      "/site:vimeo",
      "tiles:site:vimeo:0:2",
      "/site:x",
      "tiles:site:x:0:2",
      "tiles:site:x:1:2",
    ])
    const last = entries.at(-1)
    expect(last?.kind === "tiles" && last.videos.map((video) => video.id)).toEqual([8, 9])
  })

  it("emits a single continuous tile run per group for Masonry", () => {
    const entries = historyEntries({ videos: videos(9), groups, folded: new Set(), perBlock: Number.POSITIVE_INFINITY })
    expect(kinds(entries)).toEqual([
      "/site:youtube",
      "tiles:site:youtube:masonry",
      "/site:vimeo",
      "tiles:site:vimeo:masonry",
      "/site:x",
      "tiles:site:x:masonry",
    ])
  })
})

describe("historyBatchMenuItems", () => {
  it("builds counted batch menu actions and omits Copy Links if unloaded IDs are selected", () => {
    const loaded = [
      { id: 1, url: "https://example.com/1" } as HistoryVideo,
      { id: 2, url: "https://example.com/2" } as HistoryVideo,
    ]
    const onShowInFolder = vi.fn()
    const onCopyLinks = vi.fn()
    const onMoveFiles = vi.fn()
    const onForget = vi.fn()

    const allLoadedItems = historyBatchMenuItems({
      selectedIds: new Set([1, 2]),
      loadedVideos: loaded,
      onShowInFolder,
      onCopyLinks,
      onMoveFiles,
      onForget,
    })
    expect(allLoadedItems.map((item) => item.label)).toEqual([
      "Show 2 Items in Folder",
      "Copy 2 Links",
      "Move Files for 2 Items…",
      "Forget 2 Items",
    ])
    expect(allLoadedItems[3]).toMatchObject({
      danger: true,
      confirmLabel: "Click again to forget 2 items",
      confirmTarget: "1,2",
    })
    allLoadedItems[1].onSelect()
    expect(onCopyLinks).toHaveBeenCalledWith(["https://example.com/1", "https://example.com/2"])
    allLoadedItems[3].onSelect()
    expect(onForget).toHaveBeenCalledWith([1, 2])

    const partialLoadedItems = historyBatchMenuItems({
      selectedIds: new Set([1, 2, 99]),
      loadedVideos: loaded,
      onShowInFolder,
      onCopyLinks,
      onMoveFiles,
      onForget,
    })
    expect(partialLoadedItems.map((item) => item.label)).toEqual([
      "Show 3 Items in Folder",
      "Move Files for 3 Items…",
      "Forget 3 Items",
    ])
    expect(partialLoadedItems[2]).toMatchObject({
      danger: true,
      confirmLabel: "Click again to forget 3 items",
      confirmTarget: "1,2,99",
    })

    expect(
      historyBatchMenuItems({
        selectedIds: new Set([1, 2]),
        loadedVideos: loaded,
        disabled: true,
        onShowInFolder,
        onCopyLinks,
        onMoveFiles,
        onForget,
      }),
    ).toEqual([])
  })
})

describe("History export helpers", () => {
  it("formats Export button labels and default filenames", () => {
    expect(historyExportButtonLabel(0)).toBe("Export")
    expect(historyExportButtonLabel(3)).toBe("Export Selected (3)")
    const day = new Date(2026, 11, 18, 9, 30, 0)
    expect(historyExportFilename("txt", day)).toBe("tsundoku-history-2026-12-18.txt")
    expect(historyExportFilename("csv", day)).toBe("tsundoku-history-2026-12-18.csv")
  })
})

describe("History storage summary helpers", () => {
  it("omits total when no files are missing and shows dual totals when missing > 0", () => {
    const mb15 = 1_536 * 1024
    const mb25 = 2_560 * 1024
    expect(formatHistorySizeSummary({ bytes: mb15, totalBytes: mb15, files: 3, missing: 0 })).toBe("1.5 MB on disk")
    expect(formatHistorySizeSummary({ bytes: 0, totalBytes: 0, files: 0, missing: 0 })).toBe("no files left on disk")
    expect(formatHistorySizeSummary({ bytes: mb15, totalBytes: mb25, files: 2, missing: 1 })).toBe(
      "1.5 MB on disk · 2.5 MB total",
    )
    expect(formatHistorySizeSummary({ bytes: 0, totalBytes: mb25, files: 0, missing: 2 })).toBe(
      "No files on disk · 2.5 MB total",
    )
  })

  it("clamps relative bar percentages safely including zero-byte baselines", () => {
    expect(storageBarPercents({ onDiskBytes: 50, totalBytes: 100 }, 0)).toEqual({
      onDiskPercent: 0,
      totalPercent: 0,
    })
    expect(storageBarPercents({ onDiskBytes: 25, totalBytes: 75 }, 100)).toEqual({
      onDiskPercent: 25,
      totalPercent: 75,
    })
    expect(storageBarPercents({ onDiskBytes: 120, totalBytes: 100 }, 100)).toEqual({
      onDiskPercent: 100,
      totalPercent: 100,
    })
  })
})
