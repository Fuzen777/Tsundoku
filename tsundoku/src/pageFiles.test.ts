import { describe, expect, it } from "vitest"
import type { PageItem } from "./bindings/PageItem"
import { DEFAULT_FILE_TYPES } from "./fileTypes"
import { pageListFiles } from "./pageFiles"
import { sharedTree, typeTree, visibleRows } from "./sharedFiles"

const item = (name: string, group: string, facts: Partial<PageItem> = {}): PageItem => ({
  url: `https://example.com/${name}`,
  name,
  group,
  site: "example.com",
  width: null,
  height: null,
  ...facts,
})

const files = pageListFiles([
  item("Making of / Part 1", "links", { site: "YouTube" }),
  item("cover.jpg", "images", { width: 2400, height: 1600 }),
  item("render", "images"),
  item("pack.zip", "archives"),
])

describe("a page's files", () => {
  it("sit under their types in the types' order, the links last", () => {
    const rows = visibleRows(typeTree(files, DEFAULT_FILE_TYPES), files, new Set(), null)
    expect(rows.map((row) => (row.kind === "folder" ? `${row.folder.name}:` : row.name))).toEqual([
      "Images:",
      "cover.jpg",
      "render",
      "Archives:",
      "pack.zip",
      "Supported Links:",
      "Making of ∕ Part 1",
    ])
  })

  it("are one flat list without grouping, a link's slash making no folder", () => {
    expect(sharedTree(files).folders).toEqual([])
  })

  it("say their dimensions, else where they are", () => {
    expect(files.map((file) => file.detail)).toEqual(["YouTube", "2400 × 1600", "example.com", "example.com"])
  })
})

describe("typeTree", () => {
  it("goes by a file's name when it names no group, and adds up each type", () => {
    const torrent = [
      { path: "Pack/a.mkv", size: 10 },
      { path: "Pack/Extras/b.mkv", size: 5 },
      { path: "Pack/a.srt", size: 1 },
    ]
    const tree = typeTree(torrent, DEFAULT_FILE_TYPES)
    expect(tree.folders.map(({ name, files: inside, bytes }) => [name, inside, bytes])).toEqual([
      ["Videos", [0, 1], 15],
      ["Subtitles", [2], 1],
    ])
    expect(tree.bytes).toBe(16)
  })
})
