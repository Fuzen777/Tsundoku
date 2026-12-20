import { fromChangelogSections } from "@fuzen/ui/core"
import { describe, expect, it } from "vitest"
import { buildUpdateOfferState, parseUpdateOfferReleases } from "./useAppUpdateOffer"

describe("buildUpdateOfferState", () => {
  it("reports available, downloading, and failed phases for both installed and portable copies", () => {
    const update = { version: "v0.3.1" }
    expect(buildUpdateOfferState({ update, portable: false, progress: null, error: null })).toEqual({
      phase: "available",
      targetVersion: "0.3.1",
      releaseDate: null,
      sizeBytes: null,
      downloadedBytes: 0,
      sourceLabel: "GitHub Releases",
      errorMessage: null,
      errorDetail: null,
    })

    expect(
      buildUpdateOfferState({
        update,
        portable: false,
        progress: { received: 512, total: 2048 },
        error: null,
      }),
    ).toMatchObject({
      phase: "downloading",
      downloadedBytes: 512,
      sizeBytes: 2048,
    })

    expect(
      buildUpdateOfferState({
        update,
        portable: false,
        progress: null,
        error: { message: "Couldn't install the update.", detail: "Timed out" },
      }),
    ).toMatchObject({
      phase: "failed",
      errorMessage: "Couldn't install the update.",
      errorDetail: "Timed out",
    })

    expect(
      buildUpdateOfferState({
        update,
        portable: true,
        progress: null,
        error: null,
      }).phase,
    ).toBe("available")
  })
})

describe("parseUpdateOfferReleases", () => {
  it("parses canonical and legacy bullet formats into a single offer release", () => {
    const releases = parseUpdateOfferReleases({
      version: "0.3.1",
      notes: "### Added\n\n- **Batch Tags** - Edit tags across rows.\n\n### Fixed\n\n- **Titles**: Stop overflowing.",
    })
    expect(releases).toHaveLength(1)
    expect(releases[0].version).toBe("0.3.1")
    expect(releases[0].groups.map((group) => group.kind)).toEqual(["feature", "fix"])
    expect(releases[0].groups[0].items[0]).toEqual({
      label: "Batch Tags",
      body: "Edit tags across rows.",
    })
    expect(releases[0].groups[1].items[0]).toEqual({
      label: "Titles",
      body: "Stop overflowing.",
    })
  })

  it("returns an empty list when an update has no notes", () => {
    expect(parseUpdateOfferReleases({ version: "0.3.1", notes: "   " })).toEqual([])
    expect(parseUpdateOfferReleases({ version: "0.3.1", notes: null })).toEqual([])
  })
})

describe("fromChangelogSections with Tsundoku sections", () => {
  it("parses rolled-up 0.3.0 hyphen notes and legacy 0.2.0 dot notes cleanly", () => {
    const releases = fromChangelogSections([
      {
        version: "0.3.0",
        date: "2026-12-20",
        body: "### Added\n\n- **Torrents** - Download and seed torrents via built-in libtorrent.",
      },
      {
        version: "0.2.0",
        date: "2026-11-18",
        body: "### Added\n\n- **Posts of images**: Instagram, X, Bluesky and Pixiv.",
      },
    ])
    expect(releases.map((release) => release.version)).toEqual(["0.3.0", "0.2.0"])
    expect(releases[0].groups[0].items[0].label).toBe("Torrents")
    expect(releases[1].groups[0].items[0].label).toBe("Posts of images")
  })
})
