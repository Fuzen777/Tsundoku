import { describe, expect, it } from "vitest"
import type { DownloadProgress } from "./bindings/DownloadProgress"
import type { QueueItem } from "./bindings/QueueItem"
import type { QueueState } from "./bindings/QueueState"
import { hasMeaningfulProgress, resolveDownloadProgress, shownStage, sizeDetails } from "./queueItems"
import { strings } from "./strings"

const stages = strings.queue.stages
const item = (state: QueueState) => ({ state }) as QueueItem

describe("shownStage", () => {
  const byStatus = { byStatus: true }

  it("leaves out what the status's heading says", () => {
    expect(shownStage(stages.waiting, item("waiting"), byStatus)).toBeNull()
    expect(shownStage(stages.done, item("done"), byStatus)).toBeNull()
    expect(shownStage(stages.downloading, item("running"), byStatus)).toBeNull()
    expect(shownStage(stages.downloadingVideo, item("running"), byStatus)).toBeNull()
    expect(shownStage(stages.downloadingAudio, item("running"), byStatus)).toBeNull()
  })

  it("keeps a stage that says more than the heading", () => {
    expect(shownStage(stages.merging, item("running"), byStatus)).toBe(stages.merging)
    expect(shownStage(stages.starting, item("running"), byStatus)).toBe(stages.starting)
    // The check window saving the file, while the download waits.
    expect(shownStage(stages.downloading, item("waiting"), byStatus)).toBe(stages.downloading)
  })

  it("keeps every stage when the list isn't grouped by status", () => {
    expect(shownStage(stages.downloadingVideo, item("running"), { byStatus: false })).toBe(stages.downloadingVideo)
    expect(shownStage(stages.waiting, item("waiting"), { byStatus: false })).toBe(stages.waiting)
  })
})

describe("sizeDetails", () => {
  it("shows transferred bytes and live speed for gallery-dl posts without a known total size", () => {
    const running = item("running")
    const active: DownloadProgress = {
      stage: "downloading",
      fraction: 0.5,
      downloadedBytes: 2_500_000,
      totalBytes: null,
      speed: 1_200_000,
      eta: null,
    }
    expect(sizeDetails(running, active)).toEqual(["2.4 MB", "1.1 MB/s"])

    const pacingIdle: DownloadProgress = { ...active, speed: 0 }
    expect(sizeDetails(running, pacingIdle)).toEqual(["2.4 MB", null])

    const starting: DownloadProgress = { ...active, downloadedBytes: null, speed: null }
    expect(sizeDetails(running, starting)).toEqual([null, null])
  })

  it("shows static bytes and percent without speed or ETA for paused downloads", () => {
    const paused = item("stopped")
    const saved: DownloadProgress = {
      stage: "downloadingVideo",
      fraction: 0.48,
      downloadedBytes: 50_331_648,
      totalBytes: 104_857_600,
      speed: null,
      eta: null,
    }
    expect(sizeDetails(paused, saved)).toEqual([null, "48.0 MB of 100.0 MB", "48%"])

    const pausedPost: DownloadProgress = {
      stage: "downloading",
      fraction: 0.6,
      downloadedBytes: 2_500_000,
      totalBytes: null,
      speed: null,
      eta: null,
      filesDone: 3,
      filesTotal: 5,
    }
    expect(sizeDetails(paused, pausedPost)).toEqual(["3 of 5 files", "2.4 MB", "60%"])

    const countdownOnly: DownloadProgress = {
      stage: "countdown",
      fraction: 0.5,
      downloadedBytes: null,
      totalBytes: null,
      speed: null,
      eta: 15,
    }
    expect(sizeDetails(paused, countdownOnly)).toEqual([])
  })
})

describe("hasMeaningfulProgress & resolveDownloadProgress", () => {
  it("treats zero/empty/countdown snapshots as null for paused items", () => {
    expect(hasMeaningfulProgress(null)).toBe(false)
    expect(
      hasMeaningfulProgress({
        stage: "starting",
        fraction: 0,
        downloadedBytes: 0,
        totalBytes: null,
        speed: null,
        eta: null,
      }),
    ).toBe(false)
    expect(
      hasMeaningfulProgress({
        stage: "countdown",
        fraction: 0.5,
        downloadedBytes: null,
        totalBytes: null,
        speed: null,
        eta: 12,
      }),
    ).toBe(false)
  })

  it("resolves saved progress for paused/resumed items and drops done/failed items", () => {
    const saved: DownloadProgress = {
      stage: "downloadingVideo",
      fraction: 0.45,
      downloadedBytes: 45_000,
      totalBytes: 100_000,
      speed: null,
      eta: null,
    }
    const pausedWithSaved = { ...item("stopped"), hold: null, progress: saved } as QueueItem
    const pausedZero = {
      ...item("stopped"),
      hold: null,
      progress: {
        stage: "starting",
        fraction: 0,
        downloadedBytes: 0,
        totalBytes: null,
        speed: null,
        eta: null,
      },
    } as QueueItem
    const resumedNoLiveYet = { ...item("running"), hold: null, progress: saved } as QueueItem
    const finished = { ...item("done"), hold: null, progress: saved } as QueueItem

    expect(resolveDownloadProgress(pausedWithSaved, undefined)).toEqual(saved)
    expect(resolveDownloadProgress(pausedZero, undefined)).toBeNull()
    expect(resolveDownloadProgress(resumedNoLiveYet, undefined)).toEqual(saved)
    expect(resolveDownloadProgress(finished, undefined)).toBeNull()
  })
})
