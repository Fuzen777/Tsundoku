import { describe, expect, it } from "vitest"
import type { VideoInfo } from "./bindings/VideoInfo"
import { canInspectRemoteZip, isReadOnlyRemoteArchive, remoteZipFallbackMessage } from "./remoteZip"
import { strings } from "./strings"

function baseZip(overrides: Partial<VideoInfo> = {}): VideoInfo {
  return {
    site: "cdn.example.org",
    siteName: "cdn.example.org",
    videoId: "zip-1",
    url: "https://cdn.example.org/packs/GameAssets_v2.zip",
    title: "GameAssets_v2.zip",
    uploader: null,
    durationSeconds: null,
    uploadDate: null,
    thumbnailUrl: null,
    bestHeight: null,
    post: null,
    files: { count: 1, bytes: 100_000_000 },
    postFiles: [],
    sharedFiles: [],
    tags: [],
    links: [],
    trackers: [],
    direct: {
      fromBrowser: false,
      sizeUnknown: false,
      archiveSize: 100_000_000,
      remoteZipInspectable: true,
      remoteZipInspected: false,
    },
    ...overrides,
  }
}

describe("remoteZip helpers", () => {
  it("detects inspectable remote zips before inspection only", () => {
    expect(canInspectRemoteZip(baseZip())).toBe(true)
    expect(
      canInspectRemoteZip(
        baseZip({
          direct: { fromBrowser: false, sizeUnknown: false, remoteZipInspectable: false, remoteZipInspected: false },
        }),
      ),
    ).toBe(false)
    expect(
      canInspectRemoteZip(
        baseZip({
          direct: { fromBrowser: false, sizeUnknown: false, remoteZipInspectable: true, remoteZipInspected: true },
        }),
      ),
    ).toBe(false)
    expect(
      canInspectRemoteZip(baseZip({ sharedFiles: [{ path: "docs/readme.txt", size: 120, picked: true }] })),
    ).toBe(false)
    expect(canInspectRemoteZip(baseZip({ direct: undefined }))).toBe(false)
    expect(canInspectRemoteZip(null)).toBe(false)
  })

  it("maps every fallback variant to its message", () => {
    expect(remoteZipFallbackMessage("rangeNotSupported")).toBe(strings.remoteZip.fallback.rangeNotSupported)
    expect(remoteZipFallbackMessage("encrypted")).toBe(strings.remoteZip.fallback.encrypted)
    expect(remoteZipFallbackMessage("unsupportedCompression")).toBe(strings.remoteZip.fallback.unsupportedCompression)
    expect(remoteZipFallbackMessage("unsafePath")).toBe(strings.remoteZip.fallback.unsafePath)
    expect(remoteZipFallbackMessage("centralDirectoryTooLarge")).toBe(
      strings.remoteZip.fallback.centralDirectoryTooLarge,
    )
    expect(remoteZipFallbackMessage("multiPart")).toBe(strings.remoteZip.fallback.multiPart)
    expect(remoteZipFallbackMessage("empty")).toBe(strings.remoteZip.fallback.empty)
    expect(remoteZipFallbackMessage("invalidArchive")).toBe(strings.remoteZip.fallback.invalidArchive)
    expect(remoteZipFallbackMessage("network")).toBe(strings.remoteZip.fallback.network)
  })

  it("identifies read-only solid remote archives after inspection", () => {
    expect(isReadOnlyRemoteArchive(baseZip())).toBe(false)
    expect(
      isReadOnlyRemoteArchive(
        baseZip({
          direct: {
            fromBrowser: false,
            sizeUnknown: false,
            remoteZipInspectable: true,
            remoteZipInspected: true,
            remoteArchiveSelectable: true,
          },
        }),
      ),
    ).toBe(false)
    expect(
      isReadOnlyRemoteArchive(
        baseZip({
          direct: {
            fromBrowser: false,
            sizeUnknown: false,
            remoteZipInspectable: true,
            remoteZipInspected: true,
            remoteArchiveSelectable: false,
          },
        }),
      ),
    ).toBe(true)
    expect(
      isReadOnlyRemoteArchive(
        baseZip({
          direct: {
            fromBrowser: false,
            sizeUnknown: false,
            remoteZipInspectable: true,
            remoteZipInspected: true,
          },
        }),
      ),
    ).toBe(false)
    expect(isReadOnlyRemoteArchive(null)).toBe(false)
  })
})
