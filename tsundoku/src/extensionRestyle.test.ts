import { describe, expect, it } from "vitest"
import {
  CHECK_CHUNK_SIZE,
  DEFAULT_RESTYLE_PRESET,
  RESTYLE_PRESETS,
  STATUS_TITLES,
  buildPresetCss,
  chunkUrls,
  isHostPaused,
  mergeStatus,
  normalizeHost,
  normalizeRestyleSettings,
  shouldScanUrl,
  togglePausedSite,
} from "../browser-extension/restyle.js"

describe("extension restyle helpers", () => {
  it("normalizes hosts and validates restyle settings with opt-in default false", () => {
    expect(normalizeHost("https://WWW.YouTube.com/watch?v=123")).toBe("www.youtube.com")
    expect(normalizeHost("  Example.COM:8080/path. ")).toBe("example.com")
    expect(normalizeHost("")).toBe("")

    expect(normalizeRestyleSettings(undefined)).toEqual({
      enabled: false,
      preset: DEFAULT_RESTYLE_PRESET,
      customCss: "",
      pausedSites: [],
    })

    expect(
      normalizeRestyleSettings({
        restyleEnabled: true,
        restylePreset: "outline-badge",
        restyleCustomCss: "a { opacity: 0.5; }",
        restylePausedSites: ["X.COM", "https://example.org/test", "x.com", ""],
      }),
    ).toEqual({
      enabled: true,
      preset: "outline-badge",
      customCss: "a { opacity: 0.5; }",
      pausedSites: ["example.org", "x.com"],
    })

    expect(normalizeRestyleSettings({ restylePreset: "unknown-preset" }).preset).toBe(
      DEFAULT_RESTYLE_PRESET,
    )
  })

  it("manages per-site pause toggles accurately", () => {
    const once = togglePausedSite([], "www.Reddit.com", true)
    expect(once).toEqual(["www.reddit.com"])
    expect(isHostPaused("https://www.reddit.com/r/rust", once)).toBe(true)
    expect(isHostPaused("old.reddit.com", once)).toBe(false)

    const twice = togglePausedSite(once, "x.com", true)
    expect(twice).toEqual(["www.reddit.com", "x.com"])

    expect(togglePausedSite(twice, "WWW.REDDIT.COM", false)).toEqual(["x.com"])
  })

  it("filters scannable URLs, chunks batches, and enforces downloaded > queued precedence", () => {
    expect(shouldScanUrl("https://example.com/a")).toBe(true)
    expect(shouldScanUrl("http://example.com/b")).toBe(true)
    expect(shouldScanUrl("magnet:?xt=urn:btih:0123456789abcdef")).toBe(true)
    expect(shouldScanUrl("javascript:void(0)")).toBe(false)
    expect(shouldScanUrl("data:image/png;base64,abc")).toBe(false)
    expect(shouldScanUrl("#section")).toBe(false)

    const many = Array.from({ length: CHECK_CHUNK_SIZE + 5 }, (_, i) => `https://example.com/${i}`)
    const chunks = chunkUrls(["javascript:void(0)", ...many, "https://example.com/0"])
    expect(chunks.length).toBe(2)
    expect(chunks[0]?.length).toBe(CHECK_CHUNK_SIZE)
    expect(chunks[1]?.length).toBe(5)

    expect(mergeStatus(null, "queued")).toBe("queued")
    expect(mergeStatus("queued", "downloaded")).toBe("downloaded")
    expect(mergeStatus("downloaded", "queued")).toBe("downloaded")
    expect(STATUS_TITLES).toEqual({
      downloaded: "Downloaded in Tsundoku",
      queued: "In Tsundoku",
    })
  })

  it("generates distinct CSS for all three presets without changing non-static layout rules globally", () => {
    expect(RESTYLE_PRESETS).toEqual(["dimmed-badge", "outline-badge", "badge-only"])

    const dimmed = buildPresetCss("dimmed-badge")
    const outline = buildPresetCss("outline-badge")
    const badgeOnly = buildPresetCss("badge-only")

    expect(dimmed).toContain('[data-tsundoku-pos="1"]')
    expect(dimmed).toContain("opacity: 0.48 !important")
    expect(dimmed).toContain(":is(:hover, :focus-visible)")

    expect(outline).toContain("outline: 2.5px solid #15803d")
    expect(outline).toContain("outline: 2.5px solid #165e83")
    expect(outline).not.toContain("opacity: 0.48")

    expect(badgeOnly).toContain('[data-tsundoku-status="downloaded"]::after')
    expect(badgeOnly).toContain('[data-tsundoku-status="queued"]::after')
    expect(badgeOnly).not.toContain("opacity: 0.48")
  })
})
