import { describe, expect, it } from "vitest"
import {
  activeSpeedLimits,
  bandwidthLabel,
  bandwidthTotals,
  downloadMoves,
  downloadsSpeed,
  hasAnySpeedLimit,
  hasDownloadSpeedLimit,
  hasUploadSpeedLimit,
  torrentsSpeed,
} from "./bandwidth"
import type { DownloadProgress } from "./bindings/DownloadProgress"
import type { QueueItem } from "./bindings/QueueItem"
import type { QueueState } from "./bindings/QueueState"
import type { Torrent } from "./bindings/Torrent"
import type { TorrentProgress } from "./bindings/TorrentProgress"

const KB = 1024
const MB = 1024 * KB

function download(id: number, state: QueueState, fields: Partial<QueueItem> = {}): QueueItem {
  return { id, state, hold: null, progress: null, ...fields } as QueueItem
}

function moving(speed: number | null): DownloadProgress {
  return { stage: "downloadingVideo", fraction: 0.5, downloadedBytes: null, totalBytes: null, speed, eta: null }
}

function torrent(id: number, state: Torrent["state"], fields: Partial<Torrent> = {}): Torrent {
  return { id, state, hold: null, progress: null, ...fields } as Torrent
}

function speeds(id: number, downloadSpeed: number, uploadSpeed: number): TorrentProgress {
  return { id, downloadSpeed, uploadSpeed } as TorrentProgress
}

