import { describe, expect, it } from "vitest"
import { BATCH_CONFIRM_OVER, BATCH_MAX_LINKS, BATCH_PREVIEW_HEAD, expandBatchPattern, previewBatchPattern } from "./batchPattern"

describe("batchPattern", () => {
  it("expands numeric, zero-padded, stepped, descending, letter, and brace enumeration patterns", () => {
    expect(expandBatchPattern("https://example.com/[1-5].mp4")).toEqual({
      ok: true,
      total: 5,
      urls: [
        "https://example.com/1.mp4",
        "https://example.com/2.mp4",
        "https://example.com/3.mp4",
        "https://example.com/4.mp4",
        "https://example.com/5.mp4",
      ],
    })

    expect(expandBatchPattern("https://example.com/[001-005].jpg")).toEqual({
      ok: true,
      total: 5,
      urls: [
        "https://example.com/001.jpg",
        "https://example.com/002.jpg",
        "https://example.com/003.jpg",
        "https://example.com/004.jpg",
        "https://example.com/005.jpg",
      ],
    })

    const padded = expandBatchPattern("https://example.com/[01-100].jpg")
    expect(padded.ok).toBe(true)
    if (padded.ok) {
      expect(padded.total).toBe(100)
      expect(padded.urls[0]).toBe("https://example.com/01.jpg")
      expect(padded.urls[99]).toBe("https://example.com/100.jpg")
    }

    expect(expandBatchPattern("https://example.com/[1-10:2].mp4")).toEqual({
      ok: true,
      total: 5,
      urls: [
        "https://example.com/1.mp4",
        "https://example.com/3.mp4",
        "https://example.com/5.mp4",
        "https://example.com/7.mp4",
        "https://example.com/9.mp4",
      ],
    })

    expect(expandBatchPattern("https://example.com/[5-1].mp4")).toEqual({
      ok: true,
      total: 5,
      urls: [
        "https://example.com/5.mp4",
        "https://example.com/4.mp4",
        "https://example.com/3.mp4",
        "https://example.com/2.mp4",
        "https://example.com/1.mp4",
      ],
    })

    expect(expandBatchPattern("https://example.com/[a-e].png")).toEqual({
      ok: true,
      total: 5,
      urls: [
        "https://example.com/a.png",
        "https://example.com/b.png",
        "https://example.com/c.png",
        "https://example.com/d.png",
        "https://example.com/e.png",
      ],
    })

    expect(expandBatchPattern("https://example.com/[A-E:2].png")).toEqual({
      ok: true,
      total: 3,
      urls: [
        "https://example.com/A.png",
        "https://example.com/C.png",
        "https://example.com/E.png",
      ],
    })

    expect(expandBatchPattern("https://example.com/vid.{mp4,mkv,avi}")).toEqual({
      ok: true,
      total: 3,
      urls: [
        "https://example.com/vid.mp4",
        "https://example.com/vid.mkv",
        "https://example.com/vid.avi",
      ],
    })
  })

  it("expands Cartesian products in deterministic left-to-right order", () => {
    const result = expandBatchPattern("https://example.com/s[01-02]/ep-[1-3].{mp4,srt}")
    expect(result.ok).toBe(true)
    if (!result.ok) return
    expect(result.total).toBe(12)
    expect(result.urls).toEqual([
      "https://example.com/s01/ep-1.mp4",
      "https://example.com/s01/ep-1.srt",
      "https://example.com/s01/ep-2.mp4",
      "https://example.com/s01/ep-2.srt",
      "https://example.com/s01/ep-3.mp4",
      "https://example.com/s01/ep-3.srt",
      "https://example.com/s02/ep-1.mp4",
      "https://example.com/s02/ep-1.srt",
      "https://example.com/s02/ep-2.mp4",
      "https://example.com/s02/ep-2.srt",
      "https://example.com/s02/ep-3.mp4",
      "https://example.com/s02/ep-3.srt",
    ])
  })

  it("previews first 10 URLs and last URL for large patterns above confirmation threshold", () => {
    const preview = previewBatchPattern("https://example.com/ep-[001-400].mp4")
    expect(preview.ok).toBe(true)
    if (!preview.ok) return
    expect(preview.total).toBe(400)
    expect(preview.total).toBeGreaterThan(BATCH_CONFIRM_OVER)
    expect(preview.head).toHaveLength(BATCH_PREVIEW_HEAD)
    expect(preview.head[0]).toBe("https://example.com/ep-001.mp4")
    expect(preview.head[9]).toBe("https://example.com/ep-010.mp4")
    expect(preview.tail).toBe("https://example.com/ep-400.mp4")
  })

  it("fast-fails accidental Cartesian explosions without allocating", () => {
    const preview = previewBatchPattern("https://example.com/[001-999][001-010].mp4")
    expect(preview).toEqual({
      ok: false,
      error: { kind: "tooMany", count: 9990, max: BATCH_MAX_LINKS },
    })

    const huge = expandBatchPattern("https://example.com/[001-999][001-999][001-999].mp4")
    expect(huge.ok).toBe(false)
    if (!huge.ok) expect(huge.error.kind).toBe("tooMany")
  })

  it("reports structured errors for invalid syntax and non-HTTP URLs", () => {
    expect(expandBatchPattern("   ")).toEqual({ ok: false, error: { kind: "empty" } })
    expect(expandBatchPattern("https://example.com/[1-5")).toEqual({
      ok: false,
      error: { kind: "unclosedBracket", char: "[" },
    })
    expect(expandBatchPattern("https://example.com/{mp4,mkv")).toEqual({
      ok: false,
      error: { kind: "unclosedBracket", char: "{" },
    })
    expect(expandBatchPattern("https://example.com/[a-Z].png")).toEqual({
      ok: false,
      error: { kind: "invalidRange", token: "[a-Z]" },
    })
    expect(expandBatchPattern("https://example.com/[1-10:0].png")).toEqual({
      ok: false,
      error: { kind: "invalidStep", token: "[1-10:0]" },
    })
    expect(expandBatchPattern("https://example.com/{}.png")).toEqual({
      ok: false,
      error: { kind: "emptyBrace", token: "{}" },
    })
    expect(expandBatchPattern("ftp://example.com/[1-3].zip")).toEqual({
      ok: false,
      error: { kind: "invalidUrl" },
    })
  })
})
