import { describe, expect, it } from "vitest"
import {
  CHECK_CHUNK_SIZE,
  DEFAULT_RESTYLE_STYLE,
  MIN_MEDIA_SIZE,
  STATE_TITLES,
  buildStyleCss,
  chunkUrls,
  describeWorkCount,
  hidesDownloaded,
  isSiteListed,
  isRestyleTargetTab,
  linksToMark,
  mergeStatus,
  normalizeHost,
  normalizeRestyleSettings,
  partitionRestyleTabs,
  shouldScanUrl,
  storedHiding,
  storedRestyleStyle,
  toggleListedSite,
} from "../browser-extension/restyle.js"
import "../browser-extension/restyleOverlay.js"

interface OverlayRadii {
  topLeft?: string | number
  topRight?: string | number
  bottomRight?: string | number
  bottomLeft?: string | number
}

interface OverlayLayoutResult {
  visible: boolean
  eligible: boolean
  left?: number
  top?: number
  width?: number
  height?: number
  borderRadius?: string
  compact?: boolean
  window?: Box
}

interface Box {
  left: number
  top: number
  right: number
  bottom: number
}

interface Mark {
  status: "downloaded" | "queued"
  state: "downloaded" | "partly" | "pending" | "downloading" | "needs-you"
  progress?: number | null
  taken?: number
  total?: number
}

interface OverlayManager {
  setStyle: (style: Record<string, string | boolean>) => void
  setTarget: (mediaEl: unknown, ownerEl: unknown, mark: Mark) => void
  setProgress: (ownerEl: unknown, progress: number | null) => void
  removeTarget: (mediaEl: unknown) => void
  removeOwner: (ownerEl: unknown) => void
  pruneDisconnected: () => number
  scheduleSync: () => void
  syncNow: () => void
  clear: () => void
  size: () => number
}

interface RestyleOverlayApi {
  MIN_MEDIA_SIZE: number
  OVERLAY_HOST_ATTR: string
  MEDIA_MARKER_ATTR: string
  intersectRects: (a: Record<string, number>, b: Record<string, number>) => Record<string, number>
  isEligibleMediaRect: (rect: { width: number; height: number } | null | undefined, minSize?: number) => boolean
  hasNonZeroRadius: (radii: OverlayRadii | null | undefined) => boolean
  formatBorderRadius: (radii: OverlayRadii | null | undefined) => string
  computeOverlayLayout: (args: {
    mediaRect: Record<string, number>
    mediaRadii?: OverlayRadii | null
    clipAncestors?: Array<{
      rect: Record<string, number>
      overflowX?: string
      overflowY?: string
      radii?: OverlayRadii | null
    }>
    viewport?: { width: number; height: number }
    bounds?: Box | null
    ahead?: number
    minSize?: number
  }) => OverlayLayoutResult
  buildCoverClip: (window: Box, holes: Array<Box & { radius?: number }>) => string | null
  colorAlpha: (color: string) => number
  isOpaqueBackgroundImage: (value: string) => boolean
  planLinkBadge: (args: {
    line: { left: number; right: number }
    box: { left: number; right: number }
    need: number
    inline?: boolean
    cut?: boolean
    rtl?: boolean
  }) => "link" | "block" | null
  classifyCandidateElement: (args: {
    isAnchor: boolean
    hasMediaNodes?: boolean
    eligibleMediaCount?: number
    hasPendingZeroMedia?: boolean
    textLength?: number
    ownRect?: { width: number; height: number } | null
    hasBackgroundImage?: boolean
    minSize?: number
  }) => "media" | "media-pending" | "link" | "skip"
  createOverlayManager: (args: {
    doc: unknown
    win: unknown
    minSize?: number
    style?: Record<string, string | boolean>
  }) => OverlayManager
  createVisibilityRefreshController: (args: {
    isVisible: () => boolean
    isActive: () => boolean
    runRefresh: () => Promise<void> | void
  }) => {
    requestRefresh: (revision?: number) => "inactive" | "deferred" | "queued" | "started"
    onVisibilityChange: () => "inactive" | "deferred" | "queued" | "started" | "noop"
    reset: () => void
    isDirty: () => boolean
  }
}

const overlayApi = (globalThis as unknown as { TsundokuRestyleOverlay: RestyleOverlayApi })
  .TsundokuRestyleOverlay

