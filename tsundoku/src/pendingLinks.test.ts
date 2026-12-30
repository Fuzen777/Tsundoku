import { describe, expect, it } from "vitest"
import type { PendingLink } from "./bindings/PendingLink"
import type { PendingState } from "./bindings/PendingState"
import type { VideoPreview } from "./bindings/VideoPreview"
import { opensPickerOnDoubleClick, pendingBadgeCount, pendingBatches, startsFromTile, startsWithAll } from "./pendingLinks"

function link(id: number, state: PendingState, fields: Partial<PendingLink> = {}): PendingLink {
  return {
    id,
    state,
    preview: null,
    startWhenRead: false,
    removedBefore: false,
    link: `https://example.com/${id}`,
    ...fields,
  } as PendingLink
}

/** A read link's preview, downloaded before or not. */
function read(downloadedBefore: boolean, inQueue = false): VideoPreview {
  return {
    video: { url: "https://example.com/video", postFiles: [], sharedFiles: [] },
    lastDownload: downloadedBefore ? { downloadedAt: 1, preset: "Best" } : null,
    inQueue,
  } as unknown as VideoPreview
}

/** Each batch's kind, the IDs of the links it acts on, and whether it's an icon after the heading. */
function batchesOf(links: PendingLink[]) {
  return pendingBatches(links).map(({ kind, links: these, inline }) => ({ kind, ids: these.map(({ id }) => id), inline }))
}

describe("pendingBatches", () => {
  it("offers Try Again and Remove as icons under Couldn't Be Read, Copy Links in its menu only", () => {
    expect(batchesOf([link(1, "failed"), link(2, "failed")])).toEqual([
      { kind: "tryAgain", ids: [1, 2], inline: true },
      { kind: "copyLinks", ids: [1, 2], inline: false },
      { kind: "remove", ids: [1, 2], inline: true },
    ])
  })

  it("offers Remove as the icon under Downloaded Before, Download Again in its menu only", () => {
    const again = [link(1, "ready", { preview: read(true) }), link(2, "ready", { preview: read(true) })]
    expect(batchesOf(again)).toEqual([
      { kind: "downloadAgain", ids: [1, 2], inline: false },
      { kind: "copyLinks", ids: [1, 2], inline: false },
      { kind: "remove", ids: [1, 2], inline: true },
    ])
  })

  it("starts what Start All would in a group of several kinds, and tries again only those that couldn't be read", () => {
    const mixed = [
      link(1, "ready", { preview: read(false) }),
      link(2, "waiting"),
      link(3, "ready", { preview: read(true) }),
      link(4, "failed"),
      link(5, "needsPassword"),
      link(6, "ready", { preview: read(false, true) }),
      link(7, "waiting", { startWhenRead: true }),
    ]
    expect(mixed.filter(startsWithAll).map(({ id }) => id)).toEqual([1, 2])
    expect(batchesOf(mixed)).toEqual([
      { kind: "start", ids: [1, 2], inline: true },
      { kind: "downloadAgain", ids: [3], inline: false },
      { kind: "tryAgain", ids: [4], inline: true },
      { kind: "copyLinks", ids: [1, 2, 3, 4, 5, 6, 7], inline: false },
      { kind: "remove", ids: [1, 2, 3, 4, 5, 6, 7], inline: true },
    ])
  })

  it("offers Pre-Fetch and Re-Fetch for Needs Attention profiles alongside Copy Links and Remove", () => {
    const saved = {
      kind: "channel" as const,
      title: "Saved Channel",
      siteName: "youtube.com",
      thumbnailUrl: null,
      itemCount: 50,
      newestOnly: true,
      hasMore: true,
      total: null,
      pickedCount: null,
    }
    expect(
      batchesOf([
        link(1, "needsPicking", { savedListing: null }),
        link(2, "needsPicking", { savedListing: saved }),
        link(3, "needsPicking", { savedListing: null, prefetchState: "fetching" }),
        link(5, "needsPicking", { savedListing: saved, loadMoreState: "loading" }),
        link(4, "ready", { preview: read(false, true) }),
      ]),
    ).toEqual([
      { kind: "prefetch", ids: [1], inline: false },
      { kind: "refetch", ids: [2], inline: false },
      { kind: "copyLinks", ids: [1, 2, 3, 5, 4], inline: false },
      { kind: "remove", ids: [1, 2, 3, 5, 4], inline: true },
    ])
  })

  it("offers nothing for an empty group", () => {
    expect(pendingBatches([])).toEqual([])
  })
})

