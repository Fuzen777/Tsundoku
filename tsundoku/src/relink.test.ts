import { describe, expect, it } from "vitest"
import type { QueueItem } from "./bindings/QueueItem"
import { canRelinkQueueItem, relinkSummaryLine, shouldSuggestRelink, validateExtraHeaders, validateRelinkUrl } from "./relink"

function makeItem(overrides: Partial<QueueItem> = {}): QueueItem {
  return {
    id: 1,
    video: {
      site: "cdn.example.org",
      siteName: "cdn.example.org",
      videoId: "abc",
      url: "https://cdn.example.org/archive.zip",
      title: "archive.zip",
      uploader: null,
      durationSeconds: null,
      uploadDate: null,
      thumbnailUrl: null,
      bestHeight: null,
      post: null,
      files: { count: 1, bytes: 100_000_000 },
      postFiles: [],
      sharedFiles: [],
      tags: [],
      links: [],
      trackers: [],
      direct: {
        fromBrowser: true,
        page: "https://example.org/dl",
        sizeUnknown: false,
        remoteZipInspectable: false,
        remoteZipInspected: false,
      },
    },
    preset: null,
    folder: "C:\\Downloads",
    folderChosen: false,
    ruleId: null,
    folderFrom: null,
    source: null,
    customName: null,
    state: "stopped",
    overwrite: false,
    addedAt: 1,
    result: null,
    error: null,
    progress: {
      stage: "downloading",
      fraction: 0.5,
      downloadedBytes: 50_000_000,
      totalBytes: 100_000_000,
      speed: null,
      eta: null,
    },
    hold: null,
    packageId: null,
    cookieSource: null,
    mirrors: [],
    exactCut: false,
    ...overrides,
  }
}

describe("canRelinkQueueItem", () => {
  it("allows paused or failed direct HTTP and single-file host downloads", () => {
    expect(canRelinkQueueItem(makeItem({ state: "stopped" }))).toBe(true)
    expect(canRelinkQueueItem(makeItem({ state: "failed" }))).toBe(true)
    const hostFile = makeItem({
      state: "failed",
      video: {
        ...makeItem().video,
        direct: undefined,
        files: { count: 1, bytes: 40_000 },
        sharedFiles: [],
      },
    })
    expect(canRelinkQueueItem(hostFile)).toBe(true)
  })

  it("rejects running, waiting, done, multi-file, video, post, and unpack failures", () => {
    expect(canRelinkQueueItem(makeItem({ state: "running" }))).toBe(false)
    expect(canRelinkQueueItem(makeItem({ state: "waiting" }))).toBe(false)
    expect(canRelinkQueueItem(makeItem({ state: "done" }))).toBe(false)
    expect(canRelinkQueueItem(makeItem({ result: { filePath: "a", fileSize: 1, downloadId: 1 } }))).toBe(false)
    expect(
      canRelinkQueueItem(
        makeItem({
          error: { kind: "unpack", archive: "a.zip", problem: { kind: "needsPassword" } },
        }),
      ),
    ).toBe(false)
    expect(
      canRelinkQueueItem(
        makeItem({
          preset: {
            id: "best",
            name: "Best",
            output: { kind: "video", maxHeight: null, container: "mkv" },
            fileName: "%(title)s",
            folder: null,
            embedMetadata: false,
            embedThumbnail: false,
            embedChapters: false,
            embedSubtitles: false,
            subtitleLanguages: "en.*",
            sponsorBlock: "off",
            extraArguments: "",
          },
        }),
      ),
    ).toBe(false)
    expect(
      canRelinkQueueItem(
        makeItem({
          video: {
            ...makeItem().video,
            direct: undefined,
            files: { count: 3, bytes: 90_000 },
          },
        }),
      ),
    ).toBe(false)
    expect(
      canRelinkQueueItem(
        makeItem({
          video: {
            ...makeItem().video,
            direct: undefined,
            files: null,
            post: { images: 2, videos: 0, others: 0 },
          },
        }),
      ),
    ).toBe(false)
  })
})

describe("shouldSuggestRelink", () => {
  it("suggests relink for expired direct links and 403/410/expired/gone failures", () => {
    expect(
      shouldSuggestRelink(
        makeItem({
          state: "failed",
          error: { kind: "directLinkExpired", site: "cdn.example.org", page: "https://example.org" },
        }),
      ),
    ).toBe(true)
    expect(
      shouldSuggestRelink(
        makeItem({
          state: "failed",
          error: { kind: "ytDlp", error: { kind: "failed", detail: "Host answered 403 Forbidden" } },
        }),
      ),
    ).toBe(true)
    expect(
      shouldSuggestRelink(
        makeItem({
          state: "failed",
          error: { kind: "ytDlp", error: { kind: "unavailable", detail: "Host answered 410 Gone" } },
        }),
      ),
    ).toBe(true)
    expect(
      shouldSuggestRelink(
        makeItem({
          state: "failed",
          error: { kind: "ytDlp", error: { kind: "network", detail: "Connection reset" } },
        }),
      ),
    ).toBe(false)
    expect(shouldSuggestRelink(makeItem({ state: "stopped" }))).toBe(false)
  })
})

describe("validateRelinkUrl and validateExtraHeaders", () => {
  it("accepts only http/https URLs", () => {
    expect(validateRelinkUrl("")).not.toBeNull()
    expect(validateRelinkUrl("ftp://example.org/file.zip")).not.toBeNull()
    expect(validateRelinkUrl("not a url")).not.toBeNull()
    expect(validateRelinkUrl("https://cdn.example.org/fresh.zip?sig=1")).toBeNull()
    expect(validateRelinkUrl("http://127.0.0.1:8080/file.bin")).toBeNull()
  })

  it("validates extra header syntax and rejects reserved headers without echoing secrets", () => {
    expect(validateExtraHeaders("")).toBeNull()
    expect(validateExtraHeaders("Authorization: Bearer abc\nX-Custom: 1:2")).toBeNull()
    expect(validateExtraHeaders("missing-colon-secret")).not.toContain("missing-colon-secret")
    expect(validateExtraHeaders("Range: bytes=0-1")).toContain("range")
    expect(validateExtraHeaders("Bad Name: value")).not.toBeNull()
  })
})

describe("relinkSummaryLine", () => {
  it("describes partial bytes when known and expected size otherwise", () => {
    expect(relinkSummaryLine(makeItem())).toMatch(/Resumes from .* of .* already on disk\./)
    expect(relinkSummaryLine(makeItem({ progress: null }))).toMatch(/must support resuming and match .* exactly\./)
    expect(
      relinkSummaryLine(
        makeItem({
          progress: null,
          video: { ...makeItem().video, files: { count: 1, bytes: 0 } },
        }),
      ),
    ).toMatch(/exact size/)
  })
})
