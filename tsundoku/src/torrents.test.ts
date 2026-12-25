import { describe, expect, it } from "vitest"
import type { Torrent } from "./bindings/Torrent"
import type { TorrentProgress } from "./bindings/TorrentProgress"
import type { VideoInfo } from "./bindings/VideoInfo"
import { DEFAULT_FILE_TYPES } from "./fileTypes"
import { strings } from "./strings"
import {
  addedMessage,
  addedTogether,
  dhtOn,
  TORRENT_FILTERS,
  canLocateFiles,
  canMoveFiles,
  canRestart,
  canResumeSeeding,
  canStop,
  canTryAgain,
  compactTorrentSize,
  fileProgress,
  fileProgressText,
  filesChangedNotice,
  filterCounts,
  fitsFilter,
  formatRatio,
  hoursField,
  networkLines,
  parseHoursField,
  parsePortField,
  parseProxyHostField,
  parseProxyPortField,
  parseRatioField,
  parsePeersField,
  parseSlowBelowField,
  parseSpeedLimitField,
  ratioField,
  peersField,
  proxyAddress,
  slowBelowField,
  speedLimitField,
  peersBySpeed,
  trackerAnswerText,
  trackerCopies,
  trackerName,
  picksFiles,
  showsFiles,
  torrentContentsSummary,
  typeProgressText,
  offersDefaultApps,
  openedByLine,
  readingStatus,
  shownTorrentFolder,
  torrentFolderMissing,
  torrentContents,
  torrentDestinationInfo,
  torrentNameContents,
  torrentNameShowsKind,
  torrentFilePath,
  torrentFolder,
  torrentFraction,
  torrentIdle,
  torrentKind,
  pieceRuns,
  torrentRing,
  torrentSlots,
  torrentTone,
  torrentHold,
  torrentRowButtonVariant,
  torrentRuns,
  torrentStage,
  torrentStreams,
  torrentTitle,
  unfinishedTorrentCount,
} from "./torrents"
import { AFTER_GROUPS, groupSortedNested, NO_GROUP, sortedBy, type GroupPlace } from "./arrange"
import type { Destination } from "./bindings/Destination"
import type { TorrentSort } from "./bindings/TorrentSort"
import { torrentGroup, torrentSize, torrentSortKey, torrentStatusGroup } from "./torrentList"

const HASH = "e4f19cf636409b72571766c2ae89c98fc21a109d"
const MB = 1024 * 1024

function torrent(fields: Partial<Torrent> = {}): Torrent {
  return {
    id: 1,
    infoHash: HASH,
    v1Hash: HASH,
    v2Hash: null,
    link: `magnet:?xt=urn:btih:${HASH}`,
    magnetLink: `magnet:?xt=urn:btih:${HASH}`,
    name: null,
    customName: null,
    state: "gettingFileList",
    problem: null,
    readingSince: null,
    video: null,
    destination: null,
    folder: null,
    ruleId: null,
    downloadFolder: null,
    trackers: [],
    progress: null,
    hold: null,
    addedAt: 0,
    finishedAt: null,
    lastDownload: null,
    startWhenRead: false,
    unpacking: false,
    unpackProblem: null,
    filesChanged: null,
    moveTo: null,
    moved: null,
    extractedTo: null,
    archivesCleaned: false,
    copied: false,
    ...fields,
  }
}

function progress(fields: Partial<TorrentProgress> = {}): TorrentProgress {
  return {
    id: 1,
    done: 300 * MB,
    wanted: 1200 * MB,
    checked: null,
    downloadSpeed: 0,
    uploadSpeed: 0,
    wireDownloadSpeed: 0,
    wireUploadSpeed: 0,
    peers: 0,
    seeds: 0,
    downloaded: 400 * MB,
    uploaded: 100 * MB,
    secondsLeft: null,
    stalled: false,
    seededSeconds: 0,
    seedingTarget: null,
    health: null,
    pieces: null,
    ...fields,
  }
}

/** A torrent started into a folder, in state. */
function started(state: Torrent["state"], fields: Partial<Torrent> = {}): Torrent {
  return torrent({ state, video: read([5, 7]), downloadFolder: String.raw`D:\Torrents`, ...fields })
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

  it("offers to pick files only among several, before it starts", () => {
    expect(picksFiles(torrent({ video: read([5, 7]) }))).toBe(true)
    expect(picksFiles(torrent({ video: read([5]) }))).toBe(false)
    expect(picksFiles(torrent())).toBe(false)
    expect(picksFiles(started("stopped"))).toBe(false)
  })
})

describe("torrentNameContents", () => {
  it("formats unstarted file counts and sizes inline for Slots and Rings, while leaving started Rows without size", () => {
    expect(torrentNameContents(torrent(), "tracker", true)).toEqual({ files: null, size: null })
    expect(torrentNameContents(started("downloading"), "tracker", false)).toEqual({ files: null, size: null })
    expect(
      torrentNameContents(
        { ...started("downloading"), video: read([300 * MB, 200 * MB, 100 * MB]) },
        "all",
        false,
      ),
    ).toEqual({ files: strings.torrents.fileCount(3), size: null })

    const oneFile = read([420 * MB])
    expect(torrentNameContents(torrent({ state: "ready", video: oneFile }), "tracker", true)).toEqual({
      files: null,
      size: "420.0 MB",
    })
    expect(torrentNameContents(torrent({ state: "ready", video: oneFile }), "all", true)).toEqual({
      files: strings.torrents.fileCount(1),
      size: "420.0 MB",
    })

    const multiAll = read([300 * MB, 200 * MB, 100 * MB])
    expect(torrentNameContents(torrent({ state: "ready", video: multiAll }), "tracker", true)).toEqual({
      files: strings.torrents.fileCount(3),
      size: "600.0 MB",
    })

    const multiPartial = read([300 * MB, 200 * MB, 100 * MB], [1])
    expect(torrentNameContents(torrent({ state: "ready", video: multiPartial }), "tracker", true)).toEqual({
      files: strings.torrents.pickedFileCount(2, 3),
      size: "400.0 MB",
    })
    expect(torrentNameContents(torrent({ state: "ready", video: multiPartial }), "all", true)).toEqual({
      files: strings.torrents.pickedFileCount(2, 3),
      size: "400.0 MB",
    })
  })
})

describe("torrentNameShowsKind", () => {
  it("shows inline file type in Rings only once the progress ring replaces the tile", () => {
    expect(torrentNameShowsKind(torrent({ state: "ready" }), null, "all")).toBe(false)
    expect(torrentNameShowsKind(started("downloading"), null, "all")).toBe(false)
    expect(torrentNameShowsKind(started("downloading"), progress(), "all")).toBe(true)
    expect(torrentNameShowsKind(started("seeding"), progress({ done: 1200 * MB, uploaded: 600 * MB }), "all")).toBe(true)
    expect(torrentNameShowsKind(started("finished"), progress({ done: 1200 * MB }), "all")).toBe(true)
    expect(torrentNameShowsKind(started("downloading"), progress(), "tracker")).toBe(false)
  })
})