describe("opensPickerOnDoubleClick", () => {
  it("opens the picker on double-click only for Needs Attention links", () => {
    expect(opensPickerOnDoubleClick(link(1, "needsPicking"))).toBe(true)
    expect(opensPickerOnDoubleClick(link(2, "ready", { preview: read(false) }))).toBe(false)
    expect(opensPickerOnDoubleClick(link(3, "waiting"))).toBe(false)
    expect(opensPickerOnDoubleClick(link(4, "reading"))).toBe(false)
    expect(opensPickerOnDoubleClick(link(5, "failed"))).toBe(false)
    expect(opensPickerOnDoubleClick(link(6, "needsPassword"))).toBe(false)
    expect(opensPickerOnDoubleClick(link(7, "ready", { preview: read(false, true) }))).toBe(false)
  })
})

describe("pendingBadgeCount", () => {
  it("counts visible non-failed links and excludes failed, Removed Before, Downloaded Before, and background-checked links", () => {
    const links = [
      link(1, "ready", { preview: read(false) }),
      link(2, "waiting"),
      link(3, "needsPicking"),
      link(4, "needsPassword"),
      link(5, "ready", { preview: read(true) }),
      link(6, "ready", { preview: read(false, true) }),
      link(7, "waiting", { caught: true }),
      link(8, "reading", { fromFile: true }),
      link(9, "reading", { fromPage: true }),
      link(10, "failed"),
      link(11, "failed", { caught: true }),
      link(12, "failed", { error: { kind: "pixivSignInNeeded", refused: false } }),
      link(13, "failed", { error: { kind: "noVideo", detail: "Post has text only" } }),
      link(14, "ready", { removedBefore: true, preview: read(false) }),
    ]
    expect(pendingBadgeCount(links)).toBe(5)
  })

  it("excludes Downloaded Before single items, posts, and shared folders while keeping fresh and queued links", () => {
    const downloadedSingle = link(1, "ready", { preview: read(true) })
    const downloadedPost = link(2, "ready", {
      preview: {
        ...read(true),
        video: {
          url: "https://example.com/post",
          postFiles: [{ number: 1, picked: true }],
          sharedFiles: [],
        },
      } as unknown as VideoPreview,
    })
    const downloadedFolder = link(3, "ready", {
      preview: {
        ...read(true),
        video: {
          url: "https://example.com/folder",
          postFiles: [],
          sharedFiles: [{ path: "a.txt", picked: true }],
        },
      } as unknown as VideoPreview,
    })
    expect(pendingBadgeCount([downloadedSingle, downloadedPost, downloadedFolder])).toBe(0)
    expect(pendingBadgeCount([link(4, "ready", { preview: read(false) })])).toBe(1)
    expect(pendingBadgeCount([link(5, "ready", { preview: read(false, true) })])).toBe(1)
  })

  it("excludes Removed Before links from Start All while still allowing explicit individual Start", () => {
    const removedItem = link(1, "ready", { removedBefore: true, preview: read(false) })
    const normalItem = link(2, "ready", { preview: read(false) })
    expect(startsWithAll(removedItem)).toBe(false)
    expect(startsFromTile(removedItem)).toBe(true)
    expect(batchesOf([removedItem])).toEqual([
      { kind: "copyLinks", ids: [1], inline: false },
      { kind: "remove", ids: [1], inline: true },
    ])
    expect(batchesOf([removedItem, normalItem])).toEqual([
      { kind: "start", ids: [2], inline: true },
      { kind: "copyLinks", ids: [1, 2], inline: false },
      { kind: "remove", ids: [1, 2], inline: true },
    ])
  })
})