describe("extension restyle helpers", () => {
  it("normalizes hosts and validates restyle settings with opt-in default false", () => {
    expect(normalizeHost("https://WWW.YouTube.com/watch?v=123")).toBe("www.youtube.com")
    expect(normalizeHost("  Example.COM:8080/path. ")).toBe("example.com")
    expect(normalizeHost("")).toBe("")

    expect(normalizeRestyleSettings(undefined)).toEqual({
      enabled: false,
      style: DEFAULT_RESTYLE_STYLE,
      customCss: "",
      pausedSites: [],
      hideMode: "whitelist",
      hideSites: [],
      hideExceptSites: [],
    })

    expect(
      normalizeRestyleSettings({
        restyleEnabled: true,
        restylePreset: "outline-badge",
        restyleCustomCss: "a { opacity: 0.5; }",
        restylePausedSites: ["X.COM", "https://example.org/test", "x.com", ""],
        restyleHideSites: ["https://www.Pixiv.net/en/", 3, "www.pixiv.net"],
        restyleHideMode: "blacklist",
        restyleHideExceptSites: ["Booth.pm", "booth.pm"],
      }),
    ).toEqual({
      enabled: true,
      style: { images: "outline", imagesBadge: true, links: "tint", linksBadge: true },
      customCss: "a { opacity: 0.5; }",
      pausedSites: ["example.org", "x.com"],
      hideMode: "blacklist",
      hideSites: ["www.pixiv.net"],
      hideExceptSites: ["booth.pm"],
    })
  })

  it("carries the older single style over until images and links have choices of their own", () => {
    const styleOf = (stored: Record<string, unknown>) => normalizeRestyleSettings(stored).style
    expect(styleOf({ restylePreset: "dimmed-badge" })).toEqual(DEFAULT_RESTYLE_STYLE)
    expect(styleOf({ restylePreset: "badge-only" })).toEqual({
      images: "none",
      imagesBadge: true,
      links: "none",
      linksBadge: true,
    })
    expect(styleOf({ restylePreset: "unknown-preset" })).toEqual(DEFAULT_RESTYLE_STYLE)
    expect(styleOf({ restylePreset: "constructor" })).toEqual(DEFAULT_RESTYLE_STYLE)

    // One choice made: the others stay as the older style had them.
    expect(styleOf({ restylePreset: "outline-badge", restyleImagesBadge: false })).toEqual({
      images: "outline",
      imagesBadge: false,
      links: "tint",
      linksBadge: true,
    })
    const chosen = { images: "none", imagesBadge: true, links: "dim", linksBadge: false } as const
    expect(styleOf({ restylePreset: "outline-badge", ...storedRestyleStyle(chosen) })).toEqual(chosen)
    expect(styleOf({ restyleImages: "tint", restyleLinks: "outline" })).toEqual(DEFAULT_RESTYLE_STYLE)
  })

  it("says how many of a page's works are downloaded", () => {
    expect(describeWorkCount({ downloaded: 18, total: 42 })).toBe("18 of 42 Already Downloaded")
    expect(describeWorkCount({ downloaded: 3, total: null })).toBe("3 Already Downloaded")
    expect(describeWorkCount({ downloaded: 0, total: 0 })).toBe("No Works Found on This Page")
    expect(describeWorkCount(null)).toBe("No Works Found on This Page")
  })

  it("adds a site to a list of sites and takes it off", () => {
    const once = toggleListedSite([], "www.Reddit.com", true)
    expect(once).toEqual(["www.reddit.com"])
    expect(isSiteListed("https://www.reddit.com/r/rust", once)).toBe(true)
    expect(isSiteListed("old.reddit.com", once)).toBe(false)

    const twice = toggleListedSite(once, "x.com", true)
    expect(twice).toEqual(["www.reddit.com", "x.com"])

    expect(toggleListedSite(twice, "WWW.REDDIT.COM", false)).toEqual(["x.com"])
  })

  it("hides downloaded works only on the whitelist's sites, or everywhere but on the blacklist's", () => {
    const lists = { restyleHideSites: ["pixiv.net"], restyleHideExceptSites: ["x.com"] }
    const whitelist = normalizeRestyleSettings(lists)
    const blacklist = normalizeRestyleSettings({ ...lists, restyleHideMode: "blacklist" })
    const on = (settings: typeof whitelist) => ["pixiv.net", "x.com", "booth.pm", ""].map((host) => hidesDownloaded(settings, host))
    expect(on(whitelist)).toEqual([true, false, false, false])
    expect(on(blacklist)).toEqual([true, false, true, false])

    // A frame from elsewhere shows everything too on a page the blacklist leaves alone.
    expect(hidesDownloaded(blacklist, "embed.example", "https://x.com/home")).toBe(false)
    expect(hidesDownloaded(blacklist, "embed.example", "https://booth.pm/")).toBe(true)
  })

  it("changes only the list in use when a site's works are hidden or shown", () => {
    const lists = { restyleHideSites: ["pixiv.net"], restyleHideExceptSites: ["x.com"] }
    const whitelist = normalizeRestyleSettings(lists)
    const blacklist = normalizeRestyleSettings({ ...lists, restyleHideMode: "blacklist" })
    expect(storedHiding(whitelist, "booth.pm", true)).toEqual({ restyleHideSites: ["booth.pm", "pixiv.net"] })
    expect(storedHiding(whitelist, "pixiv.net", false)).toEqual({ restyleHideSites: [] })
    expect(storedHiding(blacklist, "booth.pm", false)).toEqual({ restyleHideExceptSites: ["booth.pm", "x.com"] })
    expect(storedHiding(blacklist, "x.com", true)).toEqual({ restyleHideExceptSites: [] })
  })

  it("marks a download's own links and its page, but not a site's front page", () => {
    const own = { url: "https://cdn.example.com/a.zip?sig=x", firstUrl: "https://example.com/get/1" }
    const links = [own.url, own.firstUrl]
    expect(linksToMark({ ...own, page: "https://example.com/mods/1" })).toEqual([...links, "https://example.com/mods/1"])
    for (const page of ["https://example.com", "https://example.com/", "http://www.example.com/#top", null, undefined]) {
      expect(linksToMark({ ...own, page })).toEqual(links)
    }
    expect(linksToMark({ url: own.url, page: "https://example.com/?p=5" })).toEqual([own.url, "https://example.com/?p=5"])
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
    expect(Object.keys(STATE_TITLES)).toEqual(["downloaded", "pending", "downloading", "needs-you"])
  })

  it("styles the page only with dimming and tints, never anything that moves it", () => {
    expect(MIN_MEDIA_SIZE).toBe(48)
    const none = { images: "none", imagesBadge: true, links: "none", linksBadge: true } as const
    expect(buildStyleCss(none)).toBe("")
    expect(buildStyleCss({ ...none, images: "outline" })).toBe("")

    const dimmed = buildStyleCss(DEFAULT_RESTYLE_STYLE)
    const tinted = buildStyleCss({ ...none, links: "tint" })
    for (const css of [dimmed, tinted]) {
      expect(css).not.toMatch(/position|display|margin|padding|outline|::after/)
    }

    expect(dimmed).toContain('[data-tsundoku-media="1"]')
    expect(dimmed).toContain("opacity: 0.48 !important")
    expect(dimmed).toContain("opacity: 0.65 !important")
    expect(dimmed).toContain(":is(:hover, :focus-visible)")
    expect(dimmed).toContain("prefers-reduced-motion: reduce")

    expect(tinted).toContain("color-mix(in srgb, #15803d 13%, transparent)")
    expect(tinted).toContain("color-mix(in srgb, #165e83 13%, transparent)")
    expect(tinted).not.toContain("opacity")

    const onlyImages = buildStyleCss({ ...none, images: "dim" })
    expect(onlyImages).toContain("opacity: 0.48")
    expect(onlyImages).not.toContain("opacity: 0.65")
  })
})

