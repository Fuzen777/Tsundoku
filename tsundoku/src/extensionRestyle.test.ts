import { describe, expect, it } from "vitest"
import {
  CHECK_CHUNK_SIZE,
  DEFAULT_RESTYLE_PRESET,
  MIN_MEDIA_SIZE,
  RESTYLE_PRESETS,
  STATUS_TITLES,
  buildPresetCss,
  chunkUrls,
  isHostPaused,
  isRestyleTargetTab,
  mergeStatus,
  normalizeHost,
  normalizeRestyleSettings,
  partitionRestyleTabs,
  shouldScanUrl,
  togglePausedSite,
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
  clipPath?: string | null
}

interface OverlayManager {
  setPreset: (preset: string) => void
  setTarget: (mediaEl: unknown, ownerEl: unknown, status: "downloaded" | "queued") => void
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
    minSize?: number
    blocker?: { kind: "full" } | { kind: "top"; bottom: number } | null
  }) => OverlayLayoutResult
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
    preset?: string
  }) => OverlayManager
  diffCanonicalStatuses: (
    trackedUrls: Iterable<string>,
    previousCache: Map<string, "downloaded" | "queued" | null>,
    incomingStatuses: Record<string, unknown>,
  ) => {
    toStamp: Array<{ url: string; status: "downloaded" | "queued" }>
    toUnmark: string[]
    unchanged: string[]
  }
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

  it("generates non-invasive CSS for all three presets without touching host layout rules", () => {
    expect(MIN_MEDIA_SIZE).toBe(48)
    expect(RESTYLE_PRESETS).toEqual(["dimmed-badge", "outline-badge", "badge-only"])

    const dimmed = buildPresetCss("dimmed-badge")
    const outline = buildPresetCss("outline-badge")
    const badgeOnly = buildPresetCss("badge-only")

    for (const css of [dimmed, outline, badgeOnly]) {
      expect(css).not.toContain("data-tsundoku-pos")
      expect(css).not.toContain("data-tsundoku-inline-media")
      expect(css).not.toContain("position: relative")
      expect(css).not.toContain("display: inline-block")
      expect(css).not.toContain('a[data-tsundoku-kind="media"][data-tsundoku-status]::after')
      expect(css).not.toContain('area[data-tsundoku-kind="media"][data-tsundoku-status]::after')
      expect(css).not.toContain("outline:")
      expect(css).toContain('a[data-tsundoku-kind="link"][data-tsundoku-status="downloaded"]::after')
      expect(css).toContain('a[data-tsundoku-kind="link"][data-tsundoku-status="queued"]::after')
    }

    expect(dimmed).toContain('[data-tsundoku-media="1"]')
    expect(dimmed).toContain("opacity: 0.48 !important")
    expect(dimmed).toContain("opacity: 1 !important")
    expect(dimmed).toContain(":is(:hover, :focus-visible)")
    expect(dimmed).toContain("prefers-reduced-motion: reduce")

    expect(outline).toContain("color-mix(in srgb, #15803d 13%, transparent)")
    expect(outline).toContain("color-mix(in srgb, #165e83 13%, transparent)")
    expect(outline).not.toContain("opacity: 0.48")

    expect(badgeOnly).not.toContain("opacity: 0.48")
    expect(badgeOnly).not.toContain("color-mix")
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

  it("computes tight wrapper radius inheritance, scroll clipping, blockers, and compact sizing", () => {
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
      clipPath: null,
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
    expect(scrolledPartially.clipPath).toBe("inset(50px 0px 0px 0px)")

    const scrolledOut = overlayApi.computeOverlayLayout({
      mediaRect: { left: 100, top: -250, width: 200, height: 200 },
      viewport: { width: 1280, height: 720 },
    })
    expect(scrolledOut).toEqual({ visible: false, eligible: true })

    const stickyBlocked = overlayApi.computeOverlayLayout({
      mediaRect: { left: 100, top: 40, width: 200, height: 200 },
      viewport: { width: 1280, height: 720 },
      blocker: { kind: "top", bottom: 72 },
    })
    expect(stickyBlocked.clipPath).toBe("inset(32px 0px 0px 0px)")

    const modalBlocked = overlayApi.computeOverlayLayout({
      mediaRect: { left: 100, top: 100, width: 200, height: 200 },
      viewport: { width: 1280, height: 720 },
      blocker: { kind: "full" },
    })
    expect(modalBlocked).toEqual({ visible: false, eligible: true })

    const compactTile = overlayApi.computeOverlayLayout({
      mediaRect: { left: 10, top: 10, width: 64, height: 64 },
      viewport: { width: 1280, height: 720 },
    })
    expect(compactTile.visible).toBe(true)
    expect(compactTile.compact).toBe(true)
  })

  it("manages Shadow DOM host lifecycle, IntersectionObserver, preset switches, and cleanup", () => {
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
        createElement: (tag: string) => createMockEl(tag.toUpperCase()),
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

      const manager = overlayApi.createOverlayManager({ doc, win, preset: "dimmed-badge" })
      const owner = createMockEl("A")
      const img = createMockEl("IMG", { left: 24, top: 36, width: 240, height: 140 })

      manager.setTarget(img, owner, "downloaded")
      expect(manager.size()).toBe(1)
      expect(img.getAttribute(overlayApi.MEDIA_MARKER_ATTR)).toBe("1")
      expect(rootEl.children.length).toBe(1)
      const host = rootEl.children[0]
      expect(host.getAttribute(overlayApi.OVERLAY_HOST_ATTR)).toBe("1")
      const layer = host.shadowChildren[1]
      const itemEl = layer.children[0]
      expect(itemEl.getAttribute("data-visible")).toBe("1")
      expect(itemEl.getAttribute("data-status")).toBe("downloaded")
      expect(itemEl.getAttribute("data-preset")).toBe("dimmed-badge")
      expect(itemEl.style.left).toBe("24px")
      expect(itemEl.style.top).toBe("36px")
      expect(itemEl.style.borderRadius).toBe("10px 10px 10px 10px")

      manager.setPreset("outline-badge")
      expect(itemEl.getAttribute("data-preset")).toBe("outline-badge")

      const notifyIo = (items: Array<{ target: unknown; isIntersecting: boolean }>) => {
        if (!ioCallback) throw new Error("IntersectionObserver callback was not registered")
        ioCallback(items)
      }

      notifyIo([{ target: img, isIntersecting: false }])
      expect(itemEl.getAttribute("data-visible")).toBeNull()
      expect(rootEl.children.length).toBe(0)

      notifyIo([{ target: img, isIntersecting: true }])
      expect(rootEl.children.length).toBe(1)
      const reattachedItem = rootEl.children[0].shadowChildren[1].children[0]
      expect(reattachedItem.getAttribute("data-visible")).toBe("1")

      img.isConnected = false
      expect(manager.pruneDisconnected()).toBe(1)
      expect(manager.size()).toBe(0)
      expect(rootEl.children.length).toBe(0)
      expect(winListeners.get("scroll")?.size ?? 0).toBe(0)

      img.isConnected = true
      manager.setTarget(img, owner, "queued")
      expect(manager.size()).toBe(1)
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

  it("diffs canonical statuses for additions, upgrades, downgrades, and live unmarking", () => {
    const previous = new Map<string, "downloaded" | "queued" | null>([
      ["https://a.test/new", null],
      ["https://a.test/upgrade", "queued"],
      ["https://a.test/downgrade", "downloaded"],
      ["https://a.test/removed-q", "queued"],
      ["https://a.test/removed-d", "downloaded"],
      ["https://a.test/same-d", "downloaded"],
      ["https://a.test/same-none", null],
    ])
    const incoming = {
      "https://a.test/new": "queued",
      "https://a.test/upgrade": "downloaded",
      "https://a.test/downgrade": "queued",
      "https://a.test/same-d": "downloaded",
    }
    expect(overlayApi.diffCanonicalStatuses(previous.keys(), previous, incoming)).toEqual({
      toStamp: [
        { url: "https://a.test/new", status: "queued" },
        { url: "https://a.test/upgrade", status: "downloaded" },
        { url: "https://a.test/downgrade", status: "queued" },
      ],
      toUnmark: ["https://a.test/removed-q", "https://a.test/removed-d"],
      unchanged: ["https://a.test/same-d", "https://a.test/same-none"],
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
