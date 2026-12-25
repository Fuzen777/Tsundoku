import { describe, expect, it } from "vitest"
import mediaProbeSource from "../browser-extension/mediaProbe.js?raw"
import popupHtmlSource from "../browser-extension/popup.html?raw"
import popupJsSource from "../browser-extension/popup.js?raw"
import videoButtonSource from "../browser-extension/videoButton.js?raw"
import videoOverlaySource from "../browser-extension/videoOverlay.js?raw"
import {
  DEFAULT_PLACEMENT,
  MAX_STORED_POSITIONS,
  MIN_VIDEO_HEIGHT,
  MIN_VIDEO_WIDTH,
  computeButtonPosition,
  getDomainPlacement,
  isEligibleVideoRect,
  isFloatingVideoHidden,
  normalizeFloatingVideoSettings,
  normalizePlacement,
  placementFromDrop,
  resolveFloatingVideoTarget,
  saveDomainPlacement,
  toggleHiddenSite,
} from "../browser-extension/videoButton.js"
import "../browser-extension/videoOverlay.js"

interface VideoOverlayApi {
  MIN_VIDEO_WIDTH: number
  MIN_VIDEO_HEIGHT: number
  DEFAULT_PLACEMENT: { anchorX: string; anchorY: string; offsetX: number; offsetY: number }
  isEligibleVideoRect: (rect: { width: number; height: number } | null | undefined) => boolean
  computeButtonPosition: (input: {
    videoRect: { left: number; top: number; right: number; bottom: number; width: number; height: number }
    buttonWidth: number
    buttonHeight: number
    viewportWidth: number
    viewportHeight: number
    placement?: unknown
  }) => { left: number; top: number }
  placementFromDrop: (input: {
    videoRect: { left: number; top: number; right: number; bottom: number; width: number; height: number }
    left: number
    top: number
    buttonWidth: number
    buttonHeight: number
  }) => { anchorX: string; anchorY: string; offsetX: number; offsetY: number }
  findCanonicalVideoUrl: (video: unknown, locationHref?: string) => string | null
}

const overlayApi = (globalThis as unknown as { TsundokuVideoOverlay: VideoOverlayApi }).TsundokuVideoOverlay

describe("floating video button settings and hidden sites", () => {
  it("defaults to enabled with empty hidden list and positions", () => {
    expect(normalizeFloatingVideoSettings(null)).toEqual({
      enabled: true,
      hiddenSites: [],
      positions: {},
    })
  })

  it("normalizes enabled=false, deduplicates hidden sites, and toggles sites", () => {
    const normalized = normalizeFloatingVideoSettings({
      floatingVideoButton: false,
      floatingVideoHiddenSites: ["https://Example.COM/watch", "example.com", "foo.bar:8080"],
      floatingVideoPositions: {
        "EXAMPLE.com": { anchorX: "left", anchorY: "bottom", offsetX: -5, offsetY: 18.7 },
      },
    })
    expect(normalized.enabled).toBe(false)
    expect(normalized.hiddenSites).toEqual(["example.com", "foo.bar"])
    expect(normalized.positions).toEqual({
      "example.com": { anchorX: "left", anchorY: "bottom", offsetX: 0, offsetY: 19 },
    })

    expect(isFloatingVideoHidden("https://example.com/page", normalized.hiddenSites)).toBe(true)
    expect(isFloatingVideoHidden("other.com", normalized.hiddenSites)).toBe(false)
    expect(toggleHiddenSite(normalized.hiddenSites, "zeta.org", true)).toEqual([
      "example.com",
      "foo.bar",
      "zeta.org",
    ])
    expect(toggleHiddenSite(normalized.hiddenSites, "https://EXAMPLE.com", false)).toEqual(["foo.bar"])
  })

  it("caps stored domain positions at MAX_STORED_POSITIONS keeping newest", () => {
    let positions: Record<string, unknown> = {}
    for (let index = 0; index < MAX_STORED_POSITIONS + 5; index += 1) {
      positions = saveDomainPlacement(positions, `site-${index}.example`, {
        anchorX: "left",
        anchorY: "top",
        offsetX: index,
        offsetY: 10,
      }) as Record<string, unknown>
    }
    const keys = Object.keys(positions)
    expect(keys).toHaveLength(MAX_STORED_POSITIONS)
    expect(positions["site-0.example"]).toBeUndefined()
    expect(getDomainPlacement(positions, `site-${MAX_STORED_POSITIONS + 4}.example`)).toEqual({
      anchorX: "left",
      anchorY: "top",
      offsetX: MAX_STORED_POSITIONS + 4,
      offsetY: 10,
    })
    expect(getDomainPlacement(positions, "missing.example")).toEqual(DEFAULT_PLACEMENT)
  })
})

