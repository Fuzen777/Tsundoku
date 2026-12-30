import { describe, expect, it } from "vitest"
import type { VideoInfo } from "./bindings/VideoInfo"
import {
  hasPixivBannedTag,
  isPixivVideo,
  matchedPixivBannedTags,
  matchesTagPattern,
  normalizeBannedTags,
} from "./pixivBannedTags"

function pixivVideo(
  tags: VideoInfo["tags"],
  overrides: Partial<Pick<VideoInfo, "site" | "siteName" | "url">> = {},
): Pick<VideoInfo, "site" | "siteName" | "tags"> {
  return {
    site: overrides.site ?? "pixiv",
    siteName: overrides.siteName ?? "pixiv.net",
    tags,
  }
}

describe("pixivBannedTags", () => {
  it("normalizes entries by trimming whitespace, stripping leading #, dropping blanks, and deduping", () => {
    expect(normalizeBannedTags([" #R-18G ", "r-18g", "", "###", "  原神  ", "AI*"])).toEqual([
      "R-18G",
      "原神",
      "AI*",
    ])
  })

  it("matches exact Japanese and English tag names case-insensitively", () => {
    const work = pixivVideo([
      { name: "R-18" },
      { name: "原神", english: "Genshin Impact" },
    ])
    expect(hasPixivBannedTag(work, ["R-18G"])).toBe(false)
    expect(hasPixivBannedTag(work, ["r-18"])).toBe(true)
    expect(matchedPixivBannedTags(work, ["#原神"])).toEqual(["原神"])
    expect(matchedPixivBannedTags(work, ["genshin impact"])).toEqual(["Genshin Impact"])
    expect(hasPixivBannedTag(work, ["genshin"])).toBe(false)
  })

  it("supports Unicode * wildcards without accidental substring matches", () => {
    expect(matchesTagPattern("*guro*", "ero guro")).toBe(true)
    expect(matchesTagPattern("AI*", "AI生成")).toBe(true)
    expect(matchesTagPattern("*1000users*", "オリジナル1000users入り")).toBe(true)
    expect(matchesTagPattern("a*b*c", "axxxbyyyc")).toBe(true)
    expect(matchesTagPattern("**AI**", "AI")).toBe(true)
    expect(matchesTagPattern("AI*", "maid")).toBe(false)
    expect(matchesTagPattern("AI*", "hair")).toBe(false)
    expect(matchesTagPattern("a*b*c", "axxxc")).toBe(false)
    expect(matchesTagPattern("", "anything")).toBe(false)
    expect(matchesTagPattern("anything", "")).toBe(false)
  })

  it("applies to Pixiv works only and returns empty matches when patterns are empty", () => {
    const twitter = pixivVideo([{ name: "R-18G" }], { site: "twitter", siteName: "x.com" })
    expect(isPixivVideo(twitter)).toBe(false)
    expect(hasPixivBannedTag(twitter, ["R-18G"])).toBe(false)

    const pixiv = pixivVideo([{ name: "R-18G" }])
    expect(isPixivVideo(pixiv)).toBe(true)
    expect(hasPixivBannedTag(pixiv, [])).toBe(false)
  })
})
