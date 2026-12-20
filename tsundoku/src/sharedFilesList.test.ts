import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { createElement } from "react"
import { renderToStaticMarkup } from "react-dom/server"
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest"
import type { VideoInfo } from "./bindings/VideoInfo"
import { nothingPickedIn } from "./pendingLinks"
import { strings } from "./strings"

vi.mock("./components/MarqueeOverlay", () => ({ MarqueeOverlay: () => null }))

import { SharedFilesList } from "./components/SharedFilesList"

beforeAll(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
})

afterAll(() => {
  vi.unstubAllGlobals()
})

function renderList(props: Parameters<typeof SharedFilesList>[0]): string {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  })
  return renderToStaticMarkup(createElement(QueryClientProvider, { client }, createElement(SharedFilesList, props)))
}

describe("SharedFilesList read-only solid archive preview", () => {
  const files = [
    { path: "Pack/docs/readme.md", size: 1024 },
    { path: "Pack/media/video.mp4", size: 2048 },
    { path: "Pack/media/image.png", size: 512 },
  ]

  it("hides all checkboxes and type controls while keeping History marks when selectable is false", () => {
    const html = renderList({
      files,
      picked: new Set([0, 1, 2]),
      leftOut: null,
      downloadedBefore: true,
      selectable: false,
      onChange: () => {},
    })

    expect(html).not.toContain('type="checkbox"')
    expect(html).not.toContain(strings.sharedFiles.selectAll)
    expect(html).not.toContain(strings.sharedFiles.types.label)
    expect(html).toContain("readme.md")
    expect(html).toContain("video.mp4")
    expect(html).toContain("image.png")
    expect(html).toContain("3 Files")
    expect(html).toContain(strings.sharedFiles.downloaded)
  })

  it("renders checkboxes and Select All normally when selectable defaults to true", () => {
    const html = renderList({
      files,
      picked: new Set([0, 1, 2]),
      leftOut: null,
      downloadedBefore: false,
      onChange: () => {},
    })

    expect(html).toContain('type="checkbox"')
    expect(html).toContain(strings.sharedFiles.selectAll)
  })

  it("does not block Start on read-only solid remote archives in nothingPickedIn", () => {
    const solid: VideoInfo = {
      site: "cdn.example.org",
      siteName: "cdn.example.org",
      videoId: "solid-7z",
      url: "https://cdn.example.org/pack.7z",
      title: "pack.7z",
      uploader: null,
      durationSeconds: null,
      uploadDate: null,
      thumbnailUrl: null,
      bestHeight: null,
      post: null,
      files: { count: 1, bytes: 100 },
      postFiles: [],
      sharedFiles: [{ path: "a.txt", size: 100, picked: false }],
      tags: [],
      links: [],
      trackers: [],
      direct: {
        fromBrowser: false,
        sizeUnknown: false,
        remoteZipInspectable: true,
        remoteZipInspected: true,
        remoteArchiveSelectable: false,
      },
    }
    expect(nothingPickedIn(solid)).toBe(false)
  })
})