describe("floating video button geometry and overlay parity", () => {
  it("checks minimum eligible video size", () => {
    expect(isEligibleVideoRect({ width: MIN_VIDEO_WIDTH, height: MIN_VIDEO_HEIGHT })).toBe(true)
    expect(isEligibleVideoRect({ width: MIN_VIDEO_WIDTH - 1, height: MIN_VIDEO_HEIGHT })).toBe(false)
    expect(isEligibleVideoRect({ width: MIN_VIDEO_WIDTH, height: MIN_VIDEO_HEIGHT - 1 })).toBe(false)
    expect(overlayApi.MIN_VIDEO_WIDTH).toBe(MIN_VIDEO_WIDTH)
    expect(overlayApi.MIN_VIDEO_HEIGHT).toBe(MIN_VIDEO_HEIGHT)
    expect(overlayApi.isEligibleVideoRect({ width: 120, height: 80 })).toBe(true)
  })

  it("clamps button position inside video rect and viewport", () => {
    const videoRect = { left: 100, top: 60, right: 740, bottom: 420, width: 640, height: 360 }
    const input = {
      videoRect,
      buttonWidth: 120,
      buttonHeight: 28,
      viewportWidth: 1280,
      viewportHeight: 720,
      placement: { anchorX: "right", anchorY: "top", offsetX: 12, offsetY: 12 },
    }
    expect(computeButtonPosition(input)).toEqual({ left: 608, top: 72 })
    expect(overlayApi.computeButtonPosition(input)).toEqual(computeButtonPosition(input))

    const clipped = computeButtonPosition({
      videoRect: { left: -40, top: -20, right: 220, bottom: 160, width: 260, height: 180 },
      buttonWidth: 120,
      buttonHeight: 28,
      viewportWidth: 200,
      viewportHeight: 150,
      placement: { anchorX: "left", anchorY: "top", offsetX: 0, offsetY: 0 },
    })
    expect(clipped).toEqual({ left: 4, top: 4 })
  })

  it("snaps dropped position to nearest corner with non-negative offsets", () => {
    const videoRect = { left: 100, top: 100, right: 700, bottom: 500, width: 600, height: 400 }
    const dropInput = { videoRect, left: 118, top: 452, buttonWidth: 120, buttonHeight: 28 }
    expect(placementFromDrop(dropInput)).toEqual({
      anchorX: "left",
      anchorY: "bottom",
      offsetX: 18,
      offsetY: 20,
    })
    expect(overlayApi.placementFromDrop(dropInput)).toEqual(placementFromDrop(dropInput))
    expect(normalizePlacement({ anchorX: "middle", anchorY: "center", offsetX: -3, offsetY: Number.NaN })).toEqual({
      anchorX: "right",
      anchorY: "top",
      offsetX: 0,
      offsetY: 12,
    })
  })
})

