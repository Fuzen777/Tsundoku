import { describe, expect, it } from "vitest"
import type { SharedFile } from "./bindings/SharedFile"
import type { VideoInfo } from "./bindings/VideoInfo"
import { DEFAULT_FILE_TYPES } from "./fileTypes"
import { pickSummary } from "./postFiles"
import { strings } from "./strings"
import {
  allSized,
  chunkGalleryBlocks,
  defaultSharedPick,
  filesByType,
  folderCount,
  folderPaths,
  folderState,
  galleryBlocks,
  matchingFiles,
  pickedBytes,
  pickState,
  sharedLeftOutMessage,
  sharedPickedOf,
  sharedTree,
  shownPaths,
  typeTotals,
  visibleRows,
  withFiles,
  withSharedPicked,
  type SharedRow,
} from "./sharedFiles"

const file = (path: string, size = 1024): SharedFile => ({ path, size, picked: true })

/** A folder as hosts list it, its own name first: a file, a nested folder, a file of the top, another folder. */
const pack: SharedFile[] = [
  file("Pack/Art/cover.png"),
  file("Pack/Art/Sketches/one.png"),
  file("Pack/readme.txt", 10),
  file("Pack/Art/back.png"),
  file("Pack/Music/01 Intro.flac", 2048),
]

/** The rows as "  name" lines, two spaces a level, folders with a slash, for reading the tree at a glance. */
function outline(rows: SharedRow[]): string[] {
  return rows.map((row) =>
    row.kind === "folder" ? `${"  ".repeat(row.depth)}${row.folder.name}/` : `${"  ".repeat(row.depth)}${row.name}`,
  )
}

describe("sharedTree", () => {
  it("starts inside the folder every file is in, folders first, each in the host's order", () => {
    const tree = sharedTree(pack)
    expect(outline(visibleRows(tree, pack, new Set(), null))).toEqual([
      "Art/",
      "  Sketches/",
      "    one.png",
      "  cover.png",
      "  back.png",
      "Music/",
      "  01 Intro.flac",
      "readme.txt",
    ])
    expect(tree.allFiles).toHaveLength(5)
    expect(tree.folders[0].allFiles).toEqual([0, 1, 3])
    expect(tree.folders[0].bytes).toBe(3 * 1024)
    expect(folderPaths(tree)).toEqual(["Art", "Art/Sketches", "Music"])
  })

  it("keeps the top level when the files aren't all in one folder", () => {
    const loose = [file("a.zip"), file("Pack/b.zip")]
    expect(outline(visibleRows(sharedTree(loose), loose, new Set(), null))).toEqual(["Pack/", "  b.zip", "a.zip"])
    expect(shownPaths(loose)).toEqual(["a.zip", "Pack/b.zip"])
  })

  it("drops only one level", () => {
    const deep = [file("Pack/Inner/a.zip"), file("Pack/Inner/b.zip")]
    expect(outline(visibleRows(sharedTree(deep), deep, new Set(), null))).toEqual(["Inner/", "  a.zip", "  b.zip"])
  })
})

describe("visibleRows", () => {
  const tree = sharedTree(pack)

  it("leaves out what a folded folder holds", () => {
    expect(outline(visibleRows(tree, pack, new Set(["Art"]), null))).toEqual([
      "Art/",
      "Music/",
      "  01 Intro.flac",
      "readme.txt",
    ])
    expect(visibleRows(tree, pack, new Set(["Art"]), null)[0]).toMatchObject({ kind: "folder", open: false })
  })

  it("shows only the files that match a filter, under every folder holding one, all open", () => {
    const matching = matchingFiles(shownPaths(pack), "PNG")
    expect(outline(visibleRows(tree, pack, new Set(["Art", "Art/Sketches"]), matching))).toEqual([
      "Art/",
      "  Sketches/",
      "    one.png",
      "  cover.png",
      "  back.png",
    ])
    const byFolder = matchingFiles(shownPaths(pack), "music/")
    expect(outline(visibleRows(tree, pack, new Set(), byFolder))).toEqual(["Music/", "  01 Intro.flac"])
    expect(visibleRows(tree, pack, new Set(), matchingFiles(shownPaths(pack), "nothing"))).toEqual([])
  })

  it("puts each folder's files before its folders for Gallery", () => {
    expect(outline(visibleRows(tree, pack, new Set(), null, true))).toEqual([
      "readme.txt",
      "Art/",
      "  cover.png",
      "  back.png",
      "  Sketches/",
      "    one.png",
      "Music/",
      "  01 Intro.flac",
    ])
  })

  it("filters by the path the list shows, not the folder every file is in", () => {
    expect(matchingFiles(shownPaths(pack), "pack")?.size).toBe(0)
    expect(matchingFiles(shownPaths(pack), "  ")).toBeNull()
  })
})

