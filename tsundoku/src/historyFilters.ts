import type { DownloadKind } from "./bindings/DownloadKind"
import type { FileState } from "./bindings/FileState"
import type { HistoryOrigin } from "./bindings/HistoryOrigin"
import { formatCustomDateSummary, type DateRange } from "./historyDates"

export type HistoryOriginTab = "all" | HistoryOrigin
export type FileStateChoice = "all" | FileState

export interface HistoryFilterState {
  origin: HistoryOrigin | null
  search: string
  site: string | null
  preset: string | null
  kind: DownloadKind | null
  watchedSource: number | null
  dates: { range: DateRange; from: string; to: string }
  files: FileState | null
  folder: { key: string; label: string } | null
}

export type HistoryFilterChipId = "site" | "preset" | "kind" | "source" | "dates" | "files" | "folder"

export interface HistoryFilterChip {
  id: HistoryFilterChipId
  label: string
  value: string
}

/** Counts active secondary filters hidden inside the collapsible Filters panel (excluding Origin tab & search). */
export function countSecondaryFilters(
  state: Pick<
    HistoryFilterState,
    "site" | "preset" | "kind" | "watchedSource" | "dates" | "files" | "folder"
  >,
): number {
  let count = 0
  if (state.site !== null) count += 1
  if (state.preset !== null) count += 1
  if (state.kind !== null) count += 1
  if (state.watchedSource !== null) count += 1
  if (state.dates.range !== "any") count += 1
  if (state.files !== null) count += 1
  if (state.folder !== null) count += 1
  return count
}

/** Whether any origin tab, search string, or secondary filter is narrowing History. */
export function hasAnyActiveFilter(state: HistoryFilterState): boolean {
  return (
    state.origin !== null ||
    state.search.trim().length > 0 ||
    countSecondaryFilters(state) > 0
  )
}

export interface HistoryFilterChipLabels {
  filterLabels: {
    site: string
    preset: string
    kind: string
    source: string
    downloaded: string
    files: string
    folder: string
  }
  siteName?: string | null
  kindLabel?: string | null
  sourceLabel?: string | null
  dateLabel?: string
  customDateLabels: {
    custom: string
    fromDate: (d: string) => string
    untilDate: (d: string) => string
  }
  fileLabel?: string | null
}

/** Builds removable inline filter chips for active secondary filters. */
export function buildActiveFilterChips(
  state: Pick<
    HistoryFilterState,
    "site" | "preset" | "kind" | "watchedSource" | "dates" | "files" | "folder"
  >,
  labels: HistoryFilterChipLabels,
): HistoryFilterChip[] {
  const chips: HistoryFilterChip[] = []
  if (state.site !== null) {
    chips.push({ id: "site", label: labels.filterLabels.site, value: labels.siteName || state.site })
  }
  if (state.preset !== null) {
    chips.push({ id: "preset", label: labels.filterLabels.preset, value: state.preset })
  }
  if (state.kind !== null) {
    chips.push({ id: "kind", label: labels.filterLabels.kind, value: labels.kindLabel || state.kind })
  }
  if (state.watchedSource !== null) {
    chips.push({
      id: "source",
      label: labels.filterLabels.source,
      value: labels.sourceLabel || String(state.watchedSource),
    })
  }
  if (state.dates.range !== "any") {
    const value =
      state.dates.range === "custom"
        ? formatCustomDateSummary(state.dates.from, state.dates.to, labels.customDateLabels)
        : labels.dateLabel || state.dates.range
    chips.push({ id: "dates", label: labels.filterLabels.downloaded, value })
  }
  if (state.files !== null) {
    chips.push({ id: "files", label: labels.filterLabels.files, value: labels.fileLabel || state.files })
  }
  if (state.folder !== null) {
    chips.push({ id: "folder", label: labels.filterLabels.folder, value: state.folder.label })
  }
  return chips
}