describe("the title bar's speeds", () => {
  it("add up the downloads running and a file the check window saves, and nothing else", () => {
    const items = [
      download(1, "running", { progress: moving(2 * MB) }),
      download(2, "running", { progress: moving(null) }),
      download(3, "waiting", { hold: { kind: "windowDownload" } as QueueItem["hold"], progress: moving(300 * KB) }),
      download(4, "stopped", { progress: moving(9 * MB) }),
      download(5, "done", { progress: moving(9 * MB) }),
    ]
    expect(items.map(downloadMoves)).toEqual([true, true, true, false, false])
    expect(downloadsSpeed(items, (item) => item.progress)).toBe(2 * MB + 300 * KB)
    // The latest progress, not the one the list had.
    expect(downloadsSpeed(items, (item) => (item.id === 1 ? moving(5 * MB) : item.progress))).toBe(5 * MB + 300 * KB)
    // One running without progress yet still counts as running.
    expect(downloadsSpeed([download(1, "running")], () => null)).toBe(0)
    // A gallery-dl post with no totalBytes still contributes live speed and settles to 0 while pacing.
    const gallerydlActive: DownloadProgress = {
      stage: "downloading",
      fraction: 0.25,
      downloadedBytes: 1_500_000,
      totalBytes: null,
      speed: 750 * KB,
      eta: null,
    }
    expect(downloadsSpeed([download(6, "running", { progress: gallerydlActive })], (entry) => entry.progress)).toBe(
      750 * KB,
    )
    expect(
      downloadsSpeed(
        [download(6, "running", { progress: { ...gallerydlActive, speed: 0 } })],
        (entry) => entry.progress,
      ),
    ).toBe(0)
    expect(downloadsSpeed(items.slice(3), (item) => item.progress)).toBeNull()
  })

  it("add up the torrents downloading or seeding, but not a seed the Pause button holds back", () => {
    const torrents = [
      torrent(1, "downloading"),
      torrent(2, "seeding"),
      torrent(3, "seeding", { hold: { kind: "paused" } }),
      torrent(4, "checking"),
      torrent(5, "finished"),
    ]
    const live = new Map([
      [1, speeds(1, 3 * MB, 40 * KB)],
      [2, speeds(2, 0, 200 * KB)],
      [3, speeds(3, 0, 900 * KB)],
      [5, speeds(5, 7 * MB, 7 * MB)],
    ])
    expect(torrentsSpeed(torrents, (item) => live.get(item.id) ?? null)).toEqual({ down: 3 * MB, up: 240 * KB })
    expect(torrentsSpeed(torrents.slice(2), (item) => live.get(item.id) ?? null)).toEqual({ down: 0, up: 0 })
    expect(torrentsSpeed([torrents[2], torrents[4]], (item) => live.get(item.id) ?? null)).toBeNull()
  })

  it("count everything a torrent sends and receives, as a network monitor does", () => {
    const wire = { ...speeds(1, 3 * MB, 40 * KB), wireDownloadSpeed: 3 * MB + 90 * KB, wireUploadSpeed: 120 * KB }
    expect(torrentsSpeed([torrent(1, "downloading")], () => wire)).toEqual({ down: 3 * MB + 90 * KB, up: 120 * KB })
    // The files' data alone while Exact Bandwidth is on.
    expect(torrentsSpeed([torrent(1, "downloading")], () => wire, true)).toEqual({ down: 3 * MB, up: 40 * KB })
    // Never less than the files' data alone.
    const older = { ...speeds(1, 2 * MB, 0), wireDownloadSpeed: 0, wireUploadSpeed: 0 }
    expect(torrentsSpeed([torrent(1, "downloading")], () => older)).toEqual({ down: 2 * MB, up: 0 })
  })

  it("show exactly what everything moves while Exact Bandwidth is on", () => {
    const everything = { down: 3 * MB, up: 40 * KB }
    const running = { downloads: 2 * MB, torrents: { down: MB / 2, up: 10 * KB }, everything }
    expect(bandwidthTotals(running)).toEqual(everything)
    expect(bandwidthLabel(running)).toBe(
      "Bandwidth in Use\nEverything: 3.0 MB/s Down, 40.0 KB/s Up\nDownloads: 2.0 MB/s\nTorrents: 512.0 KB/s Down, 10.0 KB/s Up\nClick to Adjust Limits",
    )
    // Small traffic alone shows too, and nothing at all doesn't.
    expect(bandwidthTotals({ downloads: null, torrents: null, everything })).toEqual(everything)
    expect(bandwidthTotals({ downloads: null, torrents: null, everything: { down: 0, up: 0 } })).toBeNull()
    expect(bandwidthTotals({ downloads: 0, torrents: null, everything: { down: 0, up: 0 } })).toEqual({ down: 0, up: 0 })
    // Its service gone: the usual figures.
    expect(bandwidthTotals({ ...running, everything: null })).toEqual({ down: 2.5 * MB, up: 10 * KB })
  })

  it("show everything together, and nothing while nothing runs", () => {
    expect(bandwidthTotals({ downloads: null, torrents: null })).toBeNull()
    expect(bandwidthTotals({ downloads: 0, torrents: null })).toEqual({ down: 0, up: 0 })
    expect(bandwidthTotals({ downloads: 2 * MB, torrents: { down: MB, up: 5 * KB } })).toEqual({
      down: 3 * MB,
      up: 5 * KB,
    })
  })

  it("say each part's own in the tooltip, active limits, and idle state", () => {
    expect(bandwidthLabel({ downloads: 2 * MB, torrents: { down: MB, up: 512 * KB } })).toBe(
      "Bandwidth in Use\nDownloads: 2.0 MB/s\nTorrents: 1.0 MB/s Down, 512.0 KB/s Up\nClick to Adjust Limits",
    )
    expect(bandwidthLabel({ downloads: null, torrents: { down: 0, up: 10 * KB } })).toBe(
      "Bandwidth in Use\nTorrents: 0 B/s Down, 10.0 KB/s Up\nClick to Adjust Limits",
    )
    expect(bandwidthLabel({ downloads: 1500, torrents: null })).toBe(
      "Bandwidth in Use\nDownloads: 1.5 KB/s\nClick to Adjust Limits",
    )
    expect(bandwidthLabel({ downloads: null, torrents: null })).toBe(
      "Speed and Concurrency\nClick to Adjust Limits",
    )

    const limits = activeSpeedLimits({ rateLimit: "10M" }, { downloadLimit: 5 * MB, uploadLimit: 512 * KB })
    expect(hasAnySpeedLimit(limits)).toBe(true)
    expect(hasDownloadSpeedLimit(limits)).toBe(true)
    expect(hasUploadSpeedLimit(limits)).toBe(true)
    expect(bandwidthLabel({ downloads: null, torrents: null }, limits)).toBe(
      "Speed and Concurrency\nLimits: Downloads 10 MiB/s, Torrents Down 5 MiB/s, Torrents Up 512 KiB/s\nClick to Adjust Limits",
    )
    expect(bandwidthLabel({ downloads: 2 * MB, torrents: null }, limits)).toBe(
      "Bandwidth in Use\nDownloads: 2.0 MB/s\nLimits: Downloads 10 MiB/s, Torrents Down 5 MiB/s, Torrents Up 512 KiB/s\nClick to Adjust Limits",
    )

    const none = activeSpeedLimits({ rateLimit: null }, { downloadLimit: null, uploadLimit: null })
    expect(hasAnySpeedLimit(none)).toBe(false)
    expect(hasDownloadSpeedLimit(none)).toBe(false)
    expect(hasUploadSpeedLimit(none)).toBe(false)
  })
})