describe("folderState and withFiles", () => {
  const tree = sharedTree(pack)
  const art = tree.folders[0]

  it("says whether a folder's files are all ticked, some, or none", () => {
    expect(folderState(art, new Set([0, 1, 3]), null)).toBe("all")
    expect(folderState(art, new Set([1]), null)).toBe("some")
    expect(folderState(art, new Set([2, 4]), null)).toBe("none")
  })

  it("goes by the files shown while filtering", () => {
    const covers = matchingFiles(shownPaths(pack), "cover")
    expect(folderState(art, new Set([0]), covers)).toBe("all")
  })

  it("ticks or unticks everything under a folder", () => {
    expect([...withFiles(new Set([2]), art.allFiles, true)].sort()).toEqual([0, 1, 2, 3])
    expect([...withFiles(new Set([0, 1, 2]), art.allFiles, false)]).toEqual([2])
  })
})

describe("picks", () => {
  const folder: VideoInfo = {
    site: "mega",
    siteName: "mega.nz",
    videoId: "Pack",
    url: "https://mega.nz/folder/Pack#key",
    title: "Pack",
    uploader: null,
    durationSeconds: null,
    uploadDate: null,
    thumbnailUrl: null,
    bestHeight: null,
    post: null,
    files: { count: 5, bytes: 5130 },
    sharedFiles: pack,
  }

  it("ticks every file of a folder never downloaded, or only those its downloads didn't take", () => {
    expect([...defaultSharedPick(pack, null)]).toEqual([0, 1, 2, 3, 4])
    expect([...defaultSharedPick(pack, [])]).toEqual([0, 1, 2, 3, 4])
    expect([...defaultSharedPick(pack, [1, 4])]).toEqual([1, 4])
  })

  it("unticks the files not picked, and reads them back", () => {
    const picked = withSharedPicked(folder, new Set([2, 4]))
    expect(picked.sharedFiles?.map((file) => file.picked)).toEqual([false, false, true, false, true])
    expect([...sharedPickedOf(picked.sharedFiles ?? [])]).toEqual([2, 4])
    expect(pickedBytes(pack, new Set([2, 4]))).toBe(2058)
    expect(folder.sharedFiles?.every((file) => file.picked)).toBe(true)
  })

  it("sums up a download that leaves files out, and says nothing for the whole folder", () => {
    expect(pickSummary(withSharedPicked(folder, new Set([0, 4])))).toBe("2 of 5 files, 3.0 KB")
    expect(pickSummary(folder)).toBeNull()
    expect(pickSummary({ ...folder, sharedFiles: undefined })).toBeNull()
  })
})

describe("files whose sizes aren't all known", () => {
  const listed = [
    { path: "Build.zip", size: 100, number: 1 },
    { path: "Read Me.txt", size: null, number: 2 },
  ]

  it("count for nothing in a size, and keep the list flat", () => {
    expect(allSized(listed)).toBe(false)
    expect(allSized([listed[0]])).toBe(true)
    expect(pickedBytes(listed, new Set([0, 1]))).toBe(100)
    const tree = sharedTree(listed)
    expect(tree.folders).toEqual([])
    expect(tree.files).toEqual([0, 1])
    expect(tree.bytes).toBe(100)
  })
})

describe("sharedLeftOutMessage", () => {
  it("says the files not downloaded are the ones ticked only while they are", () => {
    expect(sharedLeftOutMessage([1, 3], new Set([1, 3]))).toBe(strings.sharedFiles.leftOut(2))
    expect(sharedLeftOutMessage([1, 3], new Set([0, 1, 2, 3]))).toBe(strings.sharedFiles.leftOutCount(2))
  })
})