describe("extension restyle overlay geometry and lifecycle", () => {
  it("enforces the 48px minimum rendered size threshold", () => {
    expect(overlayApi.MIN_MEDIA_SIZE).toBe(48)
    expect(overlayApi.isEligibleMediaRect({ width: 48, height: 48 })).toBe(true)
    expect(overlayApi.isEligibleMediaRect({ width: 120, height: 48 })).toBe(true)
    expect(overlayApi.isEligibleMediaRect({ width: 47.9, height: 48 })).toBe(false)
    expect(overlayApi.isEligibleMediaRect({ width: 48, height: 47 })).toBe(false)
    expect(overlayApi.isEligibleMediaRect({ width: 32, height: 32 })).toBe(false)
    expect(overlayApi.isEligibleMediaRect({ width: 0, height: 0 })).toBe(false)
    expect(overlayApi.isEligibleMediaRect({ width: Number.NaN, height: 100 })).toBe(false)
  })

  it("classifies media cards, avatars, favicons, pending lazy images, and background cards", () => {
    expect(
      overlayApi.classifyCandidateElement({
        isAnchor: true,
        hasMediaNodes: true,
        eligibleMediaCount: 1,
        textLength: 18,
      }),
    ).toBe("media")

    expect(
      overlayApi.classifyCandidateElement({
        isAnchor: true,
        hasMediaNodes: true,
        eligibleMediaCount: 0,
        hasPendingZeroMedia: false,
        textLength: 0,
      }),
    ).toBe("skip")

    expect(
      overlayApi.classifyCandidateElement({
        isAnchor: true,
        hasMediaNodes: true,
        eligibleMediaCount: 0,
        hasPendingZeroMedia: false,
        textLength: 14,
      }),
    ).toBe("link")

    expect(
      overlayApi.classifyCandidateElement({
        isAnchor: true,
        hasMediaNodes: true,
        eligibleMediaCount: 0,
        hasPendingZeroMedia: true,
        textLength: 0,
      }),
    ).toBe("media-pending")

    // Its picture is still loading and it already has a page count.
    expect(
      overlayApi.classifyCandidateElement({
        isAnchor: true,
        hasMediaNodes: true,
        eligibleMediaCount: 0,
        hasPendingZeroMedia: true,
        textLength: 2,
      }),
    ).toBe("media-pending")

    expect(
      overlayApi.classifyCandidateElement({
        isAnchor: true,
        hasMediaNodes: false,
        eligibleMediaCount: 0,
        textLength: 0,
        ownRect: { width: 24, height: 24 },
        hasBackgroundImage: false,
      }),
    ).toBe("skip")

    expect(
      overlayApi.classifyCandidateElement({
        isAnchor: true,
        hasMediaNodes: false,
        eligibleMediaCount: 0,
        textLength: 0,
        ownRect: { width: 240, height: 135 },
        hasBackgroundImage: true,
      }),
    ).toBe("media")

    expect(
      overlayApi.classifyCandidateElement({
        isAnchor: false,
        hasMediaNodes: true,
        eligibleMediaCount: 1,
      }),
    ).toBe("media")
    expect(
      overlayApi.classifyCandidateElement({
        isAnchor: false,
        hasMediaNodes: true,
        eligibleMediaCount: 0,
        hasPendingZeroMedia: true,
      }),
    ).toBe("media-pending")
    expect(
      overlayApi.classifyCandidateElement({
        isAnchor: false,
        hasMediaNodes: true,
        eligibleMediaCount: 0,
        hasPendingZeroMedia: false,
      }),
    ).toBe("skip")
  })

  it("computes tight wrapper radius inheritance, scroll clipping, page edges, and compact sizing", () => {
    const youtubeCard = overlayApi.computeOverlayLayout({
      mediaRect: { left: 40, top: 100, width: 320, height: 180 },
      mediaRadii: { topLeft: "0px", topRight: "0px", bottomRight: "0px", bottomLeft: "0px" },
      clipAncestors: [
        {
          rect: { left: 40, top: 100, width: 320, height: 180 },
          overflowX: "hidden",
          overflowY: "hidden",
          radii: { topLeft: "12px", topRight: "12px", bottomRight: "12px", bottomLeft: "12px" },
        },
      ],
      viewport: { width: 1280, height: 720 },
    })
    expect(youtubeCard).toEqual({
      visible: true,
      eligible: true,
      left: 40,
      top: 100,
      width: 320,
      height: 180,
      borderRadius: "12px 12px 12px 12px",
      compact: false,
      window: { left: 40, top: 100, right: 360, bottom: 280 },
    })

    const xSplitCorner = overlayApi.computeOverlayLayout({
      mediaRect: { left: 20, top: 20, width: 200, height: 220 },
      clipAncestors: [
        {
          rect: { left: 20, top: 20, width: 200, height: 220 },
          overflowX: "hidden",
          overflowY: "hidden",
          radii: { topLeft: "16px", topRight: "0px", bottomRight: "0px", bottomLeft: "16px" },
        },
      ],
      viewport: { width: 1280, height: 720 },
    })
    expect(xSplitCorner.borderRadius).toBe("16px 0px 0px 16px")

    const hoverZoomed = overlayApi.computeOverlayLayout({
      mediaRect: { left: 14, top: 16, width: 312, height: 312 },
      clipAncestors: [
        {
          rect: { left: 20, top: 22, width: 300, height: 300 },
          overflowX: "hidden",
          overflowY: "hidden",
          radii: { topLeft: "8px", topRight: "8px", bottomRight: "8px", bottomLeft: "8px" },
        },
      ],
      viewport: { width: 1280, height: 720 },
    })
    expect(hoverZoomed.left).toBe(20)
    expect(hoverZoomed.top).toBe(22)
    expect(hoverZoomed.width).toBe(300)
    expect(hoverZoomed.height).toBe(300)
    expect(hoverZoomed.borderRadius).toBe("8px 8px 8px 8px")

    const croppedAvatar = overlayApi.computeOverlayLayout({
      mediaRect: { left: 0, top: 0, width: 64, height: 64 },
      clipAncestors: [
        {
          rect: { left: 16, top: 16, width: 32, height: 32 },
          overflowX: "hidden",
          overflowY: "hidden",
          radii: { topLeft: "9999px", topRight: "9999px", bottomRight: "9999px", bottomLeft: "9999px" },
        },
      ],
      viewport: { width: 1280, height: 720 },
    })
    expect(croppedAvatar).toEqual({ visible: false, eligible: false })

    const scrolledPartially = overlayApi.computeOverlayLayout({
      mediaRect: { left: 100, top: 30, width: 200, height: 200 },
      clipAncestors: [
        {
          rect: { left: 0, top: 80, width: 600, height: 500 },
          overflowX: "hidden",
          overflowY: "auto",
        },
      ],
      viewport: { width: 1280, height: 720 },
    })
    expect(scrolledPartially.visible).toBe(true)
    expect(scrolledPartially.window).toEqual({ left: 100, top: 80, right: 300, bottom: 230 })

    const scrolledOut = overlayApi.computeOverlayLayout({
      mediaRect: { left: 100, top: -250, width: 200, height: 200 },
      viewport: { width: 1280, height: 720 },
    })
    expect(scrolledOut).toEqual({ visible: false, eligible: true })

    // Just past the window's edge, it's drawn ahead of a scroll.
    const ahead = overlayApi.computeOverlayLayout({
      mediaRect: { left: 100, top: -250, width: 200, height: 200 },
      viewport: { width: 1280, height: 720 },
      ahead: 100,
    })
    expect(ahead.window).toEqual({ left: 100, top: -250, right: 300, bottom: -50 })

    // Never past the page's own edge, where it would add a scroll bar.
    const atEdge = overlayApi.computeOverlayLayout({
      mediaRect: { left: 1200, top: 40, width: 200, height: 200 },
      viewport: { width: 1280, height: 720 },
      bounds: { left: 0, top: 0, right: 1280, bottom: 3000 },
    })
    expect(atEdge.width).toBe(200)
    expect(atEdge.window).toEqual({ left: 1200, top: 40, right: 1280, bottom: 240 })

    const compactTile = overlayApi.computeOverlayLayout({
      mediaRect: { left: 10, top: 10, width: 64, height: 64 },
      viewport: { width: 1280, height: 720 },
    })
    expect(compactTile.visible).toBe(true)
    expect(compactTile.compact).toBe(true)
  })

  it("cuts what covers a mark out of it", () => {
    const mark = { left: 100, top: 100, right: 300, bottom: 300 }
    expect(overlayApi.buildCoverClip(mark, [])).toBeNull()
    expect(overlayApi.buildCoverClip(mark, [{ left: 300, top: 100, right: 400, bottom: 300 }])).toBeNull()
    expect(overlayApi.buildCoverClip(mark, [{ left: 0, top: 0, right: 900, bottom: 900 }])).toBe("hidden")

    // One popup keeps its rounded corners.
    expect(overlayApi.buildCoverClip(mark, [{ left: 200, top: 200, right: 400, bottom: 400, radius: 10 }])).toBe(
      'path(evenodd, "M0 0H200V200H0ZM100 110V290A10 10 0 0 0 110 300H290A10 10 0 0 0 300 290V110A10 10 0 0 0 290 100H110A10 10 0 0 0 100 110Z")',
    )

    // Where two overlap, the mark doesn't come back.
    expect(
      overlayApi.buildCoverClip(mark, [
        { left: 100, top: 100, right: 300, bottom: 200 },
        { left: 100, top: 150, right: 200, bottom: 300 },
      ]),
    ).toBe('path("M100 100V200H200V100Z")')
    expect(
      overlayApi.buildCoverClip(mark, [
        { left: 100, top: 100, right: 300, bottom: 220 },
        { left: 100, top: 180, right: 300, bottom: 300 },
      ]),
    ).toBe("hidden")
  })

  it("tells what hides the page behind it from what lets it through", () => {
    expect(overlayApi.colorAlpha("rgb(255, 255, 255)")).toBe(1)
    expect(overlayApi.colorAlpha("rgba(0, 0, 0, 0)")).toBe(0)
    expect(overlayApi.colorAlpha("rgba(0, 0, 0, 0.6)")).toBe(0.6)
    expect(overlayApi.colorAlpha("oklch(0.5 0.1 200 / 40%)")).toBe(0.4)
    expect(overlayApi.colorAlpha("transparent")).toBe(0)

    expect(overlayApi.isOpaqueBackgroundImage("none")).toBe(false)
    expect(overlayApi.isOpaqueBackgroundImage('url("a.png")')).toBe(true)
    expect(overlayApi.isOpaqueBackgroundImage("linear-gradient(rgb(0, 0, 0), rgb(9, 9, 9))")).toBe(true)
    expect(overlayApi.isOpaqueBackgroundImage("linear-gradient(rgba(0, 0, 0, 0), rgb(9, 9, 9))")).toBe(false)
  })

  it("leaves room for a text link's badge only where there is none", () => {
    const box = { left: 0, right: 200 }
    const need = 22
    // A title with room after it.
    expect(overlayApi.planLinkBadge({ line: { left: 0, right: 120 }, box, need })).toBeNull()
    // One that fills its line.
    expect(overlayApi.planLinkBadge({ line: { left: 0, right: 190 }, box, need })).toBe("block")
    // Words follow it.
    expect(overlayApi.planLinkBadge({ line: { left: 0, right: 120 }, box, need, inline: true })).toBe("link")
    // The site cuts it with an ellipsis.
    expect(overlayApi.planLinkBadge({ line: { left: 0, right: 200 }, box, need, inline: true, cut: true })).toBe("block")
    // Right to left, its end is on the left.
    expect(overlayApi.planLinkBadge({ line: { left: 80, right: 200 }, box, need, rtl: true })).toBeNull()
    expect(overlayApi.planLinkBadge({ line: { left: 10, right: 200 }, box, need, rtl: true })).toBe("block")
  })

  it("manages Shadow DOM host lifecycle, IntersectionObserver, style switches, and cleanup", () => {
    interface MockEl {
      tagName: string
      className: string
      isConnected: boolean
      attrs: Map<string, string>
      style: Record<string, string>
      children: MockEl[]
      parentNode: MockEl | null
      parentElement: MockEl | null
      textContent: string
      shadowChildren: MockEl[]
      setAttribute: (k: string, v: string) => void
      getAttribute: (k: string) => string | null
      removeAttribute: (k: string) => void
      append: (...nodes: MockEl[]) => void
      replaceChildren: (...nodes: MockEl[]) => void
      remove: () => void
      attachShadow: () => { append: (...nodes: MockEl[]) => void }
      getBoundingClientRect: () => Record<string, number>
      contains: (other: unknown) => boolean
    }

    const createMockEl = (tagName: string, rect = { left: 10, top: 20, width: 200, height: 120 }): MockEl => {
      const attrs = new Map<string, string>()
      const el: MockEl = {
        tagName,
        className: "",
        isConnected: true,
        attrs,
        style: {},
        children: [],
        parentNode: null,
        parentElement: null,
        textContent: "",
        shadowChildren: [],
        setAttribute(k, v) {
          attrs.set(k, String(v))
        },
        getAttribute(k) {
          return attrs.get(k) ?? null
        },
        removeAttribute(k) {
          attrs.delete(k)
        },
        append(...nodes) {
          for (const node of nodes) {
            node.parentNode = el
            node.isConnected = el.isConnected
            el.children.push(node)
          }
        },
        replaceChildren(...nodes) {
          el.children = []
          el.append(...nodes)
        },
        remove() {
          if (el.parentNode) {
            el.parentNode.children = el.parentNode.children.filter((c) => c !== el)
            el.parentNode = null
          }
          el.isConnected = false
        },
        attachShadow() {
          return {
            append(...nodes: MockEl[]) {
              el.shadowChildren.push(...nodes)
            },
          }
        },
        getBoundingClientRect() {
          return { ...rect, right: rect.left + rect.width, bottom: rect.top + rect.height }
        },
        contains(other) {
          return other === el
        },
      }
      return el
    }

    type IoHandler = (entries: Array<{ target: unknown; isIntersecting: boolean }>) => void
    let ioCallback: IoHandler | undefined
    const registerIoCallback = (cb: IoHandler) => {
      ioCallback = cb
    }
    let ioDisconnected = false
    let roDisconnected = false
    const origIO = globalThis.IntersectionObserver
    const origRO = globalThis.ResizeObserver

    globalThis.IntersectionObserver = class {
      constructor(cb: IoHandler) {
        registerIoCallback(cb)
        ioDisconnected = false
      }
      observe() {}
      unobserve() {}
      disconnect() {
        ioDisconnected = true
      }
    } as unknown as typeof IntersectionObserver

    globalThis.ResizeObserver = class {
      constructor() {
        roDisconnected = false
      }
      observe() {}
      unobserve() {}
      disconnect() {
        roDisconnected = true
      }
    } as unknown as typeof ResizeObserver

    try {
      const rootEl = createMockEl("HTML")
      const docListeners = new Map<string, Set<() => void>>()
      const winListeners = new Map<string, Set<() => void>>()
      const doc = {
        documentElement: rootEl,
        body: rootEl,
        fullscreenElement: null,
        createElement: (tag: string) =>
          createMockEl(tag.toUpperCase(), tag === "div" ? { left: 0, top: 0, width: 0, height: 0 } : undefined),
        createElementNS: (_namespace: string, tag: string) => createMockEl(tag),
        addEventListener: (name: string, fn: () => void) => {
          const set = docListeners.get(name) ?? new Set()
          set.add(fn)
          docListeners.set(name, set)
        },
        removeEventListener: (name: string, fn: () => void) => {
          docListeners.get(name)?.delete(fn)
        },
      }
      const win = {
        innerWidth: 1280,
        innerHeight: 720,
        getComputedStyle: () => ({
          borderTopLeftRadius: "10px",
          borderTopRightRadius: "10px",
          borderBottomRightRadius: "10px",
          borderBottomLeftRadius: "10px",
          overflowX: "visible",
          overflowY: "visible",
          position: "static",
        }),
        addEventListener: (name: string, fn: () => void) => {
          const set = winListeners.get(name) ?? new Set()
          set.add(fn)
          winListeners.set(name, set)
        },
        removeEventListener: (name: string, fn: () => void) => {
          winListeners.get(name)?.delete(fn)
        },
        requestAnimationFrame: (cb: () => void) => {
          cb()
          return 1
        },
        cancelAnimationFrame: () => {},
      }

      const manager = overlayApi.createOverlayManager({
        doc,
        win,
        style: { images: "dim", imagesBadge: true, links: "dim", linksBadge: true },
      })
      const owner = createMockEl("A")
      const img = createMockEl("IMG", { left: 24, top: 36, width: 240, height: 140 })

      manager.setTarget(img, owner, { status: "downloaded", state: "downloaded" })
      expect(manager.size()).toBe(1)
      expect(img.getAttribute(overlayApi.MEDIA_MARKER_ATTR)).toBe("1")
      expect(rootEl.children.length).toBe(1)
      const host = rootEl.children[0]
      expect(host.getAttribute(overlayApi.OVERLAY_HOST_ATTR)).toBe("1")
      const layer = host.shadowChildren[1]
      const itemEl = layer.children[0]
      expect(itemEl.getAttribute("data-visible")).toBe("1")
      expect(itemEl.getAttribute("data-status")).toBe("downloaded")
      expect(itemEl.getAttribute("data-highlight")).toBe("dim")
      expect(itemEl.getAttribute("data-badge")).toBe("1")
      expect(itemEl.style.left).toBe("24px")
      expect(itemEl.style.top).toBe("36px")
      expect(itemEl.children[0].style.borderRadius).toBe("10px 10px 10px 10px")

      manager.setStyle({ images: "outline", imagesBadge: false })
      manager.syncNow()
      expect(itemEl.getAttribute("data-highlight")).toBe("outline")
      expect(itemEl.getAttribute("data-badge")).toBe("0")

      const notifyIo = (items: Array<{ target: unknown; isIntersecting: boolean }>) => {
        if (!ioCallback) throw new Error("IntersectionObserver callback was not registered")
        ioCallback(items)
      }

      notifyIo([{ target: img, isIntersecting: false }])
      expect(itemEl.getAttribute("data-visible")).toBeNull()
      manager.syncNow()
      expect(rootEl.children.length).toBe(0)

      notifyIo([{ target: img, isIntersecting: true }])
      manager.syncNow()
      expect(rootEl.children.length).toBe(1)
      const reattachedItem = rootEl.children[0].shadowChildren[1].children[0]
      expect(reattachedItem.getAttribute("data-visible")).toBe("1")

      img.isConnected = false
      expect(manager.pruneDisconnected()).toBe(1)
      expect(manager.size()).toBe(0)
      expect(rootEl.children.length).toBe(0)
      expect(winListeners.get("scroll")?.size ?? 0).toBe(0)

      img.isConnected = true
      manager.setTarget(img, owner, { status: "queued", state: "downloading", progress: 0.5 })
      expect(manager.size()).toBe(1)
      manager.syncNow()
      const downloading = rootEl.children[0].shadowChildren[1].children[0]
      expect(downloading.getAttribute("data-tone")).toBe("queued")
      const badge = downloading.children[0].children[0]
      const ring = badge.children[0].children[1]
      expect(ring.getAttribute("stroke-dasharray")).toBe("31.42 62.83")
      manager.setProgress(owner, 1)
      expect(ring.getAttribute("stroke-dasharray")).toBe("62.83 62.83")
      expect(badge.getAttribute("data-turns")).toBe("0")
      manager.setProgress(owner, null)
      expect(badge.getAttribute("data-turns")).toBe("1")

      manager.setTarget(img, owner, { status: "queued", state: "needs-you" })
      manager.syncNow()
      expect(downloading.getAttribute("data-tone")).toBe("attention")
      expect(badge.getAttribute("data-turns")).toBe("0")

      manager.setTarget(img, owner, { status: "downloaded", state: "partly", taken: 3, total: 12 })
      manager.syncNow()
      expect(downloading.getAttribute("data-tone")).toBe("attention")
      expect(badge.children[0].textContent).toBe("3 / 12")
      expect(badge.getAttribute("data-words")).toBe("1")
      manager.clear()
      expect(manager.size()).toBe(0)
      expect(img.getAttribute(overlayApi.MEDIA_MARKER_ATTR)).toBeNull()
      expect(ioDisconnected).toBe(true)
      expect(roDisconnected).toBe(true)
      expect(rootEl.children.length).toBe(0)
      expect(docListeners.get("fullscreenchange")?.size ?? 0).toBe(0)
    } finally {
      globalThis.IntersectionObserver = origIO
      globalThis.ResizeObserver = origRO
    }
  })

  it("filters and partitions active vs hidden restyle tabs cleanly", () => {
    const tabs = [
      { id: 1, url: "https://example.com/a", active: true, incognito: false },
      { id: 2, url: "https://example.com/b", active: false, incognito: false },
      { id: 3, url: "https://paused.example/c", active: true, incognito: false },
      { id: 4, url: "https://example.com/d", active: true, incognito: true },
      { id: 5, url: "about:debugging", active: true, incognito: false },
      { id: 6, url: "http://other.test/e", active: false, incognito: false },
    ]
    const disabled = { enabled: false, pausedSites: ["paused.example"] }
    expect(isRestyleTargetTab(tabs[0], disabled)).toBe(false)
    expect(partitionRestyleTabs(tabs, disabled)).toEqual({ activeTabIds: [], hiddenTabIds: [] })

    const activeSettings = { enabled: true, pausedSites: ["paused.example"] }
    expect(isRestyleTargetTab(tabs[0], activeSettings)).toBe(true)
    expect(isRestyleTargetTab(tabs[2], activeSettings)).toBe(false)
    expect(isRestyleTargetTab(tabs[3], activeSettings)).toBe(false)
    expect(isRestyleTargetTab(tabs[4], activeSettings)).toBe(false)
    expect(partitionRestyleTabs(tabs, activeSettings)).toEqual({
      activeTabIds: [1],
      hiddenTabIds: [2, 6],
    })
  })

  it("defers refreshes while hidden, flushes on visibility change, and coalesces mid-flight invalidations", async () => {
    let visible = false
    let active = true
    let runs = 0
    let releaseFirst: (() => void) | null = null
    const runRefresh = () => {
      runs += 1
      if (runs === 1) {
        return new Promise<void>((resolve) => {
          releaseFirst = resolve
        })
      }
      return undefined
    }
    const controller = overlayApi.createVisibilityRefreshController({
      isVisible: () => visible,
      isActive: () => active,
      runRefresh,
    })

    // Hidden tab defers cleanly without running refresh yet.
    expect(controller.requestRefresh(1)).toBe("deferred")
    expect(controller.isDirty()).toBe(true)
    expect(runs).toBe(0)

    // Becoming visible immediately starts the deferred refresh.
    visible = true
    expect(controller.onVisibilityChange()).toBe("started")
    expect(runs).toBe(1)
    expect(controller.isDirty()).toBe(false)

    // Bursts arriving mid-flight coalesce into one follow-up pass.
    expect(controller.requestRefresh(2)).toBe("queued")
    expect(controller.requestRefresh(3)).toBe("queued")
    expect(releaseFirst).not.toBeNull()
    releaseFirst!()
    await Promise.resolve()
    await Promise.resolve()
    expect(runs).toBe(2)

    // Reset and inactive states cleanly clear dirty tracking.
    visible = false
    expect(controller.requestRefresh(4)).toBe("deferred")
    controller.reset()
    expect(controller.isDirty()).toBe(false)
    active = false
    expect(controller.requestRefresh(5)).toBe("inactive")
  })
})
