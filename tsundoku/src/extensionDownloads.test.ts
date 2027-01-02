import { afterEach, describe, expect, it, vi } from "vitest"
import downloadsSource from "../browser-extension/downloads.js?raw"
import popupSource from "../browser-extension/popup.js?raw"
import {
  availableRowActions,
  downloadStateLabel,
  filterDownloads,
  formatSizeProgress,
  formatSpeed,
  isDownloadActive,
  isDownloadFinished,
  loadToolbarIcon,
  renderProgressIcons,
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

  it("keeps extension scripts free of innerHTML", () => {
    expect(downloadsSource).not.toContain("innerHTML")
    expect(popupSource).not.toContain("innerHTML")
  })
})

describe("the toolbar icon while downloading", () => {
  afterEach(() => vi.unstubAllGlobals())

  /** What each size's ring is drawn with: a canvas only a browser has. */
  function drawn(input: { percent?: number | null; failed?: boolean }) {
    const strokes: { size: number; color: string; dash: number[] }[] = []
    const icon = {} as CanvasImageSource
    const pictures: unknown[] = []
    vi.stubGlobal(
      "OffscreenCanvas",
      class {
        size: number
        constructor(size: number) {
          this.size = size
        }
        getContext() {
          const size = this.size
          let dash: number[] = []
          return {
            strokeStyle: "",
            drawImage: (picture: unknown) => pictures.push(picture),
            beginPath() {},
            moveTo() {},
            arcTo() {},
            closePath() {},
            setLineDash: (lengths: number[]) => (dash = lengths),
            stroke() {
              strokes.push({ size, color: this.strokeStyle, dash })
            },
            getImageData: () => ({ width: size }),
          }
        }
      },
    )
    const icons = renderProgressIcons({ icon, ...input })
    expect(pictures).toEqual(Object.keys(icons ?? {}).map(() => icon))
    return { icons, rings: strokes.filter(({ dash }) => dash.length > 0) }
  }

  it("draws the app's own icon at each toolbar size, its ring filled as far as the download", () => {
    const { icons, rings } = drawn({ percent: 45 })
    expect(Object.keys(icons ?? {}).map(Number)).toEqual([16, 20, 24, 32, 40, 48])
    for (const { color, dash } of rings) {
      expect(color).toBe("#79b4da")
      expect(dash[0] / dash[1]).toBeCloseTo(0.45)
    }
    expect(rings).toHaveLength(6)
  })

  it("turns the ring red after a failure, and leaves it empty at 0%", () => {
    expect(new Set(drawn({ percent: 60, failed: true }).rings.map(({ color }) => color))).toEqual(new Set(["#ff6467"]))
    expect(drawn({ percent: 0 }).rings).toEqual([])
  })

  it("draws nothing where there is no canvas", () => {
    vi.stubGlobal("OffscreenCanvas", undefined)
    expect(renderProgressIcons({ icon: {} as CanvasImageSource, percent: 10 })).toBeNull()
  })

  it("reads the largest icon of a Chromium-based browser's worker", async () => {
    vi.stubGlobal("Image", undefined)
    const read = vi.fn((url: string) => Promise.resolve({ blob: () => Promise.resolve(url) }))
    vi.stubGlobal("fetch", read)
    vi.stubGlobal("createImageBitmap", (blob: unknown) => Promise.resolve(blob))
    await loadToolbarIcon({ 32: "icon-32.png", 128: "icon-128.png" }, (path: string) => `own:${path}`)
    expect(read).toHaveBeenCalledWith("own:icon-128.png")
  })
})
