import { describe, expect, it } from "vitest"
import { describeListingProgress, listingProgressFraction } from "./listingProgress"

describe("listingProgressFraction", () => {
  it("returns undefined for indeterminate stages", () => {
    expect(listingProgressFraction(null)).toBeUndefined()
    expect(listingProgressFraction({ kind: "connecting" })).toBeUndefined()
    expect(listingProgressFraction({ kind: "readingProfile" })).toBeUndefined()
    expect(listingProgressFraction({ kind: "readingItems", items: 5, total: null })).toBeUndefined()
  })

  it("computes item and page fractions cleanly", () => {
    expect(
      listingProgressFraction({
        kind: "readingPage",
        page: 1,
        totalPages: 2,
        approximate: false,
        items: 0,
        totalItems: 20,
      }),
    ).toBe(0.25)
    expect(
      listingProgressFraction({
        kind: "readingPage",
        page: 2,
        totalPages: 5,
        approximate: true,
        items: 12,
        totalItems: 50,
      }),
    ).toBeCloseTo(0.24)
    expect(listingProgressFraction({ kind: "readingItems", items: 25, total: 50 })).toBe(0.5)
    expect(
      listingProgressFraction({
        kind: "waiting",
        site: "Instagram",
        seconds: 8,
        until: 1234,
        fractionNum: 3,
        fractionDen: 5,
      }),
    ).toBeCloseTo(0.6)
  })
})

describe("describeListingProgress", () => {
  it("formats each stage cleanly using listing kind nouns", () => {
    expect(describeListingProgress(null, "channel", "Listing…")).toBe("Listing…")
    expect(describeListingProgress({ kind: "connecting" }, "channel", "Listing…")).toBe("Connecting to site…")
    expect(describeListingProgress({ kind: "readingProfile" }, "account", "Listing…")).toBe("Reading profile info…")
    expect(
      describeListingProgress(
        {
          kind: "readingPage",
          page: 2,
          totalPages: 5,
          approximate: true,
          items: 12,
          totalItems: 50,
        },
        "account",
        "Listing…",
      ),
    ).toBe("Listing posts (12 / 50) · Page 2 of ~5…")
    expect(
      describeListingProgress(
        {
          kind: "readingPage",
          page: 3,
          totalPages: null,
          approximate: false,
          items: null,
          totalItems: null,
        },
        "playlist",
        "Listing…",
      ),
    ).toBe("Reading page 3…")
    expect(
      describeListingProgress({ kind: "readingItems", items: 17, total: 42 }, "playlist", "Listing…"),
    ).toBe("Listing items (17 / 42)…")
    expect(
      describeListingProgress({ kind: "readingItems", items: 30, total: null }, "channel", "Listing…"),
    ).toBe("Listed 30 videos so far…")
  })

  it("formats sleep countdowns and rate-limit waits", () => {
    expect(
      describeListingProgress(
        { kind: "waiting", site: "Instagram", seconds: 8, until: 10_000, fractionNum: 2, fractionDen: 5 },
        "account",
        "Listing…",
        { remainingSeconds: 5 },
      ),
    ).toBe("Waiting 5s between Instagram pages…")
    expect(
      describeListingProgress(
        { kind: "waiting", site: "X", seconds: null, until: 90_000, fractionNum: 1, fractionDen: 2 },
        "account",
        "Listing…",
        { waitLeft: "14:59 left" },
      ),
    ).toBe("Waiting for X (14:59 left)…")
    expect(
      describeListingProgress(
        { kind: "waiting", site: null, seconds: 0, until: null, fractionNum: null, fractionDen: null },
        "account",
        "Listing…",
      ),
    ).toBe("Waiting between pages…")
  })

  it("formats continuous multi-page batch progress cleanly across Load More and Load All", () => {
    expect(
      describeListingProgress(
        { kind: "readingPage", page: 3, totalPages: 4, approximate: true, items: 24, totalItems: 48 },
        "account",
        "Loading more posts…",
      ),
    ).toBe("Listing posts (24 / 48) · Page 3 of ~4…")
    expect(
      listingProgressFraction({
        kind: "readingPage",
        page: 3,
        totalPages: 4,
        approximate: true,
        items: 24,
        totalItems: 48,
      }),
    ).toBe(0.5)
  })
})
