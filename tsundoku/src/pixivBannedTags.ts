import type { VideoInfo } from "./bindings/VideoInfo"

function cleanTag(raw: string): string {
  return raw.trim().replace(/^#+/, "").trim()
}

/** Normalizes a single banned-tag entry by trimming surrounding whitespace and leading `#` symbols. */
export function normalizeBannedTag(raw: string): string {
  return cleanTag(raw)
}

/** Normalizes a banned-tag list: trims whitespace, strips leading `#`, drops blanks, and deduplicates
 * case-insensitively while preserving first-seen casing and order. */
export function normalizeBannedTags(tags: readonly string[]): string[] {
  const seen = new Set<string>()
  const out: string[] = []
  for (const raw of tags) {
    const cleaned = cleanTag(raw)
    const key = cleaned.toLowerCase()
    if (cleaned && !seen.has(key)) {
      seen.add(key)
      out.push(cleaned)
    }
  }
  return out
}

/** Whether `video` comes from Pixiv (artwork or novel). */
export function isPixivVideo(video: Pick<VideoInfo, "site" | "siteName">): boolean {
  return video.site.toLowerCase() === "pixiv" || video.siteName.toLowerCase() === "pixiv.net"
}

/** Matches a single banned-tag pattern against a tag name, ignoring case and leading `#`.
 * Patterns without `*` match exactly; `*` matches zero or more Unicode characters. */
export function matchesTagPattern(pattern: string, candidate: string): boolean {
  const patText = cleanTag(pattern).toLowerCase()
  const candText = cleanTag(candidate).toLowerCase()
  if (!patText || !candText) return false
  if (!patText.includes("*")) return patText === candText
  return globMatch([...patText], [...candText])
}

function globMatch(pat: readonly string[], txt: readonly string[]): boolean {
  let pi = 0
  let ti = 0
  let star = -1
  let backtrackTi = 0
  while (ti < txt.length) {
    if (pi < pat.length && pat[pi] === "*") {
      star = pi
      backtrackTi = ti
      pi += 1
    } else if (pi < pat.length && pat[pi] === txt[ti]) {
      pi += 1
      ti += 1
    } else if (star !== -1) {
      pi = star + 1
      backtrackTi += 1
      ti = backtrackTi
    } else {
      return false
    }
  }
  while (pi < pat.length && pat[pi] === "*") pi += 1
  return pi === pat.length
}

/** Returns the distinct display tag labels matched by `patterns` on a Pixiv work, preferring the side that matched. */
export function matchedPixivBannedTags(
  video: Pick<VideoInfo, "site" | "siteName" | "tags">,
  patterns: readonly string[],
): string[] {
  if (patterns.length === 0 || !isPixivVideo(video) || !video.tags?.length) return []
  const seen = new Set<string>()
  const matched: string[] = []
  for (const tag of video.tags) {
    const englishMatched =
      Boolean(tag.english) && patterns.some((pattern) => matchesTagPattern(pattern, tag.english ?? ""))
    const nameMatched = patterns.some((pattern) => matchesTagPattern(pattern, tag.name))
    if (!englishMatched && !nameMatched) continue
    const label = nameMatched ? tag.name : (tag.english ?? tag.name)
    const key = label.toLowerCase()
    if (!seen.has(key)) {
      seen.add(key)
      matched.push(label)
    }
  }
  return matched
}

/** Whether `video` is a Pixiv work carrying at least one banned tag. */
export function hasPixivBannedTag(
  video: Pick<VideoInfo, "site" | "siteName" | "tags">,
  patterns: readonly string[],
): boolean {
  return matchedPixivBannedTags(video, patterns).length > 0
}
