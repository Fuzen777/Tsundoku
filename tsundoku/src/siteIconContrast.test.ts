import { afterEach, describe, expect, it } from "vitest"
import {
  analyzeImageData,
  chooseSiteIconTreatment,
  clearSiteIconMetricsCache,
  getCachedSiteIconMetrics,
  measureSiteIcon,
  parseSiteIconSizePx,
  siteIconPresentation,
  splitSiteIconClassName,
} from "./siteIconContrast"

type Rgba = [number, number, number, number]

function makeRgbaImage(width: number, height: number, pixel: (x: number, y: number) => Rgba): Uint8ClampedArray {
  const data = new Uint8ClampedArray(width * height * 4)
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const [r, g, b, a] = pixel(x, y)
      const offset = (y * width + x) * 4
      data[offset] = r
      data[offset + 1] = g
      data[offset + 2] = b
      data[offset + 3] = a
    }
  }
  return data
}

function transparentGlyph(rgb: [number, number, number]): Uint8ClampedArray {
  return makeRgbaImage(16, 16, (x, y) => {
    const inside = x >= 4 && x <= 11 && y >= 4 && y <= 11
    return inside ? [rgb[0], rgb[1], rgb[2], 255] : [0, 0, 0, 0]
  })
}

function opaqueTile(bg: [number, number, number], fg: [number, number, number]): Uint8ClampedArray {
  return makeRgbaImage(16, 16, (x, y) => {
    const inside = x >= 5 && x <= 10 && y >= 5 && y <= 10
    const color = inside ? fg : bg
    return [color[0], color[1], color[2], 255]
  })
}

