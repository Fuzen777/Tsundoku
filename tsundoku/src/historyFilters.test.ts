import { describe, expect, it } from "vitest"
import {
  buildActiveFilterChips,
  countSecondaryFilters,
  hasAnyActiveFilter,
  type HistoryFilterState,
} from "./historyFilters"

const emptyState: HistoryFilterState = {
  origin: null,
  search: "",
  site: null,
  preset: null,
  kind: null,
  watchedSource: null,
  dates: { range: "any", from: "", to: "" },
  files: null,
  folder: null,
}

describe("historyFilters helpers", () => {
  it("counts secondary filters without including search or origin tabs", () => {
    expect(countSecondaryFilters(emptyState)).toBe(0)
    expect(hasAnyActiveFilter(emptyState)).toBe(false)

    expect(
      countSecondaryFilters({
        ...emptyState,
        site: "youtube",
        preset: "Best Video",
        kind: "video",
        watchedSource: 3,
        dates: { range: "week", from: "", to: "" },
        files: "missing",
        folder: { key: "c:\\dl", label: "C:\\DL" },
      }),
    ).toBe(7)

    expect(hasAnyActiveFilter({ ...emptyState, origin: "browser" })).toBe(true)
    expect(hasAnyActiveFilter({ ...emptyState, search: "ubuntu" })).toBe(true)
    expect(countSecondaryFilters(emptyState)).toBe(0)
  })

  it("builds labeled removable filter chips for active secondary filters", () => {
    const chips = buildActiveFilterChips(
      {
        site: "youtube",
        preset: "1080p MP4",
        kind: "post",
        watchedSource: 9,
        dates: { range: "custom", from: "2026-11-01", to: "2026-11-10" },
        files: "present",
        folder: { key: "c:\\videos", label: "C:\\Videos" },
      },
      {
        filterLabels: {
          site: "Site",
          preset: "Preset",
          kind: "Kind",
          source: "Source",
          downloaded: "Downloaded",
          files: "Files",
          folder: "Folder",
        },
        siteName: "youtube.com",
        kindLabel: "Posts",
        sourceLabel: "Blender Channel",
        dateLabel: "Custom Range",
        customDateLabels: {
          custom: "Custom Range",
          fromDate: (d) => `From ${d}`,
          untilDate: (d) => `Until ${d}`,
        },
        fileLabel: "On Disk",
      },
    )

    expect(chips).toEqual([
      { id: "site", label: "Site", value: "youtube.com" },
      { id: "preset", label: "Preset", value: "1080p MP4" },
      { id: "kind", label: "Kind", value: "Posts" },
      { id: "source", label: "Source", value: "Blender Channel" },
      { id: "dates", label: "Downloaded", value: "2026-11-01 – 2026-11-10" },
      { id: "files", label: "Files", value: "On Disk" },
      { id: "folder", label: "Folder", value: "C:\\Videos" },
    ])
  })
})
