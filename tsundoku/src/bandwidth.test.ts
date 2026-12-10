import { describe, expect, it } from "vitest"
import { bandwidthLabel, bandwidthTotals, downloadMoves, downloadsSpeed, torrentsSpeed } from "./bandwidth"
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

  it("show everything together, and nothing while nothing runs", () => {
    expect(bandwidthTotals({ downloads: null, torrents: null })).toBeNull()
    expect(bandwidthTotals({ downloads: 0, torrents: null })).toEqual({ down: 0, up: 0 })
    expect(bandwidthTotals({ downloads: 2 * MB, torrents: { down: MB, up: 5 * KB } })).toEqual({
      down: 3 * MB,
      up: 5 * KB,
    })
  })

  it("say each part's own in the tooltip", () => {
    expect(bandwidthLabel({ downloads: 2 * MB, torrents: { down: MB, up: 512 * KB } })).toBe(
      "Bandwidth in Use\nDownloads: 2.0 MB/s\nTorrents: 1.0 MB/s Down, 512.0 KB/s Up",
    )
    expect(bandwidthLabel({ downloads: null, torrents: { down: 0, up: 10 * KB } })).toBe(
      "Bandwidth in Use\nTorrents: 0 B/s Down, 10.0 KB/s Up",
    )
    expect(bandwidthLabel({ downloads: 1500, torrents: null })).toBe("Bandwidth in Use\nDownloads: 1.5 KB/s")
  })
})
