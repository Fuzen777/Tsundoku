import { describe, expect, it } from "vitest"
import downloadsSource from "../browser-extension/downloads.js?raw"
import popupSource from "../browser-extension/popup.js?raw"
import {
  accentColorForAppearance,
  availableRowActions,
  downloadStateLabel,
  filterDownloads,
  formatSizeProgress,
  formatSpeed,
  isDownloadActive,
  isDownloadFinished,
} from "../browser-extension/downloads.js"

describe("downloads.js pure helpers", () => {
  const sample = [
    {
      id: 1,
      kind: "download",
      title: "Mountain.mkv",
      site: "YouTube",
      state: "downloading",
      percent: 64,
      downloadedBytes: 64 * 1024 * 1024,
      totalBytes: 100 * 1024 * 1024,
      speed: 8 * 1024 * 1024,
      error: null,
      canShowInFolder: false,
    },
    {
      id: 2,
      kind: "torrent",
      title: "Archive.iso",
      site: "tracker.example.org",
      state: "paused",
      percent: 40,
      downloadedBytes: 400,
      totalBytes: 1000,
      speed: null,
      error: null,
      canShowInFolder: false,
    },
    {
      id: 3,
      kind: "download",
      title: "Assets.zip",
      site: "Direct",
      state: "finished",
      percent: 100,
      downloadedBytes: 1024,
      totalBytes: 1024,
      speed: null,
      error: null,
      canShowInFolder: true,
    },
    {
      id: 4,
      kind: "download",
      title: "Clip.mp4",
      site: "cdn.example",
      state: "failed",
      percent: 12,
      downloadedBytes: 120,
      totalBytes: 1000,
      speed: null,
      error: "HTTP 410",
      canShowInFolder: false,
    },
  ]

  it("classifies active/finished states and formats labels", () => {
    expect(isDownloadActive(sample[0])).toBe(true)
    expect(isDownloadActive(sample[1])).toBe(true)
    expect(isDownloadActive(sample[2])).toBe(false)
    expect(isDownloadFinished(sample[2])).toBe(true)
    expect(isDownloadFinished({ state: "seeding" })).toBe(true)
    expect(downloadStateLabel("downloading")).toBe("Downloading")
    expect(downloadStateLabel("paused")).toBe("Paused")
    expect(downloadStateLabel("failed")).toBe("Failed")
  })

  it("filters by status chip and search query", () => {
    expect(filterDownloads(sample, { filter: "all" })).toHaveLength(4)
    expect(filterDownloads(sample, { filter: "active" }).map((item) => item.id)).toEqual([1, 2])
    expect(filterDownloads(sample, { filter: "finished" }).map((item) => item.id)).toEqual([3])
    expect(filterDownloads(sample, { query: "tracker" }).map((item) => item.id)).toEqual([2])
    expect(filterDownloads(sample, { query: "410" }).map((item) => item.id)).toEqual([4])
  })

  it("formats speed and size progress strings", () => {
    expect(formatSpeed(0)).toBe("")
    expect(formatSpeed(1024 * 1024)).toBe("1.0 MB/s")
    expect(formatSizeProgress(sample[0])).toBe("64.0 MB / 100.0 MB · 64% · 8.0 MB/s")
    expect(formatSizeProgress({ downloadedBytes: null, totalBytes: null, percent: 50, speed: null })).toBe("50%")
  })

  it("computes row actions per item state and kind", () => {
    expect(availableRowActions(sample[0])).toEqual(["pause", "cancel", "openInApp"])
    expect(availableRowActions(sample[1])).toEqual(["resume", "cancel", "openInApp"])
    expect(availableRowActions(sample[2])).toEqual(["showInFolder", "openInApp"])
    expect(availableRowActions(sample[3])).toEqual(["retry", "cancel", "openInApp"])
    expect(availableRowActions({ kind: "torrent", state: "finished", canShowInFolder: true })).toEqual([
      "resume",
      "showInFolder",
      "openInApp",
    ])
  })

  it("resolves accent colors and keeps extension scripts free of innerHTML", () => {
    expect(accentColorForAppearance({ accent: "teal" })).toBe("#167570")
    expect(accentColorForAppearance({ accent: "custom", customAccent: "#aa5522" })).toBe("#aa5522")
    expect(accentColorForAppearance({ accent: "custom", customAccent: "invalid" })).toBe("#236e98")
    expect(downloadsSource).not.toContain("innerHTML")
    expect(popupSource).not.toContain("innerHTML")
  })
})
