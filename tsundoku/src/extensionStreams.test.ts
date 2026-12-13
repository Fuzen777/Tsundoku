import { describe, expect, it } from "vitest"
import {
  MIN_PROGRESSIVE_BYTES,
  classifyStreamResponse,
  filterStreamHeaders,
  formatBytes,
  formatStreamBadge,
  inspectDashManifest,
  inspectHlsManifest,
  isSuppressedPageHost,
  normalizeStreamSettings,
  parseContentRangeTotal,
  pickBestStreamForContext,
  upsertTabStream,
} from "../browser-extension/streams.js"

describe("stream settings & host suppression", () => {
  it("defaults detectStreams to true unless explicitly false", () => {
    expect(normalizeStreamSettings({})).toEqual({ detectStreams: true })
    expect(normalizeStreamSettings({ detectStreams: true })).toEqual({ detectStreams: true })
    expect(normalizeStreamSettings({ detectStreams: false })).toEqual({ detectStreams: false })
  })

  it("suppresses known yt-dlp and gallery-dl hosts and subdomains", () => {
    expect(isSuppressedPageHost("https://www.youtube.com/watch?v=dQw4w9WgXcQ")).toBe(true)
    expect(isSuppressedPageHost("https://m.twitch.tv/videos/123")).toBe(true)
    expect(isSuppressedPageHost("https://x.com/user/status/123")).toBe(true)
    expect(isSuppressedPageHost("https://www.pixiv.net/artworks/1")).toBe(true)
    expect(isSuppressedPageHost("https://vod.example.org/watch/42")).toBe(false)
    expect(isSuppressedPageHost("https://notyoutube.com/watch")).toBe(false)
  })
})

describe("classifyStreamResponse", () => {
  it("classifies HLS and DASH playlists while skipping segments, ads, and small clips", () => {
    expect(
      classifyStreamResponse({
        url: "https://cdn.example.com/hls/master.m3u8?token=abc",
        statusCode: 200,
        method: "GET",
        responseHeaders: [{ name: "Content-Type", value: "application/vnd.apple.mpegurl; charset=utf-8" }],
      }),
    ).toMatchObject({ kind: "hls", container: "hls", name: "master.m3u8" })

    expect(
      classifyStreamResponse({
        url: "https://cdn.example.com/dash/manifest.mpd",
        statusCode: 200,
        method: "GET",
        responseHeaders: [{ name: "Content-Type", value: "application/dash+xml" }],
      }),
    ).toMatchObject({ kind: "dash", container: "dash", name: "manifest.mpd" })

    // HTTP 206 byte range on progressive MP4 parses total size from Content-Range.
    expect(
      classifyStreamResponse({
        url: "https://cdn.example.com/videos/episode01.mp4",
        statusCode: 206,
        method: "GET",
        responseHeaders: [
          { name: "Content-Type", value: "video/mp4" },
          { name: "Content-Range", value: "bytes 0-1048575/52428800" },
        ],
      }),
    ).toMatchObject({ kind: "progressive", container: "mp4", size: 52428800, name: "episode01.mp4" })

    // Rejects progressive clips strictly under 512 KB.
    expect(
      classifyStreamResponse({
        url: "https://cdn.example.com/videos/hover.mp4",
        statusCode: 200,
        method: "GET",
        responseHeaders: [
          { name: "Content-Type", value: "video/mp4" },
          { name: "Content-Length", value: String(MIN_PROGRESSIVE_BYTES - 1) },
        ],
      }),
    ).toBeNull()

    // Rejects media segments, init segments, subtitles, and ad/tracking hosts.
    expect(
      classifyStreamResponse({
        url: "https://cdn.example.com/hls/seg_00012.ts",
        statusCode: 200,
        method: "GET",
        responseHeaders: [{ name: "Content-Type", value: "video/mp2t" }],
      }),
    ).toBeNull()
    expect(
      classifyStreamResponse({
        url: "https://cdn.example.com/dash/chunk-stream0-00001.m4s",
        statusCode: 200,
        method: "GET",
        responseHeaders: [{ name: "Content-Type", value: "video/mp4" }],
      }),
    ).toBeNull()
    expect(
      classifyStreamResponse({
        url: "https://cdn.example.com/dash/init.mp4",
        statusCode: 200,
        method: "GET",
        responseHeaders: [{ name: "Content-Type", value: "video/mp4" }],
      }),
    ).toBeNull()
    expect(
      classifyStreamResponse({
        url: "https://pubads.g.doubleclick.net/gampad/ads.mp4",
        statusCode: 200,
        method: "GET",
        responseHeaders: [{ name: "Content-Type", value: "video/mp4" }],
      }),
    ).toBeNull()
  })

  it("parses Content-Range totals accurately", () => {
    expect(parseContentRangeTotal("bytes 0-1023/10485760")).toBe(10485760)
    expect(parseContentRangeTotal("bytes */10485760")).toBe(10485760)
    expect(parseContentRangeTotal("bytes 0-1023/*")).toBeNull()
  })
})

