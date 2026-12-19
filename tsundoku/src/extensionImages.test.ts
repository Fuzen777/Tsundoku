import { describe, expect, it } from "vitest"
import imageScanSource from "../browser-extension/imageScan.js?raw"
import imagesSource from "../browser-extension/images.js?raw"
import {
  DEFAULT_MIN_DIMENSION,
  clearVisibleSelection,
  dedupeScannedImages,
  filterScannedImages,
  formatDimensions,
  imageFileName,
  inferImageFormat,
  invertVisibleSelection,
  isDirectImageUrl,
  normalizeImageKey,
  parseBestSrcsetUrl,
  selectAllVisible,
  toggleImageSelection,
} from "../browser-extension/images.js"
import "../browser-extension/imageScan.js"

interface ImageScanApi {
  scanDocument: (
    doc: unknown,
    win: unknown,
  ) => {
    pageUrl: string
    pageTitle: string
    images: Array<{
      url: string
      previewUrl: string
      name: string
      alt: string
      host: string
      format: string
      width: number
      height: number
    }>
  }
}

const scannerApi = (globalThis as unknown as { TsundokuImageScan: ImageScanApi }).TsundokuImageScan

describe("images.js pure helpers", () => {
  it("normalizes HTTP(S) URLs and rejects data/blob/javascript", () => {
    expect(normalizeImageKey("https://cdn.example.com/a.jpg#frag")).toBe("https://cdn.example.com/a.jpg")
    expect(normalizeImageKey("/img/b.png", "https://example.com/page")).toBe("https://example.com/img/b.png")
    expect(normalizeImageKey("data:image/png;base64,abc")).toBe("")
    expect(normalizeImageKey("blob:https://example.com/123")).toBe("")
  })

  it("picks the highest-resolution srcset candidate", () => {
    expect(
      parseBestSrcsetUrl(
        "/small.jpg 400w, https://cdn.example.com/large.jpg 1600w, /mid.jpg 800w",
        "https://example.com/post",
      ),
    ).toBe("https://cdn.example.com/large.jpg")
    expect(parseBestSrcsetUrl("/a.webp 1x, /a-2x.webp 2.5x", "https://example.com/")).toBe(
      "https://example.com/a-2x.webp",
    )
    expect(parseBestSrcsetUrl("/w.jpg 500w, /d.jpg 3x", "https://example.com/")).toBe(
      "https://example.com/w.jpg",
    )
  })

  it("infers formats, direct image URLs, and file names", () => {
    expect(inferImageFormat("https://cdn.example.com/photo.jpeg")).toBe("jpg")
    expect(inferImageFormat("https://pbs.twimg.com/media/abc?format=webp&name=large")).toBe("webp")
    expect(inferImageFormat("https://cdn.example.com/raw", "image/avif; charset=utf-8")).toBe("avif")
    expect(inferImageFormat("https://cdn.example.com/unknown")).toBe("other")
    expect(isDirectImageUrl("https://cdn.example.com/full.png")).toBe(true)
    expect(isDirectImageUrl("https://example.com/post/123")).toBe(false)
    expect(imageFileName("https://cdn.example.com/gallery/photo", "png")).toBe("photo.png")
    expect(formatDimensions(1920, 1080)).toBe("1920×1080")
    expect(formatDimensions(0, 0)).toBe("")
  })

  it("deduplicates and merges max dimensions across duplicates", () => {
    const deduped = dedupeScannedImages([
      { url: "https://cdn.example.com/a.jpg#1", width: 200, height: 150, alt: "" },
      { url: "https://cdn.example.com/a.jpg#2", width: 1200, height: 800, alt: "Hero" },
      { url: "data:image/svg+xml,<svg/>", width: 32, height: 32 },
    ])
    expect(deduped).toHaveLength(1)
    expect(deduped[0]).toMatchObject({
      url: "https://cdn.example.com/a.jpg",
      width: 1200,
      height: 800,
      alt: "Hero",
      format: "jpg",
      host: "cdn.example.com",
    })
  })

  it("filters by query, format, and min dimension presets", () => {
    const items = [
      { url: "https://a.example/one.jpg", name: "one.jpg", host: "a.example", alt: "Sunset", format: "jpg", width: 1920, height: 1080 },
      { url: "https://b.example/two.png", name: "two.png", host: "b.example", alt: "Diagram", format: "png", width: 400, height: 300 },
      { url: "https://a.example/icon.png", name: "icon.png", host: "a.example", alt: "Badge", format: "png", width: 48, height: 48 },
    ]
    expect(filterScannedImages(items)).toHaveLength(2)
    expect(filterScannedImages(items, { minDimension: DEFAULT_MIN_DIMENSION }).map((i) => i.name)).toEqual([
      "one.jpg",
      "two.png",
    ])
    expect(filterScannedImages(items, { format: "png", minDimension: 0 })).toHaveLength(2)
    expect(filterScannedImages(items, { minDimension: 1000 }).map((i) => i.name)).toEqual(["one.jpg"])
    expect(filterScannedImages(items, { query: "b.example" }).map((i) => i.name)).toEqual(["two.png"])
  })

  it("updates visible selections cleanly", () => {
    const visible = [{ url: "https://e.com/1.jpg" }, { url: "https://e.com/2.jpg" }]
    let selected = new Set<string>(["https://e.com/other.jpg"])
    selected = toggleImageSelection(selected, "https://e.com/1.jpg")
    expect(selected.has("https://e.com/1.jpg")).toBe(true)
    selected = selectAllVisible(selected, visible)
    expect(selected.size).toBe(3)
    selected = invertVisibleSelection(selected, visible)
    expect(Array.from(selected)).toEqual(["https://e.com/other.jpg"])
    selected = selectAllVisible(selected, visible)
    selected = clearVisibleSelection(selected, visible)
    expect(Array.from(selected)).toEqual(["https://e.com/other.jpg"])
  })
})