describe("siteIconContrast", () => {
  afterEach(() => {
    clearSiteIconMetricsCache()
  })

  it("inverts dark monochrome transparent glyphs in dark mode only", () => {
    const github = analyzeImageData(transparentGlyph([0x1f, 0x23, 0x28]), 16, 16)
    expect(github).not.toBeNull()
    expect(chooseSiteIconTreatment(github, "dark")).toBe("invert")
    expect(chooseSiteIconTreatment(github, "light")).toBe("none")

    const xLogo = analyzeImageData(transparentGlyph([0x00, 0x00, 0x00]), 16, 16)
    expect(chooseSiteIconTreatment(xLogo, "dark")).toBe("invert")
    expect(chooseSiteIconTreatment(xLogo, "light")).toBe("none")
  })

  it("inverts white monochrome transparent glyphs in light mode only", () => {
    const whiteGlyph = analyzeImageData(transparentGlyph([0xff, 0xff, 0xff]), 16, 16)
    expect(chooseSiteIconTreatment(whiteGlyph, "dark")).toBe("none")
    expect(chooseSiteIconTreatment(whiteGlyph, "light")).toBe("invert")
  })

  it("uses a backing disk for low-contrast colored transparent logos instead of inverting them", () => {
    const darkNavy = analyzeImageData(transparentGlyph([0x0a, 0x24, 0x63]), 16, 16)
    expect(chooseSiteIconTreatment(darkNavy, "dark")).toBe("backing")
    expect(chooseSiteIconTreatment(darkNavy, "light")).toBe("none")

    const paleYellow = analyzeImageData(transparentGlyph([0xfd, 0xe0, 0x47]), 16, 16)
    expect(chooseSiteIconTreatment(paleYellow, "dark")).toBe("none")
    expect(chooseSiteIconTreatment(paleYellow, "light")).toBe("backing")
  })

  it("leaves opaque legible tiles untouched in both themes", () => {
    const darkBlueWithWhite = analyzeImageData(opaqueTile([0x0c, 0x2e, 0x8a], [0xff, 0xff, 0xff]), 16, 16)
    expect(chooseSiteIconTreatment(darkBlueWithWhite, "dark")).toBe("none")
    expect(chooseSiteIconTreatment(darkBlueWithWhite, "light")).toBe("none")

    const blackOnWhite = analyzeImageData(opaqueTile([0xff, 0xff, 0xff], [0x11, 0x11, 0x11]), 16, 16)
    expect(chooseSiteIconTreatment(blackOnWhite, "dark")).toBe("none")
    expect(chooseSiteIconTreatment(blackOnWhite, "light")).toBe("none")

    const youtubeRed = analyzeImageData(opaqueTile([0xff, 0x00, 0x00], [0xff, 0xff, 0xff]), 16, 16)
    expect(chooseSiteIconTreatment(youtubeRed, "dark")).toBe("none")
    expect(chooseSiteIconTreatment(youtubeRed, "light")).toBe("none")

    const greenTile = analyzeImageData(opaqueTile([0x22, 0xc5, 0x5e], [0xff, 0xff, 0xff]), 16, 16)
    expect(chooseSiteIconTreatment(greenTile, "dark")).toBe("none")
    expect(chooseSiteIconTreatment(greenTile, "light")).toBe("none")
  })

  it("uses a backing disk rather than inverting an opaque all-black square in dark mode", () => {
    const solidBlack = analyzeImageData(opaqueTile([0x05, 0x05, 0x05], [0x05, 0x05, 0x05]), 16, 16)
    expect(solidBlack?.hasTransparentBackground).toBe(false)
    expect(chooseSiteIconTreatment(solidBlack, "dark")).toBe("backing")
    expect(chooseSiteIconTreatment(solidBlack, "light")).toBe("none")
  })

  it("degrades gracefully for invalid or fully transparent input and re-evaluates metrics across themes", () => {
    expect(chooseSiteIconTreatment(null, "dark")).toBe("none")
    expect(chooseSiteIconTreatment(null, "light")).toBe("none")
    expect(analyzeImageData(new Uint8ClampedArray(0), 0, 0)).toBeNull()
    expect(analyzeImageData(makeRgbaImage(8, 8, () => [0, 0, 0, 0]), 8, 8)).toBeNull()

    const cachedMetrics = analyzeImageData(transparentGlyph([0x1f, 0x23, 0x28]), 16, 16)
    expect(chooseSiteIconTreatment(cachedMetrics, "dark")).toBe("invert")
    expect(chooseSiteIconTreatment(cachedMetrics, "light")).toBe("none")

    const result = measureSiteIcon({} as HTMLImageElement, "https://siteicon.localhost/github.com?cors=1")
    expect(result).toBeNull()
    expect(getCachedSiteIconMetrics("https://siteicon.localhost/github.com?cors=1")).toBeNull()
  })

  it("parses Tailwind size classes in pixels and splits layout classes cleanly", () => {
    expect(parseSiteIconSizePx(undefined)).toBe(16)
    expect(parseSiteIconSizePx("size-3")).toBe(12)
    expect(parseSiteIconSizePx("size-3.5")).toBe(14)
    expect(parseSiteIconSizePx("size-4")).toBe(16)
    expect(parseSiteIconSizePx("size-6")).toBe(24)
    expect(parseSiteIconSizePx("w-3 h-3 ml-1")).toBe(12)
    expect(parseSiteIconSizePx("size-[12px]")).toBe(12)
    expect(parseSiteIconSizePx("size-[0.75rem]")).toBe(12)
    expect(parseSiteIconSizePx("w-6 h-3")).toBe(12)
    expect(parseSiteIconSizePx("ml-1 opacity-50")).toBe(16)

    expect(splitSiteIconClassName(undefined)).toEqual({ sizeClasses: "size-4", otherClasses: "" })
    expect(splitSiteIconClassName("ml-1 opacity-50")).toEqual({
      sizeClasses: "size-4",
      otherClasses: "ml-1 opacity-50",
    })
    expect(splitSiteIconClassName("size-6 ml-2")).toEqual({
      sizeClasses: "size-6",
      otherClasses: "ml-2",
    })
  })

  it("uses outline for small low-contrast colored or opaque icons and backing at 16px or larger", () => {
    const darkMaroon = analyzeImageData(transparentGlyph([0x5c, 0x0d, 0x11]), 16, 16)
    const darkNavy = analyzeImageData(transparentGlyph([0x0a, 0x24, 0x63]), 16, 16)
    for (const metrics of [darkMaroon, darkNavy]) {
      expect(chooseSiteIconTreatment(metrics, "dark", 12)).toBe("outline")
      expect(chooseSiteIconTreatment(metrics, "dark", 14)).toBe("outline")
      expect(chooseSiteIconTreatment(metrics, "dark", 16)).toBe("backing")
      expect(chooseSiteIconTreatment(metrics, "dark", 24)).toBe("backing")
      expect(chooseSiteIconTreatment(metrics, "light", 12)).toBe("none")
      expect(chooseSiteIconTreatment(metrics, "light", 14)).toBe("none")
      expect(chooseSiteIconTreatment(metrics, "light", 16)).toBe("none")
      expect(chooseSiteIconTreatment(metrics, "light", 24)).toBe("none")
    }

    const paleYellow = analyzeImageData(transparentGlyph([0xfd, 0xe0, 0x47]), 16, 16)
    expect(chooseSiteIconTreatment(paleYellow, "dark", 12)).toBe("none")
    expect(chooseSiteIconTreatment(paleYellow, "dark", 16)).toBe("none")
    expect(chooseSiteIconTreatment(paleYellow, "light", 12)).toBe("outline")
    expect(chooseSiteIconTreatment(paleYellow, "light", 14)).toBe("outline")
    expect(chooseSiteIconTreatment(paleYellow, "light", 16)).toBe("backing")
    expect(chooseSiteIconTreatment(paleYellow, "light", 24)).toBe("backing")

    const solidBlack = analyzeImageData(opaqueTile([0x05, 0x05, 0x05], [0x05, 0x05, 0x05]), 16, 16)
    expect(chooseSiteIconTreatment(solidBlack, "dark", 12)).toBe("outline")
    expect(chooseSiteIconTreatment(solidBlack, "dark", 16)).toBe("backing")
    expect(chooseSiteIconTreatment(solidBlack, "dark", 24)).toBe("backing")
    expect(chooseSiteIconTreatment(solidBlack, "light", 12)).toBe("none")
    expect(chooseSiteIconTreatment(solidBlack, "light", 16)).toBe("none")

    const github = analyzeImageData(transparentGlyph([0x1f, 0x23, 0x28]), 16, 16)
    const xLogo = analyzeImageData(transparentGlyph([0x00, 0x00, 0x00]), 16, 16)
    const whiteGlyph = analyzeImageData(transparentGlyph([0xff, 0xff, 0xff]), 16, 16)
    for (const size of [12, 16, 24]) {
      expect(chooseSiteIconTreatment(github, "dark", size)).toBe("invert")
      expect(chooseSiteIconTreatment(github, "light", size)).toBe("none")
      expect(chooseSiteIconTreatment(xLogo, "dark", size)).toBe("invert")
      expect(chooseSiteIconTreatment(xLogo, "light", size)).toBe("none")
      expect(chooseSiteIconTreatment(whiteGlyph, "dark", size)).toBe("none")
      expect(chooseSiteIconTreatment(whiteGlyph, "light", size)).toBe("invert")
    }
  })

  it("keeps small icons unpadded and places backing disks on outer wrappers for 16px+ icons", () => {
    const darkMaroon = analyzeImageData(transparentGlyph([0x5c, 0x0d, 0x11]), 16, 16)

    const small = siteIconPresentation(darkMaroon, "dark", "size-3 ml-1")
    expect(small.treatment).toBe("outline")
    expect(small.isSmall).toBe(true)
    expect(small.wrapperClassName).toBeNull()
    expect(small.imgClassName.split(/\s+/)).toEqual(expect.arrayContaining(["size-3", "site-icon-outline", "ml-1"]))
    expect(small.imgClassName).not.toMatch(/\bp-0\.5\b|\bp-1\b|\bbg-icon-backing\b|\brounded-full\b/)

    const medium = siteIconPresentation(darkMaroon, "dark", "size-4 ml-1")
    expect(medium.treatment).toBe("backing")
    expect(medium.isSmall).toBe(false)
    expect(medium.wrapperClassName?.split(/\s+/)).toEqual(
      expect.arrayContaining(["rounded-full", "bg-icon-backing", "p-0.5", "-m-0.5", "ml-1"]),
    )
    expect(medium.imgClassName.split(/\s+/)).toContain("size-4")
    expect(medium.imgClassName).not.toMatch(/\bp-0\.5\b|\bp-1\b|\bbg-icon-backing\b|\bml-1\b/)

    const large = siteIconPresentation(darkMaroon, "dark", "size-6 ml-2")
    expect(large.treatment).toBe("backing")
    expect(large.isSmall).toBe(false)
    expect(large.wrapperClassName?.split(/\s+/)).toEqual(
      expect.arrayContaining(["rounded-full", "bg-icon-backing", "p-1", "-m-1", "ml-2"]),
    )
    expect(large.imgClassName.split(/\s+/)).toContain("size-6")
    expect(large.imgClassName).not.toMatch(/\bp-0\.5\b|\bp-1\b|\bbg-icon-backing\b|\bml-2\b/)
  })
})
