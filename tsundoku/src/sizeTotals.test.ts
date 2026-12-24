import { describe, expect, it } from "vitest"
import type { PendingLink } from "./bindings/PendingLink"
import type { QueueItem } from "./bindings/QueueItem"
import type { Torrent } from "./bindings/Torrent"
import type { VideoInfo } from "./bindings/VideoInfo"
import {
  formatSizeTotal,
  pendingLinkBytes,
  queueItemBytes,
  sizeTotalTooltip,
  sumSizes,
  torrentBytes,
  videoBytes,
} from "./sizeTotals"

const MB = 1024 * 1024

function video(facts: Partial<VideoInfo> = {}): VideoInfo {
  return { files: null, post: null, ...facts } as VideoInfo
}

describe("size totals", () => {
  it("show the known total, a + while some aren't known, and nothing when none is", () => {
    const sizes = [2 * MB, null, 3 * MB]
    const total = sumSizes(sizes, (size) => size)
    expect(total).toEqual({ bytes: 5 * MB, known: 2, total: 3 })
    expect(formatSizeTotal(total)).toBe("5.0 MB+")
    expect(sizeTotalTooltip(total)).toBe("5.0 MB across 2 of 3 items · 1 unknown")
    const whole = sumSizes([MB, MB], (size) => size)
    expect(formatSizeTotal(whole)).toBe("2.0 MB")
    expect(sizeTotalTooltip(whole)).toBeNull()
    expect(formatSizeTotal(sumSizes([null], (size) => size))).toBeNull()
  })

  it("weigh a link by what its reading tells", () => {
    expect(videoBytes(video())).toBeNull()
    expect(videoBytes(video({ files: { count: 3, bytes: 9 * MB } as VideoInfo["files"] }))).toBe(9 * MB)
    const shared = video({
      sharedFiles: [
        { path: "a", size: 2 * MB, picked: true },
        { path: "b", size: 5 * MB, picked: false },
      ] as VideoInfo["sharedFiles"],
    })
    expect(videoBytes(shared)).toBe(2 * MB)
    expect(videoBytes(video({ direct: { sizeUnknown: true } as VideoInfo["direct"], files: { count: 1, bytes: MB } as VideoInfo["files"] }))).toBeNull()
    expect(videoBytes(video({ direct: { sizeUnknown: false, archiveSize: 4 * MB } as VideoInfo["direct"] }))).toBe(4 * MB)
    const post = video({
      postFiles: [
        { number: 1, picked: true, size: MB },
        { number: 2, picked: true },
      ] as VideoInfo["postFiles"],
    })
    expect(videoBytes(post), "a picked file without a size").toBeNull()
  })

  it("weigh downloads, pending links and torrents by the best they know", () => {
    const item = (facts: Partial<QueueItem>) => ({ video: video(), result: null, progress: null, ...facts }) as QueueItem
    expect(queueItemBytes(item({ result: { fileSize: 7 * MB } as QueueItem["result"] }))).toBe(7 * MB)
    expect(queueItemBytes(item({ progress: { totalBytes: 6 * MB } as QueueItem["progress"] }))).toBe(6 * MB)
    expect(queueItemBytes(item({}))).toBeNull()

    const link = (facts: Partial<PendingLink>) => ({ state: "read", preview: null, ...facts }) as PendingLink
    const read = { video: video({ files: { count: 1, bytes: MB } as VideoInfo["files"] }) } as PendingLink["preview"]
    expect(pendingLinkBytes(link({ preview: read }))).toBe(MB)
    expect(pendingLinkBytes(link({ state: "failed", preview: read }))).toBeNull()
    expect(pendingLinkBytes(link({}))).toBeNull()

    const torrent = (facts: Partial<Torrent>) => ({ video: null, progress: null, ...facts }) as Torrent
    expect(torrentBytes(torrent({ progress: { wanted: 8 * MB } as Torrent["progress"] }))).toBe(8 * MB)
    expect(torrentBytes(torrent({}))).toBeNull()
  })
})
