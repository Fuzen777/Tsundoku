import { describe, expect, it } from "vitest"
import type { DownloadProgress } from "./bindings/DownloadProgress"
import type { QueueItem } from "./bindings/QueueItem"
import type { QueueState } from "./bindings/QueueState"
import { shownStage, sizeDetails } from "./queueItems"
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
})
