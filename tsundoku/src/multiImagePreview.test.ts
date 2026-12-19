import { describe, expect, it } from "vitest"
import type { HistoryVideo } from "./bindings/HistoryVideo"
import type { VideoInfo } from "./bindings/VideoInfo"
import {
  canFetchFanboxImages,
  extractVideoPreviewImages,
  galleryImageSource,
  historyGalleryInfo,
  shouldDismissGalleryOnKey,
  shouldDismissOnBackdropClick,
  stepGalleryIndex,
  videoGalleryInfo,
} from "./multiImagePreview"

function baseVideo(overrides: Partial<VideoInfo> = {}): VideoInfo {
  return {
    site: "x",
    siteName: "x.com",
    videoId: "123",
    url: "https://x.com/user/status/123",
    title: "Multi Post",
    uploader: "User",
    durationSeconds: null,
    uploadDate: null,
    thumbnailUrl: "https://pbs.twimg.com/thumb.jpg",
    bestHeight: null,
    post: { images: 3, videos: 0, others: 0 },
    files: null,
    postFiles: [],
    sharedFiles: [],
    ...overrides,
  }
}

describe("multiImagePreview", () => {
  it("extracts thumbnails from postFiles first, then Fanbox/Patreon sharedFiles", () => {
    const post = baseVideo({
      postFiles: [
        { number: 1, video: false, thumbnailUrl: "https://img/1.jpg", picked: true },
        { number: 2, video: true, thumbnailUrl: "https://img/2.jpg", picked: true },
      ],
    })
    expect(extractVideoPreviewImages(post)).toEqual([
      { name: undefined, remoteUrl: "https://img/1.jpg", video: false },
      { name: undefined, remoteUrl: "https://img/2.jpg", video: true },
    ])
    expect(videoGalleryInfo(post)?.count).toBe(2)

    const fanbox = baseVideo({
      site: "fanbox",
      siteName: "fanbox.cc",
      post: null,
      files: { count: 3, bytes: 1000 },
      sharedFiles: [
        { path: "1 01.png", size: 500, picked: true, thumbnailUrl: "https://downloads.fanbox.cc/1.png" },
        { path: "1 02.png", size: 500, picked: true, thumbnailUrl: "https://downloads.fanbox.cc/2.png" },
        { path: "bonus.zip", size: 500, picked: true },
      ],
    })
    expect(extractVideoPreviewImages(fanbox)).toHaveLength(2)
    expect(videoGalleryInfo(fanbox)?.count).toBe(2)
  })

  it("identifies unlocked Fanbox listing items for on-demand fetching while skipping locked ones", () => {
    const unlocked = baseVideo({
      site: "fanbox",
      siteName: "fanbox.cc",
      post: null,
      files: { count: 0, bytes: 0 },
      fanbox: { fee: 0, locked: false },
    })
    expect(canFetchFanboxImages(unlocked)).toBe(true)
    expect(videoGalleryInfo(unlocked)).toEqual({ count: null, images: [], fanboxOnDemand: true })

    const locked = baseVideo({
      ...unlocked,
      fanbox: { fee: 500, locked: true },
    })
    expect(canFetchFanboxImages(locked)).toBe(false)
    expect(videoGalleryInfo(locked)).toBeNull()
  })

  it("detects History multi-image posts even when files were later deleted", () => {
    const hist = {
      ...baseVideo({ post: { images: 4, videos: 0, others: 0 } }),
      id: 9,
      firstDownloadedAt: 1000,
      lastDownload: {
        id: 42,
        preset: "",
        folder: "D:\\X",
        filePath: "D:\\X\\1.jpg",
        fileExists: false,
        downloadedAt: 1000,
        fileSize: 1000,
        format: null,
        fileCount: 4,
      },
      downloadCount: 1,
      thumbnailFile: null,
      creatorPicture: null,
      aliases: [],
    } as HistoryVideo

    expect(historyGalleryInfo(hist)?.count).toBe(4)
  })

  it("resolves local tokens and remote URLs", () => {
    expect(galleryImageSource({ localToken: "d-4-0", video: false }, false)).toEqual({
      url: "d-4-0",
      fallbackUrl: null,
    })
    expect(galleryImageSource({ remoteUrl: "https://cdn.example.com/1.png", video: false }, false)).toEqual({
      url: "https://cdn.example.com/1.png",
      fallbackUrl: null,
    })
  })

  it("handles backdrop clicks, keyboard dismissal, and gallery index stepping", () => {
    expect(shouldDismissOnBackdropClick(true, true, false)).toBe(true)
    expect(shouldDismissOnBackdropClick(false, true, false)).toBe(false)
    expect(shouldDismissOnBackdropClick(true, false, false)).toBe(false)
    expect(shouldDismissOnBackdropClick(true, true, true)).toBe(false)

    expect(shouldDismissGalleryOnKey("Escape", { tagName: "BUTTON" }, false)).toBe(true)
    expect(shouldDismissGalleryOnKey("Escape", { tagName: "INPUT" }, true)).toBe(true)
    expect(shouldDismissGalleryOnKey(" ", { tagName: "DIV" }, false)).toBe(true)
    expect(shouldDismissGalleryOnKey(" ", { tagName: "BUTTON" }, false)).toBe(false)
    expect(shouldDismissGalleryOnKey(" ", { tagName: "A" }, false)).toBe(false)
    expect(shouldDismissGalleryOnKey(" ", { tagName: "INPUT" }, true)).toBe(false)

    expect(stepGalleryIndex(0, -1, 5)).toBe(0)
    expect(stepGalleryIndex(2, 1, 5)).toBe(3)
    expect(stepGalleryIndex(4, 3, 5)).toBe(4)
    expect(stepGalleryIndex(0, 1, 0)).toBe(0)
  })
})
