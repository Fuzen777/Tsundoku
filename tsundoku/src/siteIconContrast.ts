import type { ResolvedTheme } from "./theme"

export type SiteIconTreatment = "none" | "invert" | "backing" | "outline"

export const SMALL_ICON_MAX_PX = 14
export const DEFAULT_ICON_SIZE_PX = 16
export const LARGE_BACKING_MIN_PX = 24

export interface SiteIconPresentation {
  treatment: SiteIconTreatment
  iconSizePx: number
  isSmall: boolean
  imgClassName: string
  wrapperClassName: string | null
}

export interface SiteIconMetrics {
  darkContrastingShare: number
  darkStrongShare: number
  lightContrastingShare: number
  lightStrongShare: number
  meanChroma: number
  chromaticShare: number
  hasTransparentBackground: boolean
}

const SAMPLE_SIZE = 32
const VISIBLE_ALPHA = 48
const DARK_SURFACE_LUMINANCE = 0.024
const LIGHT_SURFACE_LUMINANCE = 0.86
const MIN_CONTRAST_DARK = 2.0
const MIN_CONTRAST_LIGHT = 1.65
const STRONG_CONTRAST = 3.0
const LEGIBLE_SHARE = 0.18
const STRONG_LEGIBLE_SHARE = 0.08
const MONOCHROME_MAX_MEAN_CHROMA = 0.12
const CHROMATIC_PIXEL_THRESHOLD = 0.18
const MONOCHROME_MAX_CHROMATIC_SHARE = 0.15
const TRANSPARENT_BG_MIN_RATIO = 0.15
const MAX_CACHE_ENTRIES = 512

const metricsCache = new Map<string, SiteIconMetrics | null>()
let scratchCanvas: HTMLCanvasElement | null = null

function linearize(channel: number): number {
  return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4
}

function relativeLuminance(r: number, g: number, b: number): number {
  return 0.2126 * linearize(r) + 0.7152 * linearize(g) + 0.0722 * linearize(b)
}

function contrastRatio(l1: number, l2: number): number {
  const lighter = Math.max(l1, l2)
  const darker = Math.min(l1, l2)
  return (lighter + 0.05) / (darker + 0.05)
}

/** Extracts contrast, saturation, and transparency stats from RGBA pixels for theme-legibility decisions. */
export function analyzeImageData(data: Uint8ClampedArray, width: number, height: number): SiteIconMetrics | null {
  if (width <= 0 || height <= 0 || data.length < width * height * 4) return null

  const totalPixels = width * height
  let transparentPixels = 0
  let weightSum = 0
  let weightedChromaSum = 0
  let chromaticWeight = 0
  let darkContrastingWeight = 0
  let darkStrongWeight = 0
  let lightContrastingWeight = 0
  let lightStrongWeight = 0

  for (let offset = 0; offset < totalPixels * 4; offset += 4) {
    const alpha = data[offset + 3]
    if (alpha < VISIBLE_ALPHA) {
      transparentPixels += 1
      continue
    }

    const r = data[offset] / 255
    const g = data[offset + 1] / 255
    const b = data[offset + 2] / 255
    const weight = alpha / 255

    const chroma = Math.max(r, g, b) - Math.min(r, g, b)
    const lum = relativeLuminance(r, g, b)

    weightSum += weight
    weightedChromaSum += chroma * weight
    if (chroma >= CHROMATIC_PIXEL_THRESHOLD) chromaticWeight += weight

    const darkContrast = contrastRatio(lum, DARK_SURFACE_LUMINANCE)
    if (darkContrast >= MIN_CONTRAST_DARK) darkContrastingWeight += weight
    if (darkContrast >= STRONG_CONTRAST) darkStrongWeight += weight

    const lightContrast = contrastRatio(lum, LIGHT_SURFACE_LUMINANCE)
    if (lightContrast >= MIN_CONTRAST_LIGHT) lightContrastingWeight += weight
    if (lightContrast >= STRONG_CONTRAST) lightStrongWeight += weight
  }

  if (weightSum === 0) return null

  let transparentCorners = 0
  if (width >= 2 && height >= 2) {
    const corners = [
      (0 * width + 0) * 4 + 3,
      (0 * width + (width - 1)) * 4 + 3,
      ((height - 1) * width + 0) * 4 + 3,
      ((height - 1) * width + (width - 1)) * 4 + 3,
    ]
    for (const alphaIndex of corners) {
      if (data[alphaIndex] < VISIBLE_ALPHA) transparentCorners += 1
    }
  }

  const hasTransparentBackground =
    width >= 2 &&
    height >= 2 &&
    transparentPixels / totalPixels >= TRANSPARENT_BG_MIN_RATIO &&
    transparentCorners >= 3

  return {
    darkContrastingShare: darkContrastingWeight / weightSum,
    darkStrongShare: darkStrongWeight / weightSum,
    lightContrastingShare: lightContrastingWeight / weightSum,
    lightStrongShare: lightStrongWeight / weightSum,
    meanChroma: weightedChromaSum / weightSum,
    chromaticShare: chromaticWeight / weightSum,
    hasTransparentBackground,
  }
}