describe("imageScan.js scanDocument and safety", () => {
  it("scans img srcset, picture source, full-res anchor href, CSS background-image, and ignores data URIs", () => {
    const anchor = {
      matches: (selector: string) => selector === "a[href]",
      getAttribute: (name: string) => (name === "href" ? "/full/photo-large.jpg" : null),
      parentElement: null,
    }
    const imgInAnchor = {
      tagName: "IMG",
      currentSrc: "https://site.example/thumbs/photo-thumb.jpg",
      naturalWidth: 320,
      naturalHeight: 240,
      parentElement: anchor,
      getAttribute: (name: string) => (name === "alt" ? "Gallery Photo" : null),
    }
    const dataIcon = {
      tagName: "IMG",
      currentSrc: "data:image/png;base64,iVBOR",
      naturalWidth: 16,
      naturalHeight: 16,
      parentElement: null,
      getAttribute: () => null,
    }
    const pictureSource: {
      tagName: string
      getAttribute: (name: string) => string | null
      parentElement: unknown
    } = {
      tagName: "SOURCE",
      getAttribute: (name: string) =>
        name === "srcset" ? "https://cdn.example/p-400.webp 400w, https://cdn.example/p-1600.webp 1600w" : "image/webp",
      parentElement: null,
    }
    const picture = {
      tagName: "PICTURE",
      naturalWidth: 0,
      naturalHeight: 0,
      getBoundingClientRect: () => ({ width: 1600, height: 900 }),
      querySelectorAll: (selector: string) => (selector === "source[srcset]" ? [pictureSource] : []),
    }
    pictureSource.parentElement = picture
    const imgInPicture = {
      tagName: "IMG",
      currentSrc: "https://cdn.example/p-400.webp",
      naturalWidth: 1600,
      naturalHeight: 900,
      parentElement: picture,
      getAttribute: (name: string) => (name === "alt" ? "Hero" : null),
    }
    const heroDiv = {
      tagName: "DIV",
      style: { backgroundImage: 'url("/banners/bg.avif")' },
      getBoundingClientRect: () => ({ width: 1400, height: 500 }),
    }
    const mockDoc = {
      title: "Example Album",
      location: { href: "https://site.example/album" },
      querySelectorAll: (selector: string) => {
        if (selector === "img") return [imgInAnchor, imgInPicture, dataIcon]
        if (selector === "picture source[srcset]") return []
        if (selector === "*") return [heroDiv]
        return []
      },
    }
    const mockWin = {
      location: { href: "https://site.example/album" },
      getComputedStyle: (el: { style?: { backgroundImage?: string } }) => ({
        backgroundImage: el.style?.backgroundImage ?? "none",
      }),
    }

    const result = scannerApi.scanDocument(mockDoc, mockWin)
    expect(result.pageTitle).toBe("Example Album")
    expect(result.images.map((img) => img.url)).toEqual([
      "https://site.example/full/photo-large.jpg",
      "https://cdn.example/p-1600.webp",
      "https://site.example/banners/bg.avif",
    ])
    expect(result.images[0].previewUrl).toBe("https://site.example/thumbs/photo-thumb.jpg")
    expect(result.images[1].format).toBe("webp")
    expect(result.images[2].width).toBe(1400)
  })

  it("never uses innerHTML in images.js or imageScan.js", () => {
    for (const source of [imagesSource, imageScanSource]) {
      expect(source).not.toContain("innerHTML")
    }
  })
})