describe("manifest inspection & DRM flagging", () => {
  it("inspects HLS master playlists, extracts max height, and distinguishes AES-128 from DRM", () => {
    const masterUrl = "https://cdn.example.com/v1/master.m3u8"
    const cleanMaster = [
      "#EXTM3U",
      '#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="aud",URI="audio/index.m3u8"',
      "#EXT-X-STREAM-INF:BANDWIDTH=1500000,RESOLUTION=1280x720",
      "720p/index.m3u8",
      "#EXT-X-STREAM-INF:BANDWIDTH=4500000,RESOLUTION=1920x1080",
      "https://cdn.example.com/v1/1080p/index.m3u8",
    ].join("\n")
    expect(inspectHlsManifest(cleanMaster, masterUrl)).toEqual({
      isMaster: true,
      variants: [
        "https://cdn.example.com/v1/audio/index.m3u8",
        "https://cdn.example.com/v1/720p/index.m3u8",
        "https://cdn.example.com/v1/1080p/index.m3u8",
      ],
      maxHeight: 1080,
      resolution: "1080p",
      drm: false,
      drmSystem: null,
    })

    // Clear AES-128 key encryption is supported by yt-dlp/ffmpeg -> not DRM.
    const aes128Variant = ["#EXTM3U", '#EXT-X-KEY:METHOD=AES-128,URI="https://cdn.example.com/key.bin"'].join("\n")
    expect(inspectHlsManifest(aes128Variant, masterUrl)).toMatchObject({ drm: false, drmSystem: null })

    // SAMPLE-AES / Widevine / FairPlay keys are DRM -> flagged unsupported.
    const widevineHls = [
      "#EXTM3U",
      '#EXT-X-SESSION-KEY:METHOD=SAMPLE-AES,KEYFORMAT="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed",URI="data:..."',
    ].join("\n")
    expect(inspectHlsManifest(widevineHls, masterUrl)).toMatchObject({ drm: true, drmSystem: "Widevine" })

    const fairplayHls = ['#EXT-X-KEY:METHOD=SAMPLE-AES,KEYFORMAT="com.apple.streamingkeydelivery",URI="skd://key"'].join("\n")
    expect(inspectHlsManifest(fairplayHls, masterUrl)).toMatchObject({ drm: true, drmSystem: "FairPlay" })
  })

  it("inspects DASH manifests for representation height and ContentProtection DRM", () => {
    const cleanMpd = `<MPD><Period><AdaptationSet>
      <Representation id="1" height="480" />
      <Representation id="2" height="1080" />
    </AdaptationSet></Period></MPD>`
    expect(inspectDashManifest(cleanMpd)).toEqual({
      maxHeight: 1080,
      resolution: "1080p",
      drm: false,
      drmSystem: null,
    })

    const drmMpd = `<MPD><Period><AdaptationSet>
      <ContentProtection schemeIdUri="urn:mpeg:dash:mp4protection:2011" value="cenc"/>
      <ContentProtection schemeIdUri="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed"/>
      <Representation id="1" height="720" />
    </AdaptationSet></Period></MPD>`
    expect(inspectDashManifest(drmMpd)).toEqual({
      maxHeight: 720,
      resolution: "720p",
      drm: true,
      drmSystem: "Widevine",
    })
  })
})