const SIZE_UTILITY_PREFIX = /^(?:size|w|h)-/
const SIZE_SCALE_PATTERN = /^(?:size|w|h)-(\d+(?:\.\d+)?)$/
const SIZE_PX_PATTERN = /^(?:size|w|h)-\[(\d+(?:\.\d+)?)px\]$/
const SIZE_REM_PATTERN = /^(?:size|w|h)-\[(\d+(?:\.\d+)?)rem\]$/

/** Reads the smallest declared Tailwind size/width/height utility from `className` in pixels, defaulting to 16 px. */
export function parseSiteIconSizePx(className?: string): number {
  if (!className) return DEFAULT_ICON_SIZE_PX

  let smallest: number | null = null
  for (const token of className.split(/\s+/)) {
    if (!token) continue
    let parsed: number | null = null
    const scaleMatch = SIZE_SCALE_PATTERN.exec(token)
    if (scaleMatch) {
      parsed = Number(scaleMatch[1]) * 4
    } else {
      const pxMatch = SIZE_PX_PATTERN.exec(token)
      if (pxMatch) {
        parsed = Number(pxMatch[1])
      } else {
        const remMatch = SIZE_REM_PATTERN.exec(token)
        if (remMatch) parsed = Number(remMatch[1]) * 16
      }
    }
    if (parsed !== null && Number.isFinite(parsed) && parsed > 0) {
      smallest = smallest === null ? parsed : Math.min(smallest, parsed)
    }
  }

  return smallest ?? DEFAULT_ICON_SIZE_PX
}

/** Splits Tailwind `size-*`/`w-*`/`h-*` utilities from layout classes so the image always keeps its declared size. */
export function splitSiteIconClassName(className?: string): { sizeClasses: string; otherClasses: string } {
  if (!className) return { sizeClasses: "size-4", otherClasses: "" }

  const sizeTokens: string[] = []
  const otherTokens: string[] = []
  for (const token of className.split(/\s+/)) {
    if (!token) continue
    if (SIZE_UTILITY_PREFIX.test(token)) sizeTokens.push(token)
    else otherTokens.push(token)
  }

  return {
    sizeClasses: sizeTokens.length > 0 ? sizeTokens.join(" ") : "size-4",
    otherClasses: otherTokens.join(" "),
  }
}

/** Chooses whether a site icon stays untouched, inverts, sits on an outer backing disk, or uses a tight halo. */
export function chooseSiteIconTreatment(
  metrics: SiteIconMetrics | null,
  theme: ResolvedTheme,
  iconSizePx = DEFAULT_ICON_SIZE_PX,
): SiteIconTreatment {
  if (!metrics) return "none"

  const contrastingShare = theme === "dark" ? metrics.darkContrastingShare : metrics.lightContrastingShare
  const strongShare = theme === "dark" ? metrics.darkStrongShare : metrics.lightStrongShare
  if (contrastingShare >= LEGIBLE_SHARE || strongShare >= STRONG_LEGIBLE_SHARE) return "none"

  const isMonochrome =
    metrics.meanChroma <= MONOCHROME_MAX_MEAN_CHROMA && metrics.chromaticShare < MONOCHROME_MAX_CHROMATIC_SHARE
  if (isMonochrome && metrics.hasTransparentBackground) return "invert"

  return iconSizePx <= SMALL_ICON_MAX_PX ? "outline" : "backing"
}

