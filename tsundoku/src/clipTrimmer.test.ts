import { describe, expect, it } from "vitest"
import {
  clampClipDraft,
  defaultClipDraft,
  formatClipBadge,
  formatClockInput,
  normalizeClipRange,
  parseClockInput,
  resolveClipPreviewMode,
  resolveStoryboardFrame,
  totalDurationSeconds,
} from "./clipTrimmer"

describe("totalDurationSeconds", () => {
  it("returns rounded duration only for yt-dlp videos with known length >= 2s", () => {
    expect(totalDurationSeconds({ post: null, files: null, durationSeconds: 19.4 })).toBe(19)
    expect(totalDurationSeconds({ post: null, files: null, durationSeconds: 1.2 })).toBeNull()
    expect(totalDurationSeconds({ post: null, files: null, durationSeconds: null })).toBeNull()
    expect(
      totalDurationSeconds({ post: { images: 1, videos: 0, others: 0 }, files: null, durationSeconds: 120 }),
    ).toBeNull()
    expect(totalDurationSeconds({ post: null, files: { count: 1, bytes: 500 }, durationSeconds: 120 })).toBeNull()
  })
})

describe("formatClockInput and parseClockInput", () => {
  it("formats and parses HH:MM:SS, MM:SS, and raw seconds", () => {
    expect(formatClockInput(0)).toBe("00:00:00")
    expect(formatClockInput(65)).toBe("00:01:05")
    expect(formatClockInput(3723)).toBe("01:02:03")

    expect(parseClockInput("00:00:12")).toBe(12)
    expect(parseClockInput("01:02:03")).toBe(3723)
    expect(parseClockInput("2:30")).toBe(150)
    expect(parseClockInput("45")).toBe(45)
    expect(parseClockInput("01:60")).toBeNull()
    expect(parseClockInput("01:60:00")).toBeNull()
    expect(parseClockInput("-5")).toBeNull()
    expect(parseClockInput("abc")).toBeNull()
    expect(parseClockInput("")).toBeNull()
  })
})

describe("clampClipDraft and normalizeClipRange", () => {
  it("clamps bounds and returns null for full-video ranges", () => {
    expect(defaultClipDraft(19)).toEqual({ startSeconds: 0, endSeconds: 19, exactCut: false })
    expect(clampClipDraft({ startSeconds: -5, endSeconds: 99, exactCut: false }, 19)).toEqual({
      startSeconds: 0,
      endSeconds: 19,
      exactCut: false,
    })
    expect(clampClipDraft({ startSeconds: 18, endSeconds: 10, exactCut: true }, 19)).toEqual({
      startSeconds: 18,
      endSeconds: 19,
      exactCut: true,
    })
    expect(normalizeClipRange({ startSeconds: 0, endSeconds: 19, exactCut: true }, 19)).toBeNull()
    expect(normalizeClipRange({ startSeconds: 3, endSeconds: 12, exactCut: false }, 19)).toEqual({
      startSeconds: 3,
      endSeconds: 12,
    })
  })
})

describe("formatClipBadge", () => {
  it("formats compact range and optional Exact label", () => {
    expect(formatClipBadge({ startSeconds: 3, endSeconds: 12 }, false)).toBe("Clip 0:03–0:12")
    expect(formatClipBadge({ startSeconds: 3, endSeconds: 12 }, true)).toBe("Clip 0:03–0:12 · Exact")
  })
})

describe("resolveStoryboardFrame and resolveClipPreviewMode", () => {
  const storyboard = {
    width: 160,
    height: 90,
    rows: 2,
    columns: 2,
    totalDurationSeconds: 80,
    fragments: [
      { token: "sb-1", durationSeconds: 40 },
      { token: "sb-2", durationSeconds: 40 },
    ],
  }

  it("maps timestamps across multiple storyboard fragments and clamps edges", () => {
    expect(resolveStoryboardFrame(storyboard, -5)).toMatchObject({
      token: "sb-1",
      row: 0,
      col: 0,
      colPercent: 0,
      rowPercent: 0,
    })
    expect(resolveStoryboardFrame(storyboard, 20)).toMatchObject({
      token: "sb-1",
      row: 1,
      col: 0,
      colPercent: 0,
      rowPercent: 100,
    })
    expect(resolveStoryboardFrame(storyboard, 55)).toMatchObject({
      token: "sb-2",
      row: 0,
      col: 1,
      colPercent: 100,
      rowPercent: 0,
    })
    expect(resolveStoryboardFrame(storyboard, 999)).toMatchObject({
      token: "sb-2",
      row: 1,
      col: 1,
      colPercent: 100,
      rowPercent: 100,
    })
  })

  it("cascades preview modes cleanly across load failures", () => {
    const media = {
      stream: { token: "s-1", mime: "video/mp4", width: 640, height: 360, hasAudio: true },
      storyboard,
    }
    expect(resolveClipPreviewMode(media, false, false, "https://img/thumb.jpg")).toBe("video")
    expect(resolveClipPreviewMode(media, true, false, "https://img/thumb.jpg")).toBe("storyboard")
    expect(resolveClipPreviewMode(media, true, true, "https://img/thumb.jpg")).toBe("thumbnail")
    expect(resolveClipPreviewMode(media, true, true, null)).toBe("none")
    expect(resolveClipPreviewMode(null, false, false, null)).toBe("none")
  })
})
