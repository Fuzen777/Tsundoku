import { describe, expect, it } from "vitest"
import type { FileType } from "./bindings/FileType"
import type { PresetOutput } from "./bindings/PresetOutput"
import type { VideoInfo } from "./bindings/VideoInfo"
import fileTypesFile from "../core/src/file_types.json"
import { contentType, DEFAULT_FILE_TYPES, IMAGES, MIXED, presetExtension, typeOfFile } from "./fileTypes"

/** A list of types the shared cases name, as the core's tests build it. */
function typesNamed(name: string | undefined): FileType[] {
  const types = DEFAULT_FILE_TYPES.map((type) => ({ ...type, extensions: [...type.extensions] }))
  if (name === "comics") {
    for (const type of types) type.extensions = type.extensions.filter((ext) => ext !== "cbz" && ext !== "cbr")
    types.splice(
      types.findIndex((type) => type.id === MIXED),
      0,
      { id: "custom-1", name: "Comics", extensions: ["cbz", "cbr"], decidesKind: true },
    )
  }
  if (name === "withoutImages") return types.filter((type) => type.id !== IMAGES)
  return types
}

interface KindCase {
  about: string
  source: string
  title?: string
  types?: string
  files?: (string | number | boolean)[][]
  postFiles?: { video: boolean; name?: string; size?: number; picked?: boolean }[]
  counts?: { images: number; videos: number; others: number }
  output?: unknown
  expect: string
}

function videoOf(test: KindCase): VideoInfo {
  const video: VideoInfo = {
    site: test.source === "torrent" ? "torrent" : "youtube",
    siteName: "",
    videoId: "x",
    url: "https://example.com/x",
    title: test.title ?? "",
    uploader: null,
    durationSeconds: null,
    uploadDate: null,
    thumbnailUrl: null,
    bestHeight: null,
    post: null,
    files: null,
  }
  if (test.source === "torrent" || test.source === "fileHost") {
    const files = test.files ?? []
    video.sharedFiles = files.map(([path, size, picked]) => ({
      path: String(path),
      size: Number(size),
      picked: Boolean(picked),
    }))
    video.files = { count: Math.max(files.length, 1), bytes: 0 }
  }
  if (test.source === "post") {
    video.post = test.counts ?? { images: 0, videos: 0, others: 0 }
    video.postFiles = (test.postFiles ?? []).map((file, index) => ({
      number: index + 1,
      video: file.video,
      thumbnailUrl: null,
      picked: file.picked ?? true,
      name: file.name,
      size: file.size,
    }))
  }
  return video
}

describe("file types", () => {
  it("are the core's", () => {
    expect(DEFAULT_FILE_TYPES.map((type) => type.id)).toEqual([
      "videos",
      "images",
      "audio",
      "archives",
      "discImages",
      "documents",
      "programs",
      "subtitles",
      "mixed",
      "other",
    ])
  })

  it.each(fileTypesFile.fileCases)("finds $path's type by its extension", ({ path, expect: wanted }) => {
    expect(typeOfFile(DEFAULT_FILE_TYPES, path)).toBe(wanted)
  })

  it.each(fileTypesFile.kindCases as KindCase[])("decides a download's kind: $about", (test) => {
    const output = test.source === "media" ? (test.output as PresetOutput) : null
    expect(contentType(typesNamed(test.types), videoOf(test), output)).toBe(test.expect)
  })

  it("maps Ask Every Time preset output to default mp4 extension", () => {
    expect(presetExtension({ kind: "ask" })).toBe("mp4")
  })
})