/** Computes wrapper and image classes so small icons never shrink and standard icons keep backing outside the glyph. */
export function siteIconPresentation(
  metrics: SiteIconMetrics | null,
  theme: ResolvedTheme,
  className?: string,
): SiteIconPresentation {
  const iconSizePx = parseSiteIconSizePx(className)
  const isSmall = iconSizePx <= SMALL_ICON_MAX_PX
  const { sizeClasses, otherClasses } = splitSiteIconClassName(className)
  const treatment = chooseSiteIconTreatment(metrics, theme, iconSizePx)

  if (isSmall) {
    const imgClassName = [
      sizeClasses,
      "shrink-0 rounded-sm object-contain",
      treatment === "invert" ? "invert" : "",
      treatment === "outline" ? "site-icon-outline" : "",
      otherClasses,
    ]
      .filter(Boolean)
      .join(" ")
    return { treatment, iconSizePx, isSmall, imgClassName, wrapperClassName: null }
  }

  const backingRing = iconSizePx >= LARGE_BACKING_MIN_PX ? "p-1 -m-1" : "p-0.5 -m-0.5"
  const wrapperClassName = [
    "inline-flex shrink-0 items-center justify-center",
    treatment === "backing" ? `rounded-full bg-icon-backing ${backingRing}` : "",
    otherClasses,
  ]
    .filter(Boolean)
    .join(" ")
  const imgClassName = [
    sizeClasses,
    "shrink-0 object-contain",
    treatment !== "backing" ? "rounded-sm" : "",
    treatment === "invert" ? "invert" : "",
  ]
    .filter(Boolean)
    .join(" ")

  return { treatment, iconSizePx, isSmall, imgClassName, wrapperClassName }
}

export function getCachedSiteIconMetrics(cacheKey: string): SiteIconMetrics | null | undefined {
  return metricsCache.get(cacheKey)
}

export function clearSiteIconMetricsCache(): void {
  metricsCache.clear()
}

function storeMetrics(cacheKey: string, metrics: SiteIconMetrics | null): void {
  if (!metricsCache.has(cacheKey) && metricsCache.size >= MAX_CACHE_ENTRIES) {
    const oldest = metricsCache.keys().next().value
    if (oldest !== undefined) metricsCache.delete(oldest)
  }
  metricsCache.set(cacheKey, metrics)
}

function getScratchCanvas(): HTMLCanvasElement | null {
  if (scratchCanvas) return scratchCanvas
  if (typeof document === "undefined") return null
  scratchCanvas = document.createElement("canvas")
  scratchCanvas.width = SAMPLE_SIZE
  scratchCanvas.height = SAMPLE_SIZE
  return scratchCanvas
}

/** Samples a loaded icon image once via an offscreen canvas, caching metrics by `cacheKey`. */
export function measureSiteIcon(image: HTMLImageElement, cacheKey: string): SiteIconMetrics | null {
  if (metricsCache.has(cacheKey)) return metricsCache.get(cacheKey) ?? null

  let metrics: SiteIconMetrics | null = null
  try {
    const canvas = getScratchCanvas()
    const ctx = canvas?.getContext("2d", { willReadFrequently: true })
    if (canvas && ctx) {
      const naturalWidth = image.naturalWidth
      const naturalHeight = image.naturalHeight
      let drawWidth = SAMPLE_SIZE
      let drawHeight = SAMPLE_SIZE
      if (naturalWidth > 0 && naturalHeight > 0) {
        if (naturalWidth >= naturalHeight) {
          drawWidth = SAMPLE_SIZE
          drawHeight = Math.max(1, Math.round((naturalHeight / naturalWidth) * SAMPLE_SIZE))
        } else {
          drawHeight = SAMPLE_SIZE
          drawWidth = Math.max(1, Math.round((naturalWidth / naturalHeight) * SAMPLE_SIZE))
        }
      }
      ctx.clearRect(0, 0, SAMPLE_SIZE, SAMPLE_SIZE)
      ctx.drawImage(image, 0, 0, drawWidth, drawHeight)
      const { data } = ctx.getImageData(0, 0, drawWidth, drawHeight)
      metrics = analyzeImageData(data, drawWidth, drawHeight)
    }
  } catch {
    metrics = null
  }

  storeMetrics(cacheKey, metrics)
  return metrics
}
