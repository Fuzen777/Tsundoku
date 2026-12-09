import { describe, expect, it } from "vitest"
import type { Torrent } from "./bindings/Torrent"
import type { VideoInfo } from "./bindings/VideoInfo"
import { strings } from "./strings"
import {
  addedMessage,
  addedTogether,
  canTryAgain,
  picksFiles,
  readingStatus,
  torrentContents,
  torrentTitle,
} from "./torrents"

const HASH = "e4f19cf636409b72571766c2ae89c98fc21a109d"
const MB = 1024 * 1024

function torrent(fields: Partial<Torrent> = {}): Torrent {
  return {
    id: 1,
    infoHash: HASH,
    v1Hash: HASH,
    v2Hash: null,
    link: `magnet:?xt=urn:btih:${HASH}`,
    name: null,
    state: "gettingFileList",
    problem: null,
    readingSince: null,
    video: null,
    destination: null,
    folder: null,
    ruleId: null,
    addedAt: 0,
    copied: false,
    ...fields,
  }
}

function read(sizes: number[], unticked: number[] = []): VideoInfo {
  const sharedFiles = sizes.map((size, index) => ({ path: `Album/${index + 1}.flac`, size, picked: !unticked.includes(index) }))
  return {
    site: "torrent",
    siteName: "Torrent",
    videoId: HASH,
    url: `magnet:?xt=urn:btih:${HASH}`,
    title: "Album",
    uploader: null,
    durationSeconds: null,
    uploadDate: null,
    thumbnailUrl: null,
    bestHeight: null,
    post: null,
    files: { count: sizes.length, bytes: sizes.reduce((sum, size) => sum + size, 0) },
    sharedFiles: sizes.length > 1 ? sharedFiles : [],
  }
}

describe("torrentTitle", () => {
  it("names a torrent by its own name, else by the start of its hash", () => {
    expect(torrentTitle(torrent({ name: "Ubuntu" }))).toBe("Ubuntu")
    expect(torrentTitle(torrent())).toBe(strings.torrents.magnetLink("e4f19cf6"))
  })
})

describe("readingStatus", () => {
  it("counts the time so far while peers are asked", () => {
    expect(readingStatus(10_000, 22_400)).toBe(strings.torrents.lookingForPeers("0:12"))
    expect(readingStatus(10_000, 9_000)).toBe(strings.torrents.lookingForPeers("0:00"))
  })

  it("says a link waits its turn", () => {
    expect(readingStatus(null, 22_400)).toBe(strings.torrents.waiting)
  })
})

describe("torrentContents", () => {
  it("gives the files and their size, of the ticked ones when some aren't", () => {
    expect(torrentContents(torrent())).toBeNull()
    expect(torrentContents(torrent({ state: "ready", video: read([300 * MB, 200 * MB, 100 * MB]) }))).toBe(
      strings.preview.fileContents(3, "600.0 MB"),
    )
    expect(torrentContents(torrent({ state: "ready", video: read([300 * MB, 200 * MB, 100 * MB], [1]) }))).toBe(
      strings.sharedFiles.summary(2, 3, "400.0 MB"),
    )
  })

  it("offers to pick files only among several", () => {
    expect(picksFiles(torrent({ video: read([5, 7]) }))).toBe(true)
    expect(picksFiles(torrent({ video: read([5]) }))).toBe(false)
    expect(picksFiles(torrent())).toBe(false)
  })
})

describe("canTryAgain", () => {
  it("is for a magnet link whose peers didn't answer or whose read failed", () => {
    const attention = { state: "needsAttention" } as const
    expect(canTryAgain(torrent({ ...attention, problem: { kind: "noPeers", seconds: 180 } }))).toBe(true)
    expect(canTryAgain(torrent({ ...attention, problem: { kind: "engine", detail: "boom" } }))).toBe(true)
    expect(canTryAgain(torrent({ ...attention, problem: { kind: "notAMagnet", link: "magnet:?dn=x" } }))).toBe(false)
    expect(
      canTryAgain(torrent({ ...attention, link: null, problem: { kind: "notATorrentFile", detail: "bad" } })),
    ).toBe(false)
    expect(canTryAgain(torrent())).toBe(false)
  })
})

describe("addedMessage", () => {
  it("says what was added, or that it was there already", () => {
    expect(addedMessage({ added: 2, alreadyHere: 1 })).toBe(strings.addBar.toTorrents(2))
    expect(addedMessage({ added: 0, alreadyHere: 1 })).toBe(strings.addBar.inTorrentsAlready(1))
    expect(addedMessage({ added: 0, alreadyHere: 0 })).toBeNull()
    expect(addedTogether({ added: 1, alreadyHere: 0 }, { added: 0, alreadyHere: 2 })).toEqual({
      added: 1,
      alreadyHere: 2,
    })
  })
})