describe("canTryAgain", () => {
  it("is for a magnet link whose peers didn't answer or whose read failed", () => {
    const attention = { state: "needsAttention" } as const
    expect(canTryAgain(torrent({ ...attention, problem: { kind: "noPeers", seconds: 180, withoutDht: false } }))).toBe(true)
    expect(canTryAgain(torrent({ ...attention, problem: { kind: "engine", detail: "boom" } }))).toBe(true)
    expect(canTryAgain(torrent({ ...attention, problem: { kind: "notAMagnet", link: "magnet:?dn=x" } }))).toBe(false)
    expect(
      canTryAgain(torrent({ ...attention, link: null, problem: { kind: "notATorrentFile", detail: "bad" } })),
    ).toBe(false)
    expect(canTryAgain(torrent())).toBe(false)
  })

  it("is for a download that stopped on an error or a tracker's refusal", () => {
    const refused = { kind: "trackerRefused", tracker: "udp://t.example.org:80", message: "unregistered" } as const
    expect(canTryAgain(started("needsAttention", { problem: refused }))).toBe(true)
    expect(canTryAgain(started("needsAttention", { problem: { kind: "download", detail: "disk full" } }))).toBe(true)
    expect(canTryAgain(torrent({ state: "needsAttention", problem: refused }))).toBe(false)
  })
})

