import { describe, expect, it } from "vitest"
import type { PendingLink } from "./bindings/PendingLink"
import { historyCreatorPicture, pendingPicture, postPicture } from "./creatorPictures"

const urlOf = (file: string) => `creatorpicture://localhost/${file}`

function link(fields: Partial<PendingLink>): PendingLink {
  return { id: 1, state: "failed", preview: null, creator: null, creatorPicture: null, ...fields } as PendingLink
}

const sam = { site: "patreon", id: "70261", name: "Sam's Art" }

describe("postPicture", () => {
  it("takes the first picture of its own there is, else the creator's", () => {
    expect(postPicture([null, "https://a/1.jpg", "https://a/2.jpg"], "c")).toEqual({
      kind: "thumbnail",
      url: "https://a/1.jpg",
    })
    expect(postPicture([null, undefined, ""], "c")).toEqual({ kind: "creator", url: "c" })
    expect(postPicture([], null)).toBeNull()
  })
})

describe("pendingPicture", () => {
  it("shows the creator's picture while the post can't be read", () => {
    expect(pendingPicture(link({ creator: sam, creatorPicture: "patreon-0123456789abcdef.jpg" }), urlOf)).toEqual({
      kind: "creator",
      url: "creatorpicture://localhost/patreon-0123456789abcdef.jpg",
    })
  })

  it("prefers a locked post's cover to its creator's picture", () => {
    const locked = link({
      creator: { ...sam, site: "fanbox", coverUrl: "https://pixiv.pximg.net/cover.jpeg" },
      creatorPicture: "fanbox-0123456789abcdef.jpg",
    })
    expect(pendingPicture(locked, urlOf)).toEqual({ kind: "thumbnail", url: "https://pixiv.pximg.net/cover.jpeg" })
  })

  it("prefers the post's own picture once it's read, and falls back to the creator's without one", () => {
    const read = (thumbnailUrl: string | null) =>
      link({
        state: "ready",
        preview: { video: { thumbnailUrl } } as PendingLink["preview"],
        creator: sam,
        creatorPicture: "patreon-0123456789abcdef.jpg",
      })
    expect(pendingPicture(read("https://a/post.jpg"), urlOf)).toEqual({ kind: "thumbnail", url: "https://a/post.jpg" })
    expect(pendingPicture(read(null), urlOf)?.kind).toBe("creator")
  })

  it("shows nothing before the creator's picture is kept", () => {
    expect(pendingPicture(link({ creator: sam }), urlOf)).toBeNull()
  })
})

describe("historyCreatorPicture", () => {
  it("gives the creator's picture only when the item has none of its own", () => {
    const item = { thumbnailFile: null, thumbnailUrl: null, creatorPicture: "patreon-0123456789abcdef.jpg" }
    expect(historyCreatorPicture(item, urlOf)).toBe("creatorpicture://localhost/patreon-0123456789abcdef.jpg")
    expect(historyCreatorPicture({ ...item, thumbnailFile: "patreon-1.jpg" }, urlOf)).toBeNull()
    expect(historyCreatorPicture({ ...item, thumbnailUrl: "https://a/post.jpg" }, urlOf)).toBeNull()
    expect(historyCreatorPicture({ ...item, creatorPicture: null }, urlOf)).toBeNull()
  })
})
