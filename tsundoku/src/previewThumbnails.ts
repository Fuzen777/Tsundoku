import { useState } from "react"
import { previewThumbnailUrl } from "./api"

export interface PreviewImageSource {
  url: string | null
  fallbackUrl: string | null
}

/** Resolves a remote preview URL through the on-disk `previewthumbnail` cache while keeping the original URL as a
 * live fallback if the cache miss returns 404. */
export function cachedPreviewSource(
  rawUrl: string | null | undefined,
  toCached: (url: string) => string = previewThumbnailUrl,
): PreviewImageSource {
  if (!rawUrl) return { url: null, fallbackUrl: null }
  const cached = toCached(rawUrl)
  return {
    url: cached,
    fallbackUrl: cached !== rawUrl ? rawUrl : null,
  }
}

/** Resolves a preview image URL through `previewthumbnail` when `cacheOnDisk` is enabled, or returns the raw URL
 * unchanged when live-only. */
export function previewImageSource(
  rawUrl: string | null | undefined,
  cacheOnDisk: boolean,
  toCached: (url: string) => string = previewThumbnailUrl,
): PreviewImageSource {
  if (!rawUrl) return { url: null, fallbackUrl: null }
  return cacheOnDisk ? cachedPreviewSource(rawUrl, toCached) : { url: rawUrl, fallbackUrl: null }
}

/** Deduplicated non-empty image URLs in fallback order. */
export function imageSources(primary: string | null | undefined, fallback?: string | null): string[] {
  const list: string[] = []
  for (const candidate of [primary, fallback]) {
    if (candidate && !list.includes(candidate)) list.push(candidate)
  }
  return list
}

/** How long a tile drawn again skips a picture that didn't load. */
const FAILED_PICTURE_MS = 60_000

/** When each picture that didn't load last failed, by its address. */
const failedPictures = new Map<string, number>()

/** The first of `sources` that didn't fail in the last minute, or their number when all did. */
export function firstWorthTrying(sources: readonly string[], failed: ReadonlyMap<string, number>, now: number): number {
  const index = sources.findIndex((source) => now - (failed.get(source) ?? -Infinity) >= FAILED_PICTURE_MS)
  return index === -1 ? sources.length : index
}

interface ImageSourceOptions {
  /** Starts past what failed within the last minute, for Masonry's tiles: tried again each time its tab opens, a picture
   * that doesn't load changed the tile's shape, and moved the others, each time (TSUN-210). */
  skipFailed?: boolean
}

/** Tracks image load fallback across `[primary, fallback]`, resetting automatically when the URLs change. */
export function useImageSource(
  primary: string | null | undefined,
  fallback?: string | null,
  { skipFailed = false }: ImageSourceOptions = {},
) {
  const sources = imageSources(primary, fallback)
  const key = sources.join("\n")
  const [attempt, setAttempt] = useState(() => ({
    key,
    index: skipFailed ? firstWorthTrying(sources, failedPictures, Date.now()) : 0,
  }))
  const index = attempt.key === key ? attempt.index : 0
  return {
    source: sources.at(index) ?? null,
    advance: () => {
      const failed = sources.at(index)
      if (failed !== undefined) failedPictures.set(failed, Date.now())
      setAttempt((current) => ({
        key,
        index: (current.key === key ? current.index : 0) + 1,
      }))
    },
  }
}