describe("a started torrent's row", () => {
  it("says what it's doing, Stalled once nothing moved for a minute", () => {
    expect(torrentStage(torrent({ state: "ready" }), null)).toBeNull()
    expect(torrentStage(started("waiting"), progress())).toBe(strings.torrents.stages.waiting)
    expect(torrentStage(started("checking"), progress())).toBe(strings.torrents.stages.checking)
    expect(torrentStage(started("downloading"), progress())).toBe(strings.torrents.stages.downloading)
    expect(torrentStage(started("downloading"), progress({ stalled: true }))).toBe(strings.torrents.stages.stalled)
    expect(torrentStage(started("stopped"), progress())).toBe(strings.torrents.stages.stopped)
    expect(torrentStage(started("finished"), progress())).toBe(strings.torrents.stages.finished)
    expect(torrentStage(started("finished", { unpacking: true }), progress())).toBe(strings.torrents.stages.unpacking)
  })

  it("says Slow or No Peers by its health, No Peers before Stalled and Stalled before Slow", () => {
    const stages = strings.torrents.stages
    const downloading = started("downloading")
    expect(torrentStage(downloading, progress({ health: "good" }))).toBe(stages.downloading)
    expect(torrentStage(downloading, progress({ health: "slow" }))).toBe(stages.slow)
    expect(torrentStage(downloading, progress({ health: "slow", stalled: true }))).toBe(stages.stalled)
    expect(torrentStage(downloading, progress({ health: "noPeers", stalled: true }))).toBe(stages.noPeers)
  })

  it("takes its health's color while it downloads, the accent while it seeds, and none otherwise", () => {
    expect(torrentTone(started("downloading"), progress({ health: "slow" }))).toBe("slow")
    expect(torrentTone(started("downloading"), progress()), "not known yet").toBeNull()
    expect(torrentTone(started("downloading"), progress({ health: "good", stalled: true })), "Stalled").toBe("slow")
    expect(torrentTone(started("downloading"), progress({ health: "noPeers", stalled: true }))).toBe("noPeers")
    expect(torrentTone(started("downloading"), null)).toBeNull()
    expect(torrentTone(started("seeding"), progress())).toBe("seeding")
    expect(torrentTone(started("seeding"), progress({ checked: 0.5 })), "checked again").toBeNull()
    expect(torrentTone(started("stopped"), progress({ health: "good" }))).toBeNull()
    expect(torrentTone(started("finished"), progress()), "done, and done well").toBe("finished")
    expect(torrentTone(started("finished", { unpacking: true }), progress()), "still at work").toBeNull()
    expect(torrentIdle(started("stopped"))).toBe(true)
    expect(torrentIdle(started("waiting"))).toBe(true)
    expect(torrentIdle(started("checking"))).toBe(false)
    expect(torrentIdle(started("finished"))).toBe(false)
  })

  it("puts each stat in its own slot while it downloads, the ones its health is about marked", () => {
    const text = strings.torrents
    const slots = torrentSlots(
      started("downloading"),
      progress({ downloadSpeed: 2 * MB, uploadSpeed: 512 * 1024, peers: 12, seeds: 3, secondsLeft: 450, health: "good" }),
    )
    expect(slots).toEqual({
      stage: text.stages.downloading,
      percent: "25%",
      size: text.progress("300.0 MB", "1.2 GB"),
      downloadSpeed: "2.0 MB/s",
      uploadSpeed: "512.0 KB/s",
      peers: "3 / 12",
      ratio: "0.08",
      timeLeft: "7:30",
      note: null,
      culprits: [],
    })
    expect(torrentSlots(started("downloading"), progress()).timeLeft, "nothing coming").toBe(text.slots.noTimeLeft)
    expect(torrentSlots(started("downloading"), progress({ health: "slow" })).culprits).toEqual(["downloadSpeed"])
    expect(torrentSlots(started("downloading"), progress({ health: "noPeers" })).culprits).toEqual(["downloadSpeed", "peers"])
  })

  it("leaves the slots that don't apply empty", () => {
    const text = strings.torrents
    expect(torrentSlots(started("stopped"), progress())).toMatchObject({
      stage: text.stages.stopped,
      percent: "25%",
      size: text.progress("300.0 MB", "1.2 GB"),
      downloadSpeed: null,
      uploadSpeed: null,
      peers: null,
      ratio: "0.08",
      timeLeft: null,
    })
    expect(torrentSlots(started("finished"), progress({ done: 1200 * MB }))).toMatchObject({
      percent: null,
      size: "1.2 GB",
      ratio: "0.08",
    })
    expect(torrentSlots(started("checking"), progress({ checked: 0.426 })).percent).toBe("42%")
    expect(torrentSlots(torrent({ state: "ready" }), null)).toMatchObject({ stage: null, size: null, ratio: null })
  })

  it("has a ratio of what it uploaded over the size of its files, whatever it downloaded", () => {
    expect(formatRatio(progress({ wanted: 0, done: 0 }))).toBeNull()
    expect(formatRatio(progress({ wanted: 100, downloaded: 100, uploaded: 150 }))).toBe("1.50")
    expect(formatRatio(progress({ downloaded: 0, uploaded: 300 * MB })), "its files were there already").toBe("0.25")
  })

  it("says Seeding, with its ratio, upload speed, peers and when it stops", () => {
    const text = strings.torrents
    const seeding = started("seeding")
    const seedingProgress = progress({
      done: 1200 * MB,
      uploaded: 600 * MB,
      uploadSpeed: 1024 * 1024,
      peers: 4,
      seedingTarget: { kind: "ratioOrTime", ratioHundredths: 100, secondsLeft: 3661 },
    })
    expect(torrentStage(seeding, seedingProgress)).toBe(text.stages.seeding)
    expect(torrentSlots(seeding, seedingProgress)).toMatchObject({
      size: "1.2 GB",
      downloadSpeed: null,
      uploadSpeed: "1.0 MB/s",
      peers: "4 peers",
      ratio: "0.50 of 1.00",
      timeLeft: "1:01:01",
      note: null,
    })
    expect(torrentSlots(seeding, progress({ uploaded: 600 * MB, seedingTarget: { kind: "untilStopped" } }))).toMatchObject({
      ratio: "0.50",
      timeLeft: null,
      note: text.untilStopped,
    })
    // Its files checked again: that's what it does.
    expect(torrentStage(seeding, progress({ checked: 0.3 }))).toBe(text.stages.checking)
    expect(torrentSlots(seeding, progress({ checked: 0.3 })).percent).toBe("30%")
  })

  it("says its files changed, unless they're found missing", () => {
    const changed = "notes.txt: another size than it had"
    expect(filesChangedNotice(started("downloading", { filesChanged: changed }))).toBe(changed)
    expect(
      filesChangedNotice(
        started("needsAttention", {
          filesChanged: changed,
          problem: { kind: "filesGone", folder: "D:\\Torrents", detail: "notes.txt" },
        }),
      ),
    ).toBeNull()
  })

  it("offers Locate Files… only to a download whose files went, a finished one leaving for History", () => {
    expect(TORRENT_FILTERS as readonly string[]).not.toContain("filesMissing")
    const gone = started("needsAttention", { problem: { kind: "filesGone", folder: "D:\\T", detail: "a.txt" } })
    expect(canLocateFiles(gone)).toBe(true)
    expect(canTryAgain(gone)).toBe(true)
    expect(canMoveFiles(gone)).toBe(false)
    expect(canLocateFiles(started("finished"))).toBe(false)
  })

  it("moves a started torrent's files unless they move, unpack, went missing or failed to move", () => {
    for (const state of ["waiting", "checking", "downloading", "stopped", "seeding", "finished"] as const) {
      expect(canMoveFiles(started(state)), state).toBe(true)
    }
    expect(canMoveFiles(torrent({ state: "ready" })), "before Start, the destination line picks it").toBe(false)
    expect(canMoveFiles(started("moving"))).toBe(false)
    expect(canMoveFiles(started("finished", { unpacking: true }))).toBe(false)
    expect(canMoveFiles(started("needsAttention", { problem: { kind: "download", detail: "disk full" } }))).toBe(true)
    expect(
      canMoveFiles(started("needsAttention", { problem: { kind: "moveFailed", folder: "D:\\T", detail: "in use" } })),
    ).toBe(false)
    expect(canRestart(started("moving"))).toBe(true)
    expect(canRestart(torrent({ state: "ready" }))).toBe(false)
  })

  it("offers Stop Seeding while it seeds, and Resume Seeding once finished", () => {
    expect(canResumeSeeding(started("finished"))).toBe(true)
    expect(canResumeSeeding(started("seeding"))).toBe(false)
    expect(canResumeSeeding(torrent({ state: "finished" })), "never started here").toBe(false)
    expect(canStop(started("seeding")), "Stop Seeding, not Pause").toBe(false)
    expect(torrentRuns(started("seeding")), "the close question doesn't ask").toBe(false)
    expect(torrentStreams(started("seeding"))).toBe(true)
  })

  it("fills its bar with what's done, or checked while checking", () => {
    expect(torrentFraction(started("downloading"), progress())).toBe(0.25)
    expect(torrentFraction(started("checking"), progress({ checked: 0.6 }))).toBe(0.6)
    expect(torrentFraction(started("downloading"), progress({ wanted: 0, done: 0 }))).toBe(0)
    expect(torrentFraction(started("downloading"), null)).toBeUndefined()
  })

  it("offers Pause while it runs or waits", () => {
    expect(["waiting", "checking", "downloading"].every((state) => canStop(started(state as Torrent["state"])))).toBe(true)
    expect(canStop(started("stopped"))).toBe(false)
    expect(canStop(started("finished"))).toBe(false)
  })

  it("says Moving and where while its files move into its folder, and Try Again when they couldn't", () => {
    const text = strings.torrents
    const watched = String.raw`G:\Hydrus Network\Import`
    const moving = started("moving", { moveTo: watched, moved: 900 * MB })
    const complete = progress({ done: 1200 * MB })
    expect(torrentStage(moving, complete)).toBe(text.stages.moving)
    expect(torrentSlots(moving, complete)).toMatchObject({ percent: "75%", note: text.movingTo(watched) })
    expect(torrentSlots({ ...moving, moved: null }, complete).percent).toBeNull()
    expect(torrentFraction(moving, complete)).toBe(0.75)
    expect(fitsFilter(moving, complete, "downloading")).toBe(true)
    expect(canStop(moving), "it moves on by itself, even after a restart").toBe(false)
    expect(
      canTryAgain(started("needsAttention", { problem: { kind: "moveFailed", folder: watched, detail: "in use" } })),
    ).toBe(true)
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

describe("the filters", () => {
  const moving = progress({ downloadSpeed: 1000 })
  const stalled = progress({ stalled: true })
  const list: [Torrent, TorrentProgress | null][] = [
    [torrent({ id: 1 }), null],
    [torrent({ id: 2, state: "ready", video: read([5]) }), null],
    [started("waiting", { id: 3 }), progress()],
    [started("checking", { id: 4 }), progress({ checked: 0.5 })],
    [started("downloading", { id: 5 }), moving],
    [started("downloading", { id: 6 }), stalled],
    [started("downloading", { id: 7 }), progress()],
    [started("stopped", { id: 8 }), progress()],
    [started("finished", { id: 9 }), progress()],
    [started("seeding", { id: 12 }), progress({ uploadSpeed: 2000 })],
    [started("seeding", { id: 13 }), progress()],
    [started("needsAttention", { id: 10, problem: { kind: "download", detail: "disk full" } }), progress()],
    [torrent({ id: 11, state: "needsAttention", problem: { kind: "noPeers", seconds: 180, withoutDht: false } }), null],
  ]
  const progressById = new Map(list.map(([each, value]) => [each.id, value]))

  it("sort each torrent by its state, and by its progress for Active and Stalled", () => {
    const ids = (filter: Parameters<typeof fitsFilter>[2]) =>
      list.filter(([each, value]) => fitsFilter(each, value, filter)).map(([each]) => each.id)
    expect(ids("all")).toHaveLength(13)
    expect(ids("ready")).toEqual([2])
    expect(ids("downloading")).toEqual([3, 4, 5, 6, 7])
    expect(ids("seeding")).toEqual([12, 13])
    expect(ids("active")).toEqual([5, 12])
    expect(ids("stalled")).toEqual([6])
    expect(ids("stopped")).toEqual([8])
    expect(ids("finished")).toEqual([9])
    expect(ids("needsAttention")).toEqual([10, 11])
  })

  it("count them", () => {
    const counts = filterCounts(
      list.map(([each]) => each),
      (each) => progressById.get(each.id) ?? null,
    )
    expect(counts).toEqual({
      all: 13,
      ready: 1,
      downloading: 5,
      seeding: 2,
      active: 2,
      stalled: 1,
      stopped: 1,
      finished: 1,
      needsAttention: 2,
    })
  })
})

describe("the details panel", () => {
  it("never shows a file left out as downloaded", () => {
    const text = strings.torrents.details
    expect(fileProgressText({ path: "a", size: 200, picked: true, done: 50 })).toBe(text.percent(25))
    expect(fileProgressText({ path: "b", size: 200, picked: false, done: null })).toBe(text.notPicked)
    expect(fileProgressText({ path: "c", size: 200, picked: true, done: null })).toBe(text.notKnown)
    expect(fileProgressText({ path: "d", size: 0, picked: true, done: 0 })).toBe(text.percent(100))
  })

  it("says each tracker's last answer", () => {
    const text = strings.torrents.details
    expect(trackerAnswerText({ kind: "notYet" })).toBe(text.trackerNotYet)
    expect(trackerAnswerText({ kind: "working", peers: 50 })).toBe(text.trackerWorking(50))
    expect(trackerAnswerText({ kind: "refused", message: "unregistered torrent" })).toBe(
      text.trackerRefused("unregistered torrent"),
    )
    expect(trackerAnswerText({ kind: "unreachable", message: "timed out" })).toBe(text.trackerUnreachable("timed out"))
  })

  it("lists the fastest peers first", () => {
    const peer = (address: string, downloadSpeed: number, uploadSpeed: number) => ({
      address,
      client: "x",
      downloadSpeed,
      uploadSpeed,
      progress: 1,
    })
    expect(
      peersBySpeed([peer("b", 10, 0), peer("a", 10, 0), peer("c", 5, 50)]).map((each) => each.address),
    ).toEqual(["c", "a", "b"])
  })
})

describe("what Copy copies", () => {
  const trackers = [
    { url: "udp://tracker.example.org:1337/announce", name: "tracker.example.org" },
    { url: "https://tracker.example.org/announce?passkey=x", name: "tracker.example.org" },
    { url: "udp://[2001:db8::1]:6969", name: "2001:db8::1" },
  ]

  it("gives every tracker's address, and each name once, in the torrent's order", () => {
    expect(trackerCopies(trackers)).toEqual({
      urls: [
        "udp://tracker.example.org:1337/announce",
        "https://tracker.example.org/announce?passkey=x",
        "udp://[2001:db8::1]:6969",
      ],
      names: ["tracker.example.org", "2001:db8::1"],
    })
    expect(trackerCopies([])).toEqual({ urls: [], names: [] })
    expect(strings.torrents.copy.trackerUrls(3).label).toBe("Copy Tracker URLs")
    expect(strings.torrents.copy.trackerNames(1).label).toBe("Copy Tracker Name")
  })

  it("names a tracker the panel lists by its address", () => {
    expect(trackerName(trackers, "udp://[2001:db8::1]:6969")).toBe("2001:db8::1")
    expect(trackerName(trackers, "udp://other.example.net:80")).toBe("udp://other.example.net:80")
  })

  it("copies the folder it started in, else the one picked, else the rules'", () => {
    const destination = { folder: String.raw`D:\Rules`, source: { kind: "rule", number: 1 } } as const
    expect(torrentFolder(torrent({ destination }))).toBe(String.raw`D:\Rules`)
    expect(torrentFolder(torrent({ destination, folder: String.raw`D:\Picked` }))).toBe(String.raw`D:\Picked`)
    expect(
      torrentFolder(torrent({ destination, folder: String.raw`D:\Picked`, downloadFolder: String.raw`D:\Started` })),
    ).toBe(String.raw`D:\Started`)
    expect(
      torrentFolder(
        torrent({
          destination,
          folder: String.raw`D:\Picked`,
          downloadFolder: String.raw`D:\Root`,
          extractedTo: String.raw`D:\Extracted`,
        }),
      ),
    ).toBe(String.raw`D:\Extracted`)
    expect(torrentFolder(torrent())).toBeNull()
  })

  it("hides Resume Seeding once the seeding archive was cleaned after seeding", () => {
    expect(canResumeSeeding(started("finished"))).toBe(true)
    expect(canResumeSeeding(started("finished", { archivesCleaned: true }))).toBe(false)
  })

  it("puts a file's path in the torrent after its folder's, with Windows' backslashes", () => {
    expect(torrentFilePath(String.raw`D:\Torrents`, "Course/Week 1/intro.mp4")).toBe(
      String.raw`D:\Torrents\Course\Week 1\intro.mp4`,
    )
    expect(torrentFilePath("D:\\", "image.iso")).toBe(String.raw`D:\image.iso`)
  })
})

describe("Settings → Torrents' fields", () => {
  it("show and read a ratio in hundredths, with a point or a comma", () => {
    expect(ratioField(100)).toBe("1.00")
    expect(ratioField(150)).toBe("1.50")
    expect(parseRatioField("1.5")).toBe(150)
    expect(parseRatioField(" 2,25 ")).toBe(225)
    expect(parseRatioField("0.001"), "a hundredth at least").toBe(1)
    for (const wrong of ["", "0", "-1", "abc", "1.2.3"]) expect(parseRatioField(wrong), wrong).toBeNull()
  })

  it("show a time in hours and keep it in minutes, so a test can set a short one", () => {
    expect(hoursField(24 * 60)).toBe("24")
    expect(hoursField(30)).toBe("0.5")
    expect(parseHoursField("24")).toBe(1440)
    expect(parseHoursField("0,05")).toBe(3)
    expect(parseHoursField("0.001"), "a minute at least").toBe(1)
    expect(parseHoursField("never")).toBeNull()
  })

  it("show and read a speed limit in KiB/s or with K, M or G, empty or 0 for none", () => {
    expect(speedLimitField(null)).toBe("")
    expect(speedLimitField(512 * 1024)).toBe("512K")
    expect(speedLimitField(100 * 1024)).toBe("100K")
    expect(speedLimitField(10 * 1024 * 1024)).toBe("10M")
    expect(speedLimitField(1.5 * 1024 * 1024 * 1024)).toBe("1.5G")
    expect(parseSpeedLimitField("512")).toBe(512 * 1024)
    expect(parseSpeedLimitField("100")).toBe(100 * 1024)
    expect(parseSpeedLimitField("512k")).toBe(512 * 1024)
    expect(parseSpeedLimitField("10m")).toBe(10 * 1024 * 1024)
    expect(parseSpeedLimitField("1.5G")).toBe(1.5 * 1024 * 1024 * 1024)
    expect(parseSpeedLimitField("")).toBe("none")
    expect(parseSpeedLimitField(" 0 ")).toBe("none")
    expect(parseSpeedLimitField("0M")).toBe("none")
    expect(parseSpeedLimitField("fast")).toBeNull()
    expect(parseSpeedLimitField("-5M")).toBeNull()
    expect(parseSpeedLimitField("2 MB")).toBeNull()
  })

  it("show and read the most peers per torrent, empty for the engine's own", () => {
    expect(peersField(null)).toBe("")
    expect(peersField(50)).toBe("50")
    expect(parsePeersField("")).toBe("engine")
    expect(parsePeersField(" 50 ")).toBe(50)
    expect(parsePeersField("2")).toBe(2)
    expect(parsePeersField("1000")).toBe(1000)
    for (const wrong of ["1", "0", "1001", "2.5", "many", "-3"]) expect(parsePeersField(wrong), wrong).toBeNull()
  })

  it("read a port from 1024 to 65535, a whole number only", () => {
    expect(parsePortField("36245")).toBe(36245)
    expect(parsePortField(" 1024 ")).toBe(1024)
    expect(parsePortField("65535")).toBe(65535)
    for (const wrong of ["", "80", "1023", "65536", "3624.5", "port", "-1"]) expect(parsePortField(wrong), wrong).toBeNull()
  })
})

describe("what Settings → Torrents says of the network", () => {
  const text = strings.settings.network
  const lines = (status: Parameters<typeof networkLines>[0]) =>
    networkLines(status, 36245).map((line) => [line.tone, line.message, line.detail])

  it("says nothing is known before the engine runs", () => {
    expect(lines({ kind: "notRunning" })).toEqual([["neutral", text.notRunning, undefined]])
  })

  it("says where it listens, the router's answer and whether a peer connected in, and never more", () => {
    expect(
      lines({
        kind: "running",
        listening: { kind: "listening" },
        forwarding: { kind: "noAnswer" },
        connectedInV4: false,
        connectedInV6: false,
      }),
    ).toEqual([
      ["success", "Listening on port 36245.", undefined],
      ["neutral", text.noAnswer, undefined],
      ["neutral", text.notConnectedInYet, undefined],
    ])
    expect(
      lines({
        kind: "running",
        listening: { kind: "listening" },
        forwarding: { kind: "forwarded", port: 36245, by: "upnp" },
        connectedInV4: true,
        connectedInV6: false,
      }),
    ).toEqual([
      ["success", "Listening on port 36245.", undefined],
      ["success", "Your router forwards it (UPnP).", undefined],
      ["success", "A peer from outside your network has connected in over IPv4, so the port can be reached.", undefined],
    ])
    expect(
      lines({
        kind: "running",
        listening: { kind: "listening" },
        forwarding: { kind: "noAnswer" },
        connectedInV4: false,
        connectedInV6: true,
      })[2],
      "over IPv6 alone, nothing is said of the port forwarded",
    ).toEqual(["success", text.connectedInV6Only, undefined])
  })

  it("names another port the router or the system gave, and why the port wasn't opened when known", () => {
    expect(
      lines({
        kind: "running",
        listening: { kind: "elsewhere", port: 36246, taken: true },
        forwarding: { kind: "forwarded", port: 51000, by: "natPmp" },
        connectedInV4: false,
        connectedInV6: false,
      }).slice(0, 2),
    ).toEqual([
      ["warning", "Another program holds port 36245, so it listens on port 36246 instead.", undefined],
      ["success", "Your router forwards its port 51000 to it (NAT-PMP).", undefined],
    ])
    expect(
      lines({
        kind: "running",
        listening: { kind: "failed", taken: false, error: "access denied" },
        forwarding: { kind: "failed", error: "conflict", by: "upnp" },
        connectedInV4: false,
        connectedInV6: false,
      }).slice(0, 2),
    ).toEqual([
      ["danger", "Port 36245 couldn't be opened, so no peer can connect in.", "access denied"],
      ["warning", "Your router answered, and didn't forward it (UPnP).", "conflict"],
    ])
    expect(
      lines({
        kind: "running",
        listening: { kind: "opening" },
        forwarding: { kind: "off" },
        connectedInV4: false,
        connectedInV6: false,
      })[1],
    ).toEqual(["neutral", text.forwardingOff, undefined])
  })
})

describe("the proxy in Settings → Torrents", () => {
  const text = strings.settings.network

  it("reads its host and port, an empty host for none", () => {
    expect(parseProxyHostField("  proxy.example.org ")).toBe("proxy.example.org")
    expect(parseProxyHostField("")).toBe("none")
    expect(parseProxyHostField("proxy example")).toBeNull()
    expect(parseProxyPortField("1080")).toBe(1080)
    expect(parseProxyPortField("1")).toBe(1)
    for (const wrong of ["", "0", "65536", "10.80", "socks"]) expect(parseProxyPortField(wrong), wrong).toBeNull()
    expect(proxyAddress("10.64.0.1", 1080)).toBe("10.64.0.1:1080")
    expect(proxyAddress("::1", 1080)).toBe("[::1]:1080")
  })

  it("says everything goes through it, and whether peers are reached or it failed", () => {
    const lines = (connected: boolean, error: string | null) =>
      networkLines({ kind: "proxied", connected, error }, 36245, "10.64.0.1:1080").map((line) => [
        line.tone,
        line.message,
        line.detail,
      ])
    expect(lines(false, null)).toEqual([
      ["neutral", text.proxied("10.64.0.1:1080"), undefined],
      ["neutral", text.proxyNotConnected, undefined],
    ])
    expect(lines(true, "an old error")[1]).toEqual(["success", text.proxyConnected, undefined])
    expect(lines(false, "connect: refused")[1]).toEqual(["danger", text.proxyFailed, "connect: refused"])
  })

  it("leaves the DHT off while it's set", () => {
    const proxy = { host: "10.64.0.1", port: 1080, user: "", hasPassword: false, password: null }
    expect(dhtOn({ dht: true, proxy: null })).toBe(true)
    expect(dhtOn({ dht: true, proxy })).toBe(false)
    expect(dhtOn({ dht: false, proxy: null })).toBe(false)
  })
})

describe("the folder .torrent files are taken from", () => {
  const downloads = "C:\\Users\\You\\Downloads"
  const off = { on: false, folder: null, recycle: false }

  it("shows the folder picked, else the one the core gives", () => {
    expect(shownTorrentFolder(off, { folder: downloads, state: "off" })).toBe(downloads)
    expect(shownTorrentFolder({ ...off, folder: "D:\\Torrents" }, { folder: downloads, state: "off" })).toBe(
      "D:\\Torrents",
    )
    expect(shownTorrentFolder(off, undefined)).toBe("")
  })

  it("says it can't be found only when the core says so", () => {
    expect(torrentFolderMissing({ folder: downloads, state: "missing" })).toBe(true)
    expect(torrentFolderMissing({ folder: downloads, state: "looking" })).toBe(false)
    expect(torrentFolderMissing(undefined)).toBe(false)
  })
})

describe("who opens magnet links and .torrent files", () => {
  it("says Tsundoku as a success, another app as a warning only while the switch asks for Tsundoku", () => {
    expect(openedByLine("magnet", { kind: "thisCopy" }, true)).toEqual({
      tone: "success",
      message: "Windows opens magnet links with Tsundoku.",
    })
    expect(openedByLine("torrentFiles", { kind: "otherApp", name: "qBittorrent" }, true)).toEqual({
      tone: "warning",
      message: "Windows opens .torrent files with qBittorrent.",
    })
    expect(openedByLine("torrentFiles", { kind: "otherApp", name: "qBittorrent" }, false).tone).toBe("neutral")
    expect(openedByLine("magnet", { kind: "otherCopy", path: "E:/Portable/Tsundoku.exe" }, true)).toEqual({
      tone: "warning",
      message: "Windows opens magnet links with another copy of Tsundoku.",
      detail: "E:/Portable/Tsundoku.exe",
    })
    expect(openedByLine("magnet", { kind: "windowsAsks" }, true)).toEqual({
      tone: "neutral",
      message: "Windows asks which app to open magnet links with.",
    })
    expect(openedByLine("torrentFiles", { kind: "nobody" }, false).message).toBe("No app opens .torrent files.")
  })

  it("offers Windows' settings only while a switch is on and Tsundoku doesn't open them", () => {
    const status = {
      magnet: { kind: "thisCopy" },
      torrentFiles: { kind: "otherApp", name: "qBittorrent" },
      defaultAppsPage: "ms-settings:defaultapps?registeredAppUser=Tsundoku",
    } as const
    expect(offersDefaultApps(status, { magnet: true, torrentFiles: false })).toBe(false)
    expect(offersDefaultApps(status, { magnet: true, torrentFiles: true })).toBe(true)
    expect(offersDefaultApps(status, { magnet: false, torrentFiles: false })).toBe(false)
  })
})

describe("the Torrents view's sorts", () => {
  const order = (torrents: Torrent[], sort: TorrentSort, descending = false) =>
    sortedBy(torrents, descending, (each) => torrentSortKey(each, each.progress, sort)).map((each) => each.id)

  it("sorts by name as people read it, a nameless one by its hash", () => {
    const torrents = [
      torrent({ id: 1, name: "Part 10" }),
      torrent({ id: 2, name: "Part 2" }),
      torrent({ id: 3, name: null }),
    ]
    expect(order(torrents, "name")).toEqual([3, 2, 1])
  })

  it("sorts by the size of the files picked, those not read yet last whichever the direction", () => {
    const torrents = [
      torrent({ id: 1 }),
      torrent({ id: 2, state: "ready", video: read([300 * MB, 200 * MB], [0]) }),
      started("downloading", { id: 3, progress: progress({ wanted: 900 * MB }) }),
      torrent({ id: 4, state: "ready", video: read([500 * MB]) }),
    ]
    expect(torrentSize(torrents[1], null)).toBe(200 * MB)
    expect(order(torrents, "size")).toEqual([2, 4, 3, 1])
    expect(order(torrents, "size", true)).toEqual([3, 4, 2, 1])
  })

  it("counts a torrent that hasn't started as nothing downloaded", () => {
    const torrents = [
      started("finished", { id: 1, progress: progress({ done: 1200 * MB }) }),
      torrent({ id: 2, state: "ready", video: read([5]) }),
      started("downloading", { id: 3, progress: progress() }),
    ]
    expect(order(torrents, "progress", true)).toEqual([1, 3, 2])
  })

  it("sorts by speed, peers and seeds only those running, by their latest progress", () => {
    const fast = started("downloading", { id: 1, progress: progress({ downloadSpeed: 900, peers: 3, seeds: 1 }) })
    const slow = started("downloading", { id: 2, progress: progress({ downloadSpeed: 100, peers: 8, seeds: 4 }) })
    const seeding = started("seeding", { id: 3, progress: progress({ uploadSpeed: 500, peers: 2 }) })
    // What a stopped torrent kept of its last run doesn't count.
    const stopped = started("stopped", { id: 4, progress: progress({ downloadSpeed: 5000, uploadSpeed: 5000 }) })
    const torrents = [stopped, slow, seeding, fast]
    expect(order(torrents, "downloadSpeed", true)).toEqual([1, 2, 3, 4])
    expect(order(torrents, "downloadSpeed")).toEqual([3, 2, 1, 4])
    expect(order(torrents, "uploadSpeed", true)).toEqual([3, 2, 1, 4])
    expect(order(torrents, "peers", true)).toEqual([2, 1, 3, 4])
    expect(order(torrents, "seeds", true)).toEqual([2, 1, 3, 4])

    const latest = progress({ downloadSpeed: 2000 })
    expect(torrentSortKey(slow, latest, "downloadSpeed").value).toBe(2000)
  })

  it("sorts by ratio, time left and when it finished, those without one last", () => {
    const torrents = [
      started("downloading", { id: 1, progress: progress({ uploaded: 600 * MB, secondsLeft: 90 }) }),
      started("seeding", { id: 2, progress: progress({ uploaded: 1800 * MB, secondsLeft: 10 }), finishedAt: 50 }),
      torrent({ id: 3, state: "ready", video: read([5]) }),
      started("finished", { id: 4, progress: progress({ uploaded: 0 }), finishedAt: 20 }),
    ]
    expect(order(torrents, "ratio", true)).toEqual([2, 1, 4, 3])
    expect(order(torrents, "timeLeft")).toEqual([1, 2, 3, 4])
    expect(order(torrents, "finished")).toEqual([4, 2, 1, 3])
  })
})

describe("the Torrents view's groups", () => {
  const FOLDER = String.raw`D:\Torrents`
  const ruleGroupOf = (destination: Destination): GroupPlace => ({
    key: `rule:${destination.folder}`,
    label: destination.folder,
    rank: 0,
  })
  const keys = (torrents: Torrent[], group: "tracker" | "destination" | "rule", byStatus = false) =>
    groupSortedNested(
      torrents,
      byStatus ? torrentStatusGroup : null,
      (each) => torrentGroup(each, group, ruleGroupOf, byStatus),
    ).map((each) => [each.key, ...(each.subgroups ?? []).map((subgroup) => subgroup.key)])

  it("groups where torrents stand, those moving data first and waiting or checking as downloading", () => {
    const statuses = [
      started("finished", { id: 1 }),
      started("waiting", { id: 2 }),
      started("checking", { id: 3 }),
      torrent({ id: 4 }),
      started("seeding", { id: 5 }),
    ].map(torrentStatusGroup)
    expect(statuses.map((status) => status.key)).toEqual(["finished", "downloading", "downloading", "reading", "seeding"])
    expect(statuses[3].label).toBe(strings.torrents.statusGroups.reading)
    expect(statuses[1].rank).toBeLessThan(statuses[4].rank)
    expect(statuses[4].rank).toBeLessThan(statuses[0].rank)
  })

  it("groups by the first tracker's name, those without a tracker after the others", () => {
    const tracker = (url: string, name: string) => ({ url, name })
    const torrents = [
      torrent({ id: 1, trackers: [] }),
      torrent({ id: 2, trackers: [tracker("udp://b.example.org:80", "b.example.org"), tracker("udp://a.example.org", "a.example.org")] }),
      torrent({ id: 3, trackers: [tracker("https://A.example.org/announce", "A.example.org")] }),
    ]
    expect(keys(torrents, "tracker")).toEqual([["tracker:a.example.org"], ["tracker:b.example.org"], ["no-tracker"]])
  })

  it("groups by folder, one not read yet under where it stands, after the others", () => {
    const torrents = [
      torrent({ id: 1 }),
      torrent({ id: 2, state: "ready", video: read([5]), destination: { folder: FOLDER, source: { kind: "downloadFolder" } } }),
      started("downloading", { id: 3 }),
    ]
    const groups = groupSortedNested(torrents, null, (each) => torrentGroup(each, "destination", ruleGroupOf, false))
    expect(groups.map((group) => group.items.map((each) => each.id))).toEqual([[2, 3], [1]])
    expect(groups[1].key).toBe("reading")
    expect(groups[1].rank).toBeGreaterThan(AFTER_GROUPS)
    expect(torrentGroup(torrents[0], "destination", ruleGroupOf, true)).toBe(NO_GROUP)
  })

  it("groups by rule: the folder picked, what the rules say while they give the folder it started in, else an unknown rule", () => {
    const destination: Destination = { folder: FOLDER, source: { kind: "rule", number: 1 } }
    const picked = torrent({ id: 1, state: "ready", video: read([5]), destination, folder: String.raw`E:\Picked` })
    const ready = torrent({ id: 2, state: "ready", video: read([5]), destination })
    const same = started("downloading", { id: 3, destination, downloadFolder: String.raw`d:\torrents` })
    const moved = started("seeding", { id: 4, destination, downloadFolder: String.raw`D:\Elsewhere` })
    expect(torrentGroup(picked, "rule", ruleGroupOf, false).key).toBe(String.raw`chosen:e:\picked`)
    expect(torrentGroup(ready, "rule", ruleGroupOf, false).key).toBe(`rule:${FOLDER}`)
    expect(torrentGroup(same, "rule", ruleGroupOf, false).key).toBe(`rule:${FOLDER}`)
    expect(torrentGroup(moved, "rule", ruleGroupOf, false).key).toBe(String.raw`unknown-rule:d:\elsewhere`)
    // Downloading in the Unfinished folder, by the folder its files move into.
    const apart = started("downloading", { id: 5, destination, downloadFolder: String.raw`D:\Unfinished\abc`, moveTo: FOLDER })
    expect(torrentGroup(apart, "rule", ruleGroupOf, false).key).toBe(`rule:${FOLDER}`)
    expect(torrentGroup(apart, "destination", ruleGroupOf, false).key).toBe(String.raw`folder:d:\torrents`)
    // Pure-archive torrent extracting into destination while seeding in root Download Folder.
    const split = started("seeding", {
      id: 6,
      destination,
      downloadFolder: String.raw`D:\Downloads`,
      extractedTo: FOLDER,
    })
    expect(torrentGroup(split, "rule", ruleGroupOf, false).key).toBe(`rule:${FOLDER}`)
    expect(torrentGroup(split, "destination", ruleGroupOf, false).key).toBe(String.raw`folder:d:\torrents`)
    expect(torrentStatusGroup(started("moving", { moveTo: FOLDER })).key).toBe("downloading")
    // Until the rules are read, under where it stands.
    expect(torrentGroup(ready, "rule", null, false).key).toBe("ready")
  })

  it("groups by status, then by the other grouping within each", () => {
    const torrents = [
      started("seeding", { id: 1, trackers: [{ url: "udp://x.org", name: "x.org" }] }),
      started("downloading", { id: 2, trackers: [] }),
      started("seeding", { id: 3, trackers: [] }),
    ]
    expect(keys(torrents, "tracker", true)).toEqual([
      ["downloading", "no-tracker"],
      ["seeding", "tracker:x.org", "no-tracker"],
    ])
  })
})

describe("a torrent's tile", () => {
  const holding = (files: [string, number, boolean?][]): Torrent =>
    torrent({
      video: {
        ...read([1, 1]),
        sharedFiles: files.map(([path, size, picked = true]) => ({ path, size, picked })),
      },
    })

  it("shows the type of at least half of its files picked, by size", () => {
    expect(torrentKind(holding([["Movie/movie.mkv", 900], ["Movie/movie.srt", 1], ["Movie/info.nfo", 1]]), DEFAULT_FILE_TYPES)).toBe("videos")
    expect(torrentKind(holding([["Album/1.flac", 40], ["Album/booklet.jpg", 35], ["Album/scans.zip", 25]]), DEFAULT_FILE_TYPES)).toBe("mixed")
    expect(torrentKind(holding([["debian.iso", 4000], ["SHA256SUMS", 1]]), DEFAULT_FILE_TYPES)).toBe("discImages")
    expect(
      torrentKind(holding([["Pack/video.mp4", 900, false], ["Pack/a.png", 10], ["Pack/b.png", 10]]), DEFAULT_FILE_TYPES),
      "only the files picked",
    ).toBe("images")
    expect(torrentKind(holding([["Pack/a.bin.txt", 0], ["Pack/b.txt", 0]]), DEFAULT_FILE_TYPES), "empty files count").toBe("documents")
  })

  it("goes by its name for a torrent of one file, which lists none", () => {
    expect(torrentKind(torrent({ name: "debian-13.2.0-amd64-DVD-1.iso", video: read([4000]) }), DEFAULT_FILE_TYPES)).toBe("discImages")
    expect(torrentKind(torrent({ name: "Sintel.2010.4K.mkv", video: read([900]) }), DEFAULT_FILE_TYPES)).toBe("videos")
    expect(torrentKind(torrent({ name: "A Folder", video: read([900]) }), DEFAULT_FILE_TYPES)).toBe("other")
  })

  it("shows a magnet before its file list is read", () => {
    expect(torrentKind(torrent({ video: null }), DEFAULT_FILE_TYPES)).toBeNull()
  })
})

describe("Health Colors' speed", () => {
  it("is typed in KB/s, above 0", () => {
    expect(slowBelowField(50 * 1024)).toBe("50")
    expect(parseSlowBelowField(" 75 ")).toBe(75 * 1024)
    expect(parseSlowBelowField("0,5")).toBe(512)
    expect(parseSlowBelowField("0")).toBeNull()
    expect(parseSlowBelowField("")).toBeNull()
    expect(parseSlowBelowField("fast")).toBeNull()
  })
})

describe("a torrent's ring", () => {
  it("fills as far as its bar, with its percent inside", () => {
    expect(torrentRing(started("downloading"), progress())).toEqual({ value: 0.25, center: "25%" })
    expect(torrentRing(started("checking"), progress({ checked: 0.426 }))).toEqual({ value: 0.426, center: "42%" })
    expect(torrentRing(started("stopped"), progress())).toEqual({ value: 0.25, center: "25%" })
  })

  it("fills toward its target ratio while it seeds, with its ratio inside, and is a check once finished", () => {
    const toward = (seedingTarget: TorrentProgress["seedingTarget"]) =>
      torrentRing(started("seeding"), progress({ done: 1200 * MB, uploaded: 600 * MB, seedingTarget }))
    expect(toward({ kind: "ratioOrTime", ratioHundredths: 200, secondsLeft: 60 })).toEqual({ value: 0.25, center: "0.50" })
    expect(toward({ kind: "untilStopped" })).toEqual({ value: 1, center: "0.50" })
    expect(torrentRing(started("seeding"), progress({ checked: 0.3 }))).toEqual({ value: 0.3, center: "30%" })
    expect(torrentRing(started("finished"), progress({ done: 1200 * MB }))).toEqual({ value: 1, center: null })
  })

  it("isn't drawn before it starts", () => {
    expect(torrentRing(torrent({ state: "ready" }), null)).toBeNull()
  })
})

describe("a downloading torrent's piece map", () => {
  it("draws runs of the same kind of cell together", () => {
    expect(pieceRuns("hhhpmmuu-h")).toEqual([
      { kind: "had", length: 3 },
      { kind: "some", length: 1 },
      { kind: "missing", length: 2 },
      { kind: "unavailable", length: 2 },
      { kind: "leftOut", length: 1 },
      { kind: "had", length: 1 },
    ])
    expect(pieceRuns("")).toEqual([])
    expect(pieceRuns("x"), "a letter from a newer version").toEqual([{ kind: "missing", length: 1 }])
  })
})

describe("the files picker and the details panel's summary", () => {
  const files = (picked: boolean[], done: (number | null)[]) =>
    ["Album/1.flac", "Album/2.flac", "Album/Scans/cover.jpg"].map((path, index) => ({
      path,
      size: [30 * MB, 20 * MB, 2 * MB][index],
      picked: picked[index],
      done: done[index],
    }))

  it("shows the files of a torrent of several, before it starts and after", () => {
    expect(showsFiles(torrent({ state: "ready", video: read([5, 7]) }))).toBe(true)
    expect(showsFiles(started("downloading"))).toBe(true)
    expect(showsFiles(torrent({ state: "ready", video: read([5]) }))).toBe(false)
    expect(showsFiles(torrent())).toBe(false)
  })

  it("sums up a torrent's files before it starts, by its ticks, and its types", () => {
    const summary = torrentContentsSummary(torrent({ state: "ready", video: read([30 * MB, 20 * MB], [1]) }), null, DEFAULT_FILE_TYPES)
    expect(summary?.line).toBe("1 of 2 files · 30.0 MB of 50.0 MB")
    expect(summary?.whole).toBe("2 files · 50.0 MB")
    expect(summary?.started).toBe(false)
    expect(summary?.types.map((total) => [total.type.id, total.picked, total.files])).toEqual([["audio", 1, 2]])
  })

  it("says the size once when leaving a small file out doesn't change it as it reads", () => {
    const summary = torrentContentsSummary(torrent({ state: "ready", video: read([30 * MB, 1024], [1]) }), null, DEFAULT_FILE_TYPES)
    expect(summary?.line).toBe("1 of 2 files · 30.0 MB")
  })

  it("goes by its details' files once started, with how much of each type is downloaded", () => {
    const summary = torrentContentsSummary(
      started("downloading"),
      files([true, false, true], [15 * MB, null, 2 * MB]),
      DEFAULT_FILE_TYPES,
    )
    expect(summary?.line).toBe("2 of 3 files · 32.0 MB of 52.0 MB · 1 folder")
    expect(summary?.started).toBe(true)
    expect(summary?.types.map(typeProgressText)).toEqual(["100%", "50%"])
  })

  it("reads a one-file torrent's file from its details, and nothing before either is read", () => {
    const one = torrent({ state: "ready", video: read([5 * MB]) })
    expect(torrentContentsSummary({ ...one, video: { ...one.video!, sharedFiles: [] } }, null, DEFAULT_FILE_TYPES)).toBeNull()
    expect(
      torrentContentsSummary({ ...one, video: { ...one.video!, sharedFiles: [] } }, [
        { path: "Album.flac", size: 5 * MB, picked: true, done: null },
      ], DEFAULT_FILE_TYPES)?.line,
    ).toBe("1 file · 5.0 MB")
    expect(torrentContentsSummary(torrent(), null, DEFAULT_FILE_TYPES)).toBeNull()
  })

  it("says a type left out, or not known yet", () => {
    const [images, audio] = torrentContentsSummary(started("stopped"), files([false, false, true], [null, null, null]), DEFAULT_FILE_TYPES)!
      .types
    expect(typeProgressText(audio)).toBe(strings.torrents.details.notPicked)
    expect(typeProgressText(images)).toBe(strings.torrents.details.notKnown)
  })

  it("gives a file's bar only while it's picked and its progress is known", () => {
    expect(fileProgress({ path: "a", size: 200, picked: true, done: 50 })).toEqual({ text: "25%", fraction: 0.25 })
    expect(fileProgress({ path: "a", size: 0, picked: true, done: 0 }).fraction).toBe(1)
    expect(fileProgress({ path: "a", size: 200, picked: false, done: null }).fraction).toBeNull()
    expect(fileProgress({ path: "a", size: 200, picked: true, done: null }).fraction).toBeNull()
  })
})

describe("a torrent the Pause button holds back", () => {
  const paused = { kind: "paused" } as const

  it("says what it waits for, by what it was doing", () => {
    expect(torrentHold(started("waiting", { hold: paused }))).toBe(strings.torrents.paused.waiting)
    expect(torrentHold(torrent({ hold: paused }))).toBe(strings.torrents.paused.gettingFileList)
    expect(torrentHold(started("seeding", { hold: paused }))).toBe(strings.torrents.paused.seeding)
    expect(torrentHold(started("waiting"))).toBeNull()
    expect(torrentHold(started("downloading", { hold: { kind: "pixivWarning" } }))).toBeNull()
  })

  it("isn't shown seeding while it shares nothing", () => {
    const seed = started("seeding", { hold: paused })
    expect(torrentStreams(seed)).toBe(false)
    expect(torrentStreams(started("seeding"))).toBe(true)
    expect(torrentStage(seed, progress())).toBe(strings.torrents.stages.seedingPaused)
    expect(torrentTone(seed, progress())).toBeNull()
    expect(torrentTone(started("seeding"), progress())).toBe("seeding")
  })
})

describe("unfinishedTorrentCount", () => {
  it("excludes finished torrents and keeps all non-finished states", () => {
    const sample = [
      started("ready"),
      started("waiting"),
      started("checking"),
      started("downloading"),
      started("stopped"),
      started("seeding"),
      started("needsAttention"),
      started("filesMissing"),
      started("finished"),
      started("finished"),
    ]
    expect(unfinishedTorrentCount(sample)).toBe(8)
  })
})

describe("torrentRowButtonVariant", () => {
  it("renders primary row actions borderless in compact mode while keeping secondary boxes in slots and rings", () => {
    expect(torrentRowButtonVariant("compact", "secondary")).toBe("ghost")
    expect(torrentRowButtonVariant("compact", "ghost")).toBe("ghost")
    expect(torrentRowButtonVariant("compact", undefined)).toBe("ghost")
    expect(torrentRowButtonVariant("slots", "secondary")).toBe("secondary")
    expect(torrentRowButtonVariant("rings", "secondary")).toBe("secondary")
    expect(torrentRowButtonVariant("slots", undefined)).toBeUndefined()
  })
})

describe("compactTorrentSize", () => {
  it("formats compact downloading sizes without duplicating shared units", () => {
    expect(compactTorrentSize(started("downloading"), null)).toBeNull()
    expect(
      compactTorrentSize(started("downloading"), progress({ done: 3100 * MB, wanted: 5000 * MB })),
    ).toBe("3.0 / 4.9 GB")
    expect(
      compactTorrentSize(started("downloading"), progress({ done: 512 * MB, wanted: 5120 * MB })),
    ).toBe("512.0 MB / 5.0 GB")
    expect(
      compactTorrentSize(started("seeding"), progress({ done: 2048 * MB, wanted: 5120 * MB })),
    ).toBe("5.0 GB")
    expect(
      compactTorrentSize(started("finished"), progress({ done: 5120 * MB, wanted: 5120 * MB })),
    ).toBe("5.0 GB")
  })
})

describe("torrentDestinationInfo", () => {
  const rules = [
    {
      id: "r1",
      name: "Movies",
      enabled: true,
      manual: false,
      conditions: [],
      folder: String.raw`D:\Movies`,
      fileName: "",
      missingValues: "standIn" as const,
      presetId: null,
      downloadRightAway: null,
      unpack: null,
    },
  ]
  const label = (number: number) => rules[number - 1]?.name || `Rule ${number}`

  it("formats two-line destination tooltips across unstarted, overridden, started, and moving torrents", () => {
    expect(torrentDestinationInfo(torrent(), rules, label)).toBeNull()

    expect(
      torrentDestinationInfo(
        torrent({ destination: { folder: String.raw`D:\Movies`, source: { kind: "rule", number: 1 } } }),
        rules,
        label,
      ),
    ).toEqual({
      folder: String.raw`D:\Movies`,
      source: "Movies",
      tooltip: "Saves in D:\\Movies\nMovies",
    })

    expect(
      torrentDestinationInfo(
        torrent({
          ruleId: "r1",
          destination: { folder: String.raw`D:\Movies`, source: { kind: "rule", number: 1 } },
        }),
        rules,
        label,
      ),
    ).toEqual({
      folder: String.raw`D:\Movies`,
      source: "Picked: Movies",
      tooltip: "Saves in D:\\Movies\nPicked: Movies",
    })

    expect(
      torrentDestinationInfo(
        torrent({
          folder: String.raw`D:\Custom`,
          destination: { folder: String.raw`D:\Movies`, source: { kind: "rule", number: 1 } },
        }),
        rules,
        label,
      ),
    ).toEqual({
      folder: String.raw`D:\Custom`,
      source: "Picked for This One",
      tooltip: "Saves in D:\\Custom\nPicked for This One",
    })

    expect(
      torrentDestinationInfo(
        torrent({ destination: { folder: String.raw`D:\Downloads`, source: { kind: "downloadFolder" } } }),
        rules,
        label,
      ),
    ).toEqual({
      folder: String.raw`D:\Downloads`,
      source: "Download Folder",
      tooltip: "Saves in D:\\Downloads\nDownload Folder",
    })

    expect(
      torrentDestinationInfo(
        started("downloading", {
          downloadFolder: String.raw`D:\Temp`,
          moveTo: String.raw`D:\Movies`,
        }),
        rules,
        label,
      ),
    ).toEqual({
      folder: String.raw`D:\Temp`,
      source: String.raw`Moves to D:\Movies`,
      tooltip: "Saves in D:\\Temp\nMoves to D:\\Movies",
    })
  })
})
