import { describe, expect, it, vi } from "vitest"
import type { FolderRule } from "./bindings/FolderRule"
import type { Torrent } from "./bindings/Torrent"
import { standIns } from "./standIns"
import {
  acceptsTorrentPlacement,
  canStartTorrent,
  matchesTorrentSearch,
  summarizeTorrentBatch,
  torrentBatchActions,
} from "./torrentBatch"

const torrents = standIns.torrents

function byId(id: number): Torrent {
  const found = torrents.find((torrent) => torrent.id === id)
  if (!found) throw new Error(`Missing stand-in torrent ${id}`)
  return found
}

describe("matchesTorrentSearch", () => {
  it("matches torrent title, trackers, destination folders, and inner shared file paths", () => {
    const rust = byId(5)
    expect(matchesTorrentSearch(rust, "")).toBe(true)
    expect(matchesTorrentSearch(rust, "  rust  ")).toBe(true)
    expect(matchesTorrentSearch(rust, "Borrowing.mp4")).toBe(true)
    expect(matchesTorrentSearch(byId(9), "torrent.example.org")).toBe(true)
    expect(matchesTorrentSearch(rust, "D:\\Courses")).toBe(true)
    expect(matchesTorrentSearch(rust, "definitely-not-present")).toBe(false)
  })

  it("matches fallback magnet link titles and moveTo folders", () => {
    const magnetReading = byId(2)
    expect(matchesTorrentSearch(magnetReading, "dd8255ec")).toBe(true)
    const sintel = byId(9)
    expect(matchesTorrentSearch(sintel, "Torrent")).toBe(true)
    expect(matchesTorrentSearch({ ...sintel, extractedTo: "D:\\ExtractedArchive" }, "ExtractedArchive")).toBe(true)
  })
})

describe("acceptsTorrentPlacement and summarizeTorrentBatch", () => {
  const rules: FolderRule[] = [
    {
      id: "rule-1",
      name: "Courses",
      enabled: true,
      manual: false,
      conditions: [{ field: "source", operator: "is", value: "torrent", caseSensitive: false, join: "all" }],
      folder: "D:\\Courses",
      fileName: "",
      missingValues: "standIn",
      presetId: null,
      downloadRightAway: null,
      unpack: null,
    },
  ]

  it("rejects corrupt notATorrentFile and started moving/unpacking torrents", () => {
    const ready = byId(4)
    const rust = byId(5)
    const badFile = byId(8)
    const downloading = byId(9)

    expect(acceptsTorrentPlacement(ready)).toBe(true)
    expect(acceptsTorrentPlacement(rust)).toBe(true)
    expect(acceptsTorrentPlacement(downloading)).toBe(true)
    expect(acceptsTorrentPlacement(badFile)).toBe(false)
    expect(acceptsTorrentPlacement({ ...downloading, unpacking: true })).toBe(false)
    expect(acceptsTorrentPlacement({ ...downloading, state: "moving" })).toBe(false)
  })

  it("summarizes shared rules, folders, and applicable lifecycle buckets", () => {
    const readingUnmarked = byId(2)
    const ready = byId(4)
    const withRule = byId(5)
    const noPeers = byId(6)
    const badFile = byId(8)
    const downloading = byId(9)

    expect(canStartTorrent(ready)).toBe(true)
    expect(canStartTorrent(readingUnmarked)).toBe(true)
    expect(canStartTorrent(noPeers)).toBe(false)

    const summary = summarizeTorrentBatch([ready, withRule, badFile, noPeers, downloading], rules)
    expect(summary.total).toBe(5)
    expect(summary.eligiblePlacement.map((t) => t.id)).toEqual([4, 5, 6, 9])
    expect(summary.hasPickedRule).toBe(true)
    expect(summary.withPickedRuleCount).toBe(1)
    expect(summary.sharedRuleId).toBeNull()
    expect(summary.startable.map((t) => t.id)).toEqual([4, 5])
    expect(summary.pausable.map((t) => t.id)).toEqual([9])
    expect(summary.retryable.map((t) => t.id)).toEqual([6])
    expect(summary.started.map((t) => t.id)).toEqual([9])
  })

  it("detects uniform shared rule and folder when all eligible torrents agree", () => {
    const a: Torrent = { ...byId(4), ruleId: "rule-1", folder: "D:\\Custom" }
    const b: Torrent = { ...byId(5), ruleId: "rule-1", folder: "D:\\Custom" }
    const summary = summarizeTorrentBatch([a, b], rules)
    expect(summary.sharedRuleId).toBe("rule-1")
    expect(summary.sharedFolder).toBe("D:\\Custom")
  })
})

describe("torrentBatchActions", () => {
  it("builds lifecycle, placement, and both removal options when started torrents are included", () => {
    const onStart = vi.fn()
    const onRemoveKeepingFiles = vi.fn()
    const onRemoveWithFiles = vi.fn()
    const ready = byId(4)
    const downloading = byId(9)
    const actions = torrentBatchActions({
      torrents: [ready, downloading],
      rules: standIns.folderRules,
      ruleLabel: (n) => `Rule ${n}`,
      onStart,
      onPause: vi.fn(),
      onResume: vi.fn(),
      onStopSeeding: vi.fn(),
      onResumeSeeding: vi.fn(),
      onTryAgain: vi.fn(),
      onChooseRule: vi.fn(),
      onChooseFolder: vi.fn(),
      onResetFolder: vi.fn(),
      onRemoveKeepingFiles,
      onRemoveWithFiles,
    })

    const labels = actions.map((action) => action.label)
    expect(labels).toContain("Start 1 Torrent")
    expect(labels).toContain("Pause 1 Torrent")
    expect(labels).toContain("Apply a Rule to 2 Torrents…")
    expect(labels).toContain("Change Folder for 2 Torrents…")
    expect(labels).toContain("Remove 2 Torrents and Keep Files")
    expect(labels).toContain("Remove 2 Torrents and Delete Files")

    const start = actions.find((action) => action.label === "Start 1 Torrent")
    expect(start && "onSelect" in start).toBe(true)
    if (start && "onSelect" in start) start.onSelect()
    expect(onStart).toHaveBeenCalledWith([4])
  })

  it("disables Start with root-folder tooltip when startBlocked is true while leaving other actions enabled", () => {
    const ready = byId(4)
    const downloading = byId(9)
    const actions = torrentBatchActions({
      torrents: [ready, downloading],
      rules: standIns.folderRules,
      ruleLabel: (n) => `Rule ${n}`,
      startBlocked: true,
      onStart: vi.fn(),
      onPause: vi.fn(),
      onResume: vi.fn(),
      onStopSeeding: vi.fn(),
      onResumeSeeding: vi.fn(),
      onTryAgain: vi.fn(),
      onChooseRule: vi.fn(),
      onChooseFolder: vi.fn(),
      onResetFolder: vi.fn(),
      onRemoveKeepingFiles: vi.fn(),
      onRemoveWithFiles: vi.fn(),
    })

    const start = actions.find((action) => action.label === "Start 1 Torrent")
    expect(start).toBeDefined()
    expect(start && "tooltip" in start ? start.tooltip : undefined).toBe("Choose a Torrent Folder above to start")
    expect(start?.disabled).toBe(true)

    const pause = actions.find((action) => action.label === "Pause 1 Torrent")
    expect(pause?.disabled).toBe(false)
  })
})