describe("deduplication, header filtering, context picking, and formatting", () => {
  it("deduplicates HLS master and variant playlists regardless of arrival order", () => {
    const master = {
      id: "s1",
      url: "https://cdn.example.com/v1/master.m3u8",
      kind: "hls",
      container: "hls",
      name: "master.m3u8",
      isMaster: true,
      variants: ["https://cdn.example.com/v1/720p/index.m3u8", "https://cdn.example.com/v1/1080p/index.m3u8"],
      resolution: "1080p",
      drm: false,
      at: 100,
    }
    const variant = {
      id: "s2",
      url: "https://cdn.example.com/v1/720p/index.m3u8",
      kind: "hls",
      container: "hls",
      name: "index.m3u8",
      isMaster: false,
      variants: [],
      drm: false,
      at: 200,
    }

    // Master arrives first -> child variant ignored.
    const afterMasterFirst = upsertTabStream(upsertTabStream([], master), variant)
    expect(afterMasterFirst).toHaveLength(1)
    expect(afterMasterFirst[0].url).toBe(master.url)

    // Variant arrives first -> pruned once master arrives.
    const afterVariantFirst = upsertTabStream(upsertTabStream([], variant), master)
    expect(afterVariantFirst).toHaveLength(1)
    expect(afterVariantFirst[0].url).toBe(master.url)
  })

  it("filters only safe playback headers and formats badges clearly", () => {
    expect(
      filterStreamHeaders([
        { name: "Referer", value: "https://example.com/watch\r\nEvil: 1" },
        { name: "Origin", value: "https://example.com" },
        { name: "User-Agent", value: "Mozilla/5.0" },
        { name: "Cookie", value: "sid=abc" },
        { name: "X-Internal-Noise", value: "drop-me" },
      ]),
    ).toEqual([
      { name: "Referer", value: "https://example.com/watch Evil: 1" },
      { name: "Origin", value: "https://example.com" },
      { name: "User-Agent", value: "Mozilla/5.0" },
      { name: "Cookie", value: "sid=abc" },
    ])

    expect(formatBytes(44_564_480)).toBe("42.5 MB")
    expect(formatStreamBadge({ kind: "hls", container: "hls", resolution: "1080p", drm: false })).toBe("HLS · 1080p")
    expect(formatStreamBadge({ kind: "progressive", container: "mp4", size: 44_564_480, drm: false })).toBe(
      "MP4 · 42.5 MB",
    )
    expect(formatStreamBadge({ kind: "dash", container: "dash", resolution: "720p", drm: true, drmSystem: "Widevine" })).toBe(
      "DASH · 720p · DRM (Widevine)",
    )
  })

  it("picks best non-DRM stream preferring matching frameId and reports drmOnly", () => {
    const streams = [
      { id: "s1", frameId: 0, drm: false, kind: "hls", isMaster: true, resolution: "1080p", at: 1 },
      { id: "s2", frameId: 12, drm: false, kind: "hls", isMaster: false, resolution: "720p", at: 2 },
    ]
    expect(pickBestStreamForContext(streams, 12)?.stream.id).toBe("s2")
    expect(pickBestStreamForContext(streams, 99)?.stream.id).toBe("s1")
    expect(pickBestStreamForContext([{ id: "drm1", frameId: 0, drm: true }], 0)).toEqual({
      drmOnly: true,
      stream: { id: "drm1", frameId: 0, drm: true },
    })
    expect(pickBestStreamForContext([], 0)).toBeNull()
  })
})
