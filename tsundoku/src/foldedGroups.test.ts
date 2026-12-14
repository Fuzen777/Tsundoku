import { afterEach, beforeEach, describe, expect, it } from "vitest"
import type { FoldedHeaders } from "./bindings/FoldedHeaders"
import {
  EMPTY_FOLDED_HEADERS,
  configureFoldedGroupsPersistence,
  hydrateFoldedGroups,
  setGroupFolded,
  snapshotFoldedHeaders,
  toggleFoldedHeader,
  unfoldViewGroups,
} from "./foldedGroups"

describe("foldedGroups persistence", () => {
  const savedBatches: FoldedHeaders[] = []

  beforeEach(async () => {
    savedBatches.length = 0
    hydrateFoldedGroups(EMPTY_FOLDED_HEADERS, { force: true })
    await configureFoldedGroupsPersistence(async (headers) => {
      savedBatches.push(headers)
    })
  })

  afterEach(async () => {
    hydrateFoldedGroups(EMPTY_FOLDED_HEADERS, { force: true })
    await configureFoldedGroupsPersistence(undefined)
  })

  it("hydrates top-level, nested subgroup, and bundle keys across all five grouped views", () => {
    const stored: FoldedHeaders = {
      pending: ["/needsAccount", "/failed", "/failed/youtube.com", "/ready/bundle:pkg:1", "/failed", ""],
      queue: ["/downloading/youtube.com", "/paused/bundle:src:https%3A%2F%2Fx.com"],
      watched: ["/disabled-site:x.com", "/site:fanbox.cc"],
      history: ["/2026-12"],
      torrents: ["/seeding", "/downloading/torrent_tracker"],
    }
    hydrateFoldedGroups(stored, { force: true })

    expect(snapshotFoldedHeaders()).toEqual({
      pending: ["/failed", "/failed/youtube.com", "/needsAccount", "/ready/bundle:pkg:1"],
      queue: ["/downloading/youtube.com", "/paused/bundle:src:https%3A%2F%2Fx.com"],
      watched: ["/disabled-site:x.com", "/site:fanbox.cc"],
      history: ["/2026-12"],
      torrents: ["/downloading/torrent_tracker", "/seeding"],
    })
  })

  it("protects pre-hydration user toggles while still hydrating untouched views", async () => {
    toggleFoldedHeader("pending", "/needsAccount")
    await configureFoldedGroupsPersistence(async (headers) => {
      savedBatches.push(headers)
    })

    hydrateFoldedGroups({
      ...EMPTY_FOLDED_HEADERS,
      pending: ["/failed"],
      history: ["/2026-12"],
    })

    expect(snapshotFoldedHeaders().pending).toEqual(["/needsAccount"])
    expect(snapshotFoldedHeaders().history).toEqual(["/2026-12"])
  })

  it("serializes toggle, setFolded, and unfoldAll cleanly without dropping keys", async () => {
    let releaseFirst!: () => void
    const firstSave = new Promise<void>((resolve) => {
      releaseFirst = resolve
    })
    let calls = 0
    const order: string[][] = []
    await configureFoldedGroupsPersistence(async (headers) => {
      calls += 1
      if (calls === 1) await firstSave
      order.push(headers.pending)
    })

    try {
      toggleFoldedHeader("pending", "/failed")
      setGroupFolded("pending", "needsAccount", true)
      toggleFoldedHeader("pending", "/ready/bundle:pkg:1")
      // Flush one microtask tick so `pendingSave.then(...)` enters the first persist call.
      await Promise.resolve()
      expect(calls).toBe(1)
    } finally {
      releaseFirst()
    }
    await configureFoldedGroupsPersistence(async (headers) => {
      order.push(headers.pending)
    })

    expect(order).toEqual([
      ["/failed"],
      ["/failed", "/needsAccount"],
      ["/failed", "/needsAccount", "/ready/bundle:pkg:1"],
    ])

    unfoldViewGroups("pending")
    await configureFoldedGroupsPersistence(undefined)
    expect(snapshotFoldedHeaders().pending).toEqual([])
  })
})
