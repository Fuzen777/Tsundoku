import { afterEach, describe, expect, it, vi } from "vitest"
import { previewThumbnailUrl } from "./api"
import { cachedPreviewSource, firstWorthTrying, imageSources, previewImageSource } from "./previewThumbnails"

describe("cachedPreviewSource", () => {
  it("returns null pair for empty or nullish URLs", () => {
    expect(cachedPreviewSource(null)).toEqual({ url: null, fallbackUrl: null })
    expect(cachedPreviewSource(undefined)).toEqual({ url: null, fallbackUrl: null })
    expect(cachedPreviewSource("")).toEqual({ url: null, fallbackUrl: null })
  })

  it("omits fallback when the cached resolver returns the raw URL unchanged", () => {
    expect(cachedPreviewSource("https://cdn.example.com/a.jpg", (url) => url)).toEqual({
      url: "https://cdn.example.com/a.jpg",
      fallbackUrl: null,
    })
  })

  it("keeps the original URL as fallback when mapped to a cached protocol URL", () => {
    expect(
      cachedPreviewSource("https://i.pximg.net/img-master/a.jpg", () => "http://previewthumbnail.localhost/abc"),
    ).toEqual({
      url: "http://previewthumbnail.localhost/abc",
      fallbackUrl: "https://i.pximg.net/img-master/a.jpg",
    })
  })
})

describe("previewImageSource", () => {
  const toCached = (url: string) => `http://previewthumbnail.localhost/${encodeURIComponent(url)}`

  it("returns null pair for empty or nullish URLs regardless of cacheOnDisk", () => {
    expect(previewImageSource(null, false, toCached)).toEqual({ url: null, fallbackUrl: null })
    expect(previewImageSource(undefined, true, toCached)).toEqual({ url: null, fallbackUrl: null })
    expect(previewImageSource("", true, toCached)).toEqual({ url: null, fallbackUrl: null })
  })

  it("keeps live URLs untouched when cacheOnDisk is false (add-bar & Watched pickers)", () => {
    expect(previewImageSource("https://cdn.example.com/a.jpg", false, toCached)).toEqual({
      url: "https://cdn.example.com/a.jpg",
      fallbackUrl: null,
    })
  })

  it("maps through previewthumbnail with live fallback when cacheOnDisk is true (Pending pickers)", () => {
    expect(previewImageSource("https://cdn.example.com/a.jpg", true, toCached)).toEqual({
      url: "http://previewthumbnail.localhost/https%3A%2F%2Fcdn.example.com%2Fa.jpg",
      fallbackUrl: "https://cdn.example.com/a.jpg",
    })
  })
})

describe("imageSources", () => {
  it("deduplicates primary and fallback while preserving order", () => {
    expect(imageSources("a", "b")).toEqual(["a", "b"])
    expect(imageSources("a", "a")).toEqual(["a"])
    expect(imageSources(null, "b")).toEqual(["b"])
    expect(imageSources(null, null)).toEqual([])
  })
})

describe("firstWorthTrying", () => {
  it("skips the pictures that failed within the last minute, and tries them again after it", () => {
    const failed = new Map([["cached", 100_000]])
    expect(firstWorthTrying(["cached", "live"], failed, 100_000)).toBe(1)
    expect(firstWorthTrying(["cached", "live"], failed, 159_999)).toBe(1)
    expect(firstWorthTrying(["cached", "live"], failed, 160_000)).toBe(0)
    expect(firstWorthTrying(["cached"], failed, 120_000), "none left").toBe(1)
    expect(firstWorthTrying(["live"], failed, 100_000)).toBe(0)
    expect(firstWorthTrying([], failed, 100_000)).toBe(0)
  })
})

describe("previewThumbnailUrl", () => {
  afterEach(() => {
    delete (globalThis as { isTauri?: boolean }).isTauri
    vi.unstubAllGlobals()
  })

  it("passes URLs through outside Tauri", () => {
    delete (globalThis as { isTauri?: boolean }).isTauri
    expect(previewThumbnailUrl("https://cdn.example.com/a.jpg")).toBe("https://cdn.example.com/a.jpg")
    expect(previewThumbnailUrl(null)).toBeNull()
  })

  it("encodes HTTPS URLs (including UTF-8 and Pixiv/Fanbox) with previewthumbnail inside Tauri", () => {
    vi.stubGlobal("window", {
      __TAURI_INTERNALS__: {
        convertFileSrc: (filePath: string, protocol = "asset") => `http://${protocol}.localhost/${filePath}`,
      },
    })
    ;(globalThis as { isTauri?: boolean }).isTauri = true
    const utf8 = "https://i.pximg.net/img/日本語.jpg?x=1"
    const mapped = previewThumbnailUrl(utf8)
    expect(mapped).toMatch(/^http:\/\/previewthumbnail\.localhost\//)
    const encoded = mapped.replace("http://previewthumbnail.localhost/", "")
    const base64 = encoded.replace(/-/g, "+").replace(/_/g, "/")
    const decoded = new TextDecoder().decode(Uint8Array.from(atob(base64), (c) => c.charCodeAt(0)))
    expect(decoded).toBe(utf8)

    const fanbox = previewThumbnailUrl("https://pixiv.pximg.net/fanbox/cover.jpeg")
    expect(fanbox).toMatch(/^http:\/\/previewthumbnail\.localhost\//)

    expect(previewThumbnailUrl("creatorpicture://localhost/a.jpg")).toBe("creatorpicture://localhost/a.jpg")
    expect(previewThumbnailUrl("data:image/png;base64,AAA")).toBe("data:image/png;base64,AAA")
    const longUrl = `https://example.com/${"a".repeat(4090)}`
    expect(previewThumbnailUrl(longUrl)).toBe(longUrl)
  })
})