describe("resolveFloatingVideoTarget", () => {
  it("sends canonical or page URL on supported video sites", () => {
    expect(
      resolveFloatingVideoTarget({
        pageUrl: "https://www.youtube.com/feed/subscriptions",
        canonicalUrl: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        streams: [{ id: "s1", url: "https://video.example/master.m3u8", kind: "hls", drm: false }],
      }),
    ).toEqual({
      mode: "page",
      url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    })
  })

  it("prefers passive MSE candidate URL matching a captured non-DRM stream", () => {
    const streamA = { id: "a", url: "https://cdn.example/a/master.m3u8", kind: "hls", drm: false, frameId: 0 }
    const streamB = { id: "b", url: "https://cdn.example/b/master.m3u8", kind: "hls", drm: false, frameId: 0 }
    expect(
      resolveFloatingVideoTarget({
        pageUrl: "https://videos.example/player",
        videoSrc: "blob:https://videos.example/1234",
        candidateUrls: ["https://cdn.example/b/master.m3u8"],
        streams: [streamA, streamB],
        frameId: 0,
      }),
    ).toEqual({ mode: "stream", stream: streamB })
  })

  it("uses direct non-blob video source when no captured stream matches", () => {
    expect(
      resolveFloatingVideoTarget({
        pageUrl: "https://videos.example/player",
        videoSrc: "https://cdn.example/clip.mp4",
        streams: [],
      }),
    ).toEqual({
      mode: "direct",
      url: "https://cdn.example/clip.mp4",
      kind: "progressive",
      name: "clip.mp4",
    })
  })

  it("falls back to best frame stream, DRM notice, direct candidate, or none", () => {
    const frameStream = { id: "f1", url: "https://cdn.example/f1.m3u8", kind: "hls", drm: false, frameId: 3 }
    expect(
      resolveFloatingVideoTarget({
        pageUrl: "https://videos.example/player",
        streams: [frameStream],
        frameId: 3,
      }),
    ).toEqual({ mode: "stream", stream: frameStream })

    const drmStream = {
      id: "d1",
      url: "https://cdn.example/drm.mpd",
      kind: "dash",
      drm: true,
      drmSystem: "Widevine",
      frameId: 0,
    }
    expect(
      resolveFloatingVideoTarget({
        pageUrl: "https://videos.example/player",
        streams: [drmStream],
        frameId: 0,
      }),
    ).toEqual({ mode: "drm", stream: drmStream, drmSystem: "Widevine" })

    expect(
      resolveFloatingVideoTarget({
        pageUrl: "https://videos.example/player",
        candidateUrls: ["https://cdn.example/found.m3u8"],
        streams: [],
      }),
    ).toEqual({
      mode: "direct",
      url: "https://cdn.example/found.m3u8",
      kind: "hls",
      name: "found.m3u8",
    })

    expect(
      resolveFloatingVideoTarget({
        pageUrl: "https://videos.example/player",
        videoSrc: "blob:https://videos.example/empty",
        streams: [],
      }),
    ).toEqual({ mode: "none" })
  })
})

describe("findCanonicalVideoUrl and innerHTML safety", () => {
  it("finds canonical video links on ancestor elements", () => {
    const link = {
      matches: (selector: string) => selector === "a[href]",
      getAttribute: (name: string) => (name === "href" ? "/watch?v=abc123" : null),
      querySelectorAll: () => [],
      parentElement: null,
    }
    const wrapper = {
      matches: () => false,
      getAttribute: () => null,
      querySelectorAll: () => [],
      parentElement: link,
    }
    const video = {
      matches: () => false,
      getAttribute: () => null,
      querySelectorAll: () => [],
      parentElement: wrapper,
    }

    expect(overlayApi.findCanonicalVideoUrl(video, "https://www.youtube.com/")).toBe(
      "https://www.youtube.com/watch?v=abc123",
    )
  })

  it("never uses innerHTML in the new extension scripts", () => {
    for (const content of [videoButtonSource, mediaProbeSource, videoOverlaySource]) {
      expect(content).not.toContain("innerHTML")
    }
  })

  it("renders a discrete circular icon-only brand button that expands for feedback", () => {
    expect(videoOverlaySource).not.toContain(".ts-grip")
    expect(videoOverlaySource).not.toContain(".ts-hide")
    expect(videoOverlaySource).not.toContain("buildGripSvg")
    expect(videoOverlaySource).not.toContain("buildCloseSvg")
    expect(videoOverlaySource).toContain("width: 28px;")
    expect(videoOverlaySource).toContain("height: 28px;")
    expect(videoOverlaySource).toContain("opacity: 0.65;")
    expect(videoOverlaySource).toContain("M512 246 V490")
    expect(videoOverlaySource).toContain("data-expanded")
    expect(videoOverlaySource).toContain("positionForActiveVideo()")
  })

  it("exposes an always-visible Hide on This Site switch in the popup", () => {
    expect(popupHtmlSource).toContain('id="floating-video-hide-site"')
    expect(popupHtmlSource).toContain("Hide on This Site")
    expect(popupHtmlSource).not.toContain("floating-video-show-site")
    expect(popupJsSource).toContain("floating-video-hide-site")
    expect(popupJsSource).not.toContain("floating-video-show-site")
  })
})