describe("the type boxes", () => {
  it("groups the files in scope by type, in the boxes' order, leaving out the types with none", () => {
    const mixed = [
      file("Mixed/b.png"),
      file("Mixed/a.mp4"),
      file("Mixed/c.srt"),
      file("Mixed/d.mkv"),
      file("Mixed/e.jpg"),
    ]
    const byType = (scope: number[]) =>
      filesByType(mixed, scope, DEFAULT_FILE_TYPES).map(({ type, files }) => ({ type: type.id, files }))
    expect(byType([0, 1, 2, 3, 4])).toEqual([
      { type: "videos", files: [1, 3] },
      { type: "images", files: [0, 4] },
      { type: "subtitles", files: [2] },
    ])
    expect(byType([1, 3])).toEqual([{ type: "videos", files: [1, 3] }])
  })

  it("says whether a type's files are all ticked, some, or none", () => {
    expect(pickState([1, 3], new Set([1, 3, 4]))).toBe("all")
    expect(pickState([1, 3], new Set([3]))).toBe("some")
    expect(pickState([1, 3], new Set([0]))).toBe("none")
  })
})

describe("Gallery's blocks", () => {
  it("gives each folder its line and each run of its files one block", () => {
    const rows = visibleRows(sharedTree(pack), pack, new Set(["Music"]), null, true)
    expect(
      galleryBlocks(rows).map((block) =>
        block.kind === "folder"
          ? `${block.row.folder.name}/`
          : `${block.depth}: ${block.files.map((file) => file.name).join(", ")}`,
      ),
    ).toEqual(["0: readme.txt", "Art/", "1: cover.png, back.png", "Sketches/", "2: one.png", "Music/"])
  })

  it("is empty when nothing shows", () => {
    expect(galleryBlocks([])).toEqual([])
  })

  it("chunks file blocks for virtualization and flags first/last chunks", () => {
    const rows = visibleRows(sharedTree(pack), pack, new Set(["Music"]), null, true)
    const chunks = chunkGalleryBlocks(galleryBlocks(rows), 1)
    expect(
      chunks.map((entry) =>
        entry.kind === "folder"
          ? `folder:${entry.row.folder.name}`
          : `files:${entry.files[0].name}:${entry.firstChunk}:${entry.lastChunk}`,
      ),
    ).toEqual([
      "files:readme.txt:true:true",
      "folder:Art",
      "files:cover.png:true:false",
      "files:back.png:false:true",
      "folder:Sketches",
      "files:one.png:true:true",
      "folder:Music",
    ])
  })
})

describe("the contents' summary", () => {
  it("counts each type's files, those picked and their sizes, in the boxes' order", () => {
    const files = [
      { path: "Show/E01.mkv", size: 700, picked: true, done: 350 },
      { path: "Show/E01.srt", size: 2, picked: true, done: 2 },
      { path: "Show/E02.mkv", size: 800, picked: false, done: null },
      { path: "Show/E02.srt", size: 3, picked: true, done: 0 },
      { path: "Show/info.nfo", size: 1, picked: false, done: null },
    ]
    expect(typeTotals(files, DEFAULT_FILE_TYPES).map((total) => ({ ...total, type: total.type.id }))).toEqual([
      { type: "videos", files: 2, picked: 1, bytes: 1500, pickedBytes: 700, doneBytes: 350 },
      { type: "documents", files: 1, picked: 0, bytes: 1, pickedBytes: 0, doneBytes: 0 },
      { type: "subtitles", files: 2, picked: 2, bytes: 5, pickedBytes: 5, doneBytes: 2 },
    ])
  })

  it("doesn't say how much is downloaded while a file picked doesn't", () => {
    expect(typeTotals([{ path: "a.mkv", size: 5, picked: true, done: null }], DEFAULT_FILE_TYPES)[0].doneBytes).toBeNull()
    expect(typeTotals([{ path: "a.mkv", size: 5, picked: true }], DEFAULT_FILE_TYPES)[0].doneBytes).toBeNull()
  })

  it("counts the folders under the one every file is in", () => {
    expect(folderCount(pack)).toBe(3)
    expect(folderCount([file("Album/1.flac"), file("Album/2.flac")])).toBe(0)
    expect(folderCount([file("one.iso")])).toBe(0)
  })
})
