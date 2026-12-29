import { describe, expect, it } from "vitest"
import manifest from "../browser-extension/manifest.json"
import handoverSource from "../browser-extension/handover.js?raw"
import pageScanSource from "../browser-extension/pageScan.js?raw"
import "../browser-extension/imageScan.js"
import "../browser-extension/pageScan.js"

interface PageScanApi {
  scanPageFiles: (doc: unknown) => {
    title: string
    found: { url: string; element: string; text?: string; download?: boolean; width?: number | null }[]
  }
}

const { scanPageFiles } = (globalThis as unknown as { TsundokuPageScan: PageScanApi }).TsundokuPageScan

function node(tag: string, attributes: Record<string, string>, facts: Record<string, unknown> = {}) {
  return {
    tagName: tag.toUpperCase(),
    getAttribute: (name: string) => attributes[name] ?? null,
    hasAttribute: (name: string) => name in attributes,
    closest: () => null,
    querySelectorAll: () => [],
    ...facts,
  }
}

const page = (nodes: unknown[]) => ({
  title: "  Spring \n Sketchbook ",
  baseURI: "https://example.com/sketchbook/",
  querySelectorAll: () => nodes,
})

describe("pageScan.js", () => {
  it("lists links, pictures and media with whole addresses, each once", () => {
    const toPicture = node("a", { href: "/art/one.png" }, { textContent: "" })
    const { title, found } = scanPageFiles(
      page([
        node("a", { href: "files/pack.zip", download: "" }, { textContent: " The \n full pack " }),
        node("a", { href: "files/pack.zip" }, { textContent: "Again" }),
        node("a", { href: "magnet:?xt=urn:btih:e4f1" }, { textContent: "Magnet" }),
        node("a", { href: "javascript:void(0)" }, { textContent: "No" }),
        node("a", { href: "mailto:me@example.com" }, { textContent: "No" }),
        toPicture,
        node("img", { src: "/thumbs/one.png" }, { closest: () => toPicture }),
        node("img", { "data-src": "/art/two.webp", src: "data:image/gif;base64,R0", alt: "Two" }, { naturalWidth: 1200, naturalHeight: 800 }),
        node("video", {}, { querySelectorAll: () => [node("source", { src: "//cdn.example.net/clip.mp4" })] }),
        node("audio", { src: "/theme.mp3" }),
      ]),
    )
    expect(title).toBe("Spring Sketchbook")
    expect(found.map(({ element, url }) => `${element} ${url}`)).toEqual([
      "link https://example.com/sketchbook/files/pack.zip",
      "link magnet:?xt=urn:btih:e4f1",
      "link https://example.com/art/one.png",
      "image https://example.com/art/two.webp",
      "video https://cdn.example.net/clip.mp4",
      "audio https://example.com/theme.mp3",
    ])
    expect(found[0]).toMatchObject({ text: "The full pack", download: true })
    expect(found[3]).toMatchObject({ text: "Two", width: 1200, height: 800 })
  })

  it("runs in every page after the image scan it borrows from, and only answers when asked", () => {
    const scripts = manifest.content_scripts.flatMap((entry) => entry.js)
    expect(scripts.indexOf("pageScan.js")).toBeGreaterThan(scripts.indexOf("imageScan.js"))
    expect(pageScanSource).not.toContain("innerHTML")
    expect(pageScanSource).not.toContain("sendMessage(")
    expect(handoverSource).toContain("type: 'scanPageFiles'")
  })
})
