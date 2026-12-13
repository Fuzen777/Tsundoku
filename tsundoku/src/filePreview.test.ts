import { describe, expect, it } from "vitest"
import type { Torrent } from "./bindings/Torrent"
import {
  adjacentItem,
  canOpenOrPreviewTorrent,
  canOpenOrPreviewTorrentFile,
  samePreviewSource,
  stepImageZoom,
} from "./filePreview"
import { standIns } from "./standIns"

describe("filePreview helpers", () => {
  it("steps and clamps image zoom cleanly", () => {
    expect(stepImageZoom("fit", 1)).toBe(1.25)
    expect(stepImageZoom("fit", -1)).toBe(0.75)
    expect(stepImageZoom(4, 1)).toBe(4)
    expect(stepImageZoom(0.25, -1)).toBe(0.25)
  })

  it("navigates adjacent multi-file items within bounds", () => {
    const items = [
      { source: { kind: "download" as const, downloadId: 1, position: 0 }, name: "01.jpg", size: 10 },
      { source: { kind: "download" as const, downloadId: 1, position: 1 }, name: "02.jpg", size: 12 },
    ]
    expect(adjacentItem(items, 0, -1)).toBeNull()
    expect(adjacentItem(items, 0, 1)?.name).toBe("02.jpg")
    expect(adjacentItem(items, 1, 1)).toBeNull()
  })

  it("checks torrent and individual torrent file eligibility", () => {
    const base: Torrent = standIns.torrents.find((t) => t.state === "finished") ?? standIns.torrents[0]
    const finished: Torrent = { ...base, state: "finished" }
    const seeding: Torrent = { ...base, state: "seeding" }
    const downloading: Torrent = { ...base, state: "downloading" }
    expect(canOpenOrPreviewTorrent(finished)).toBe(true)
    expect(canOpenOrPreviewTorrent(seeding)).toBe(true)
    expect(canOpenOrPreviewTorrent(downloading)).toBe(false)

    expect(canOpenOrPreviewTorrentFile(downloading, { path: "a.jpg", size: 100, picked: true, done: 100 })).toBe(true)
    expect(canOpenOrPreviewTorrentFile(downloading, { path: "a.jpg", size: 100, picked: true, done: 50 })).toBe(false)
    expect(canOpenOrPreviewTorrentFile(finished, { path: "b.jpg", size: 100, picked: false, done: null })).toBe(false)
    expect(canOpenOrPreviewTorrentFile(finished, { path: "b.jpg", size: 100, picked: true, done: 100 })).toBe(true)
  })

  it("compares PreviewSource values structurally", () => {
    expect(
      samePreviewSource(
        { kind: "download", downloadId: 5, position: 1 },
        { kind: "download", downloadId: 5, position: 1 },
      ),
    ).toBe(true)
    expect(
      samePreviewSource(
        { kind: "torrent", torrentId: 2, fileIndex: 0 },
        { kind: "torrent", torrentId: 2, fileIndex: null },
      ),
    ).toBe(false)
  })
})
