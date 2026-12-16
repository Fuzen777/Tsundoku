import { describe, expect, it } from "vitest"
import {
  fillPlaceholders,
  insertPlaceholder,
  withPostAndNumber,
  sitePlaceholderGroup,
  watchedFolderPlaceholders,
} from "./placeholders"

describe("insertPlaceholder", () => {
  it("puts the placeholder where the cursor is", () => {
    expect(insertPlaceholder("D:\\Hydrus\\", "site", 10, 10)).toEqual({ text: "D:\\Hydrus\\{site}", cursor: 16 })
    expect(insertPlaceholder("ab", "uploader", 1, 1)).toEqual({ text: "a{uploader}b", cursor: 11 })
    expect(insertPlaceholder("", "site", 0, 0)).toEqual({ text: "{site}", cursor: 6 })
  })

  it("replaces the selected text", () => {
    expect(insertPlaceholder("D:\\old\\x", "uploader", 3, 6)).toEqual({ text: "D:\\{uploader}\\x", cursor: 13 })
  })
})

describe("withPostAndNumber", () => {
  it("adds the post, then the number, at the end, as the core names a rule's post files", () => {
    expect(withPostAndNumber("{tagsEn} {numberIfMany}", "Pixiv")).toBe("{tagsEn} {numberIfMany} {post}")
    expect(withPostAndNumber("{account}", "")).toBe("{account} {post} {number}")
    expect(withPostAndNumber("{POST} {Number} {site}", "")).toBe("{POST} {Number} {site}")
  })

  it("adds no post when the rule's folder gives each post its own", () => {
    expect(withPostAndNumber("{tagsEn} {numberIfMany}", "Pixiv\\{uploader}\\{ID}\\")).toBe("{tagsEn} {numberIfMany}")
    expect(withPostAndNumber("{tagsEn}", "{id}")).toBe("{tagsEn} {number}")
  })
})

describe("fillPlaceholders", () => {
  it("fills the placeholders it knows, in any case", () => {
    const values = { account: "natgeo", post: "DfPQchkG1tg", number: "1" }
    expect(fillPlaceholders("{account} {Post} {NUMBER}", values)).toBe("natgeo DfPQchkG1tg 1")
  })

  it("fills a placeholder whose name has capitals, as Settings' samples name them", () => {
    expect(fillPlaceholders("{numberIfMany} {tagsEn}", { numberIfMany: "1", tagsEn: "Genshin Impact" })).toBe(
      "1 Genshin Impact",
    )
  })

  it("leaves other braces as they are", () => {
    expect(fillPlaceholders("{post} {title} {x {}", { post: "a" })).toBe("a {title} {x {}")
  })
})

describe("sitePlaceholderGroup and watchedFolderPlaceholders", () => {
  it("detects Pixiv from site names and URLs and returns null for other sites", () => {
    expect(sitePlaceholderGroup("pixiv.net")).toBe("Pixiv")
    expect(sitePlaceholderGroup("Pixiv")).toBe("Pixiv")
    expect(sitePlaceholderGroup("https://www.pixiv.net/users/12345/artworks")).toBe("Pixiv")
    expect(sitePlaceholderGroup("x.com")).toBeNull()
    expect(sitePlaceholderGroup("youtube.com")).toBeNull()
    expect(sitePlaceholderGroup("")).toBeNull()
  })

  it("excludes torrent-only {tracker} everywhere and includes Pixiv placeholders only for Pixiv", () => {
    const xPlaceholders = watchedFolderPlaceholders("x.com")
    expect(xPlaceholders).not.toContain("tracker")
    expect(xPlaceholders).toContain("account")
    expect(xPlaceholders).toContain("uploader")
    expect(xPlaceholders).not.toContain("tagsJa")
    expect(xPlaceholders).not.toContain("series")

    const pixivPlaceholders = watchedFolderPlaceholders("pixiv.net")
    expect(pixivPlaceholders).not.toContain("tracker")
    expect(pixivPlaceholders).toContain("account")
    expect(pixivPlaceholders).toContain("tagsJa")
    expect(pixivPlaceholders).toContain("tagsEn")
    expect(pixivPlaceholders).toContain("tagsBoth")
    expect(pixivPlaceholders).toContain("rating")
    expect(pixivPlaceholders).toContain("workType")
    expect(pixivPlaceholders).toContain("ai")
    expect(pixivPlaceholders).toContain("series")
  })
})
