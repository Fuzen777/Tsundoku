import { describe, expect, it } from "vitest"
import type { HistoryVideo } from "./bindings/HistoryVideo"
import type { PendingLink } from "./bindings/PendingLink"
import type { QueueItem } from "./bindings/QueueItem"
import type { Torrent } from "./bindings/Torrent"
import {
  historyRenameTarget,
  pendingRenameTarget,
  queueRenameTarget,
  splitStemAndExtension,
  torrentRenameTarget,
  validateRenameInput,
} from "./rename"
import { standIns } from "./standIns"

describe("splitStemAndExtension", () => {
  it("keeps standard and compound .tar.* extensions separated from stems", () => {
    expect(splitStemAndExtension("Movie (2025).mkv")).toEqual(["Movie (2025)", ".mkv"])
    expect(splitStemAndExtension("release.tar.gz")).toEqual(["release", ".tar.gz"])
    expect(splitStemAndExtension("C:\\Downloads\\Archive.tar.zst")).toEqual(["Archive", ".tar.zst"])
    expect(splitStemAndExtension(".hidden")).toEqual([".hidden", ""])
    expect(splitStemAndExtension("noext")).toEqual(["noext", ""])
  })
})

describe("validateRenameInput", () => {
  it("enforces Windows filename rules cleanly", () => {
    expect(validateRenameInput("  Valid Name (2026)  ")).toBeNull()
    expect(validateRenameInput("")).not.toBeNull()
    expect(validateRenameInput("   ")).not.toBeNull()
    expect(validateRenameInput("..")).not.toBeNull()
    expect(validateRenameInput("trailing.")).not.toBeNull()
    expect(validateRenameInput("a:b")).not.toBeNull()
    expect(validateRenameInput("CON")).not.toBeNull()
    expect(validateRenameInput("lpt1.mkv")).not.toBeNull()
    expect(validateRenameInput("a".repeat(201))).not.toBeNull()
  })
})

describe("target helpers", () => {
  it("resolves Pending single-file vs multi-file and excludes NeedsPicking", () => {
    const multi = standIns.pendingLinks.find((link) => link.id === 1)!
    expect(pendingRenameTarget(multi)?.kind).toBe("folder")

    const ready = standIns.pendingLinks.find((link) => link.id === 2)!
    expect(pendingRenameTarget(ready)?.kind).toBe("file")

    const picking: PendingLink = { ...ready, state: "needsPicking" }
    expect(pendingRenameTarget(picking)).toBeNull()

    const queued: PendingLink = { ...ready, preview: { ...ready.preview!, inQueue: true } }
    expect(pendingRenameTarget(queued)).toBeNull()
  })

  it("resolves Queue rename targets with running note and Done extension", () => {
    const running = standIns.queueItems.find((item) => item.state === "running")!
    const runningTarget = queueRenameTarget(running)
    expect(runningTarget.kind).toBe("file")
    expect(runningTarget.note).toBeDefined()

    const doneItem: QueueItem = {
      ...standIns.queueItems[0],
      state: "done",
      result: { filePath: "C:\\Downloads\\Me at the zoo.mkv", fileSize: 1000, downloadId: 1 },
    }
    expect(queueRenameTarget(doneItem)).toEqual({
      kind: "file",
      currentName: "Me at the zoo",
      extension: ".mkv",
      note: undefined,
    })
  })

  it("resolves History targets only when files exist and distinguishes folders", () => {
    const page = standIns.historyPage({ origin: null, search: null, site: null, preset: null, kind: null, files: null, downloadedFrom: null, downloadedUntil: null, watchedSource: null, folder: null, sort: "downloaded", descending: true, group: "none" }, 0, 10, null)
    const missing = page.videos.find((v) => !v.lastDownload.fileExists)!
    expect(historyRenameTarget(missing)).toBeNull()

    const single = page.videos.find((v) => v.lastDownload.fileExists && v.lastDownload.fileCount === 1)!
    expect(historyRenameTarget(single)).toEqual({
      kind: "file",
      currentName: single.title,
      extension: ".mkv",
    })

    const multi: HistoryVideo = {
      ...single,
      lastDownload: { ...single.lastDownload, fileCount: 3 },
    }
    expect(historyRenameTarget(multi)).toEqual({
      kind: "folder",
      currentName: multi.title,
      extension: "",
    })
  })

  it("resolves Torrent targets and excludes gettingFileList and moving states", () => {
    const reading = standIns.torrents.find((t) => t.state === "gettingFileList")!
    expect(torrentRenameTarget(reading)).toBeNull()

    const single = standIns.torrents.find((t) => t.video?.files?.count === 1)!
    expect(torrentRenameTarget(single)?.kind).toBe("file")
    expect(torrentRenameTarget(single)?.extension).toBe(".iso")

    const multi = standIns.torrents.find((t) => (t.video?.files?.count ?? 0) > 1)!
    expect(torrentRenameTarget(multi)?.kind).toBe("folder")

    const moving: Torrent = { ...multi, state: "moving" }
    expect(torrentRenameTarget(moving)).toBeNull()
  })
})
