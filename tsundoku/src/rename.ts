import type { HistoryVideo } from "./bindings/HistoryVideo"
import type { PendingLink } from "./bindings/PendingLink"
import type { QueueItem } from "./bindings/QueueItem"
import type { Torrent } from "./bindings/Torrent"
import type { VideoInfo } from "./bindings/VideoInfo"
import { strings } from "./strings"

export type RenameKind = "file" | "folder"

export interface RenameTarget {
  kind: RenameKind
  currentName: string
  /** Empty for folders and extensionless files; includes leading dot (e.g. ".mkv", ".tar.gz") for single files. */
  extension: string
  /** Optional guidance shown under the input (for example queued renames while downloading). */
  note?: string
}

const COMPOUND_EXTENSIONS = [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst"] as const
const FORBIDDEN_CHARACTERS = /[<>:"/\\|?*]/
const WINDOWS_RESERVED_NAMES = new Set([
  "CON",
  "PRN",
  "AUX",
  "NUL",
  "COM1",
  "COM2",
  "COM3",
  "COM4",
  "COM5",
  "COM6",
  "COM7",
  "COM8",
  "COM9",
  "LPT1",
  "LPT2",
  "LPT3",
  "LPT4",
  "LPT5",
  "LPT6",
  "LPT7",
  "LPT8",
  "LPT9",
])
const MAX_NAME_CHARS = 200

/** Extracts the leaf filename from a path that may contain `/` or `\`. */
function leafName(path: string): string {
  const normalized = path.replaceAll("\\", "/")
  const slash = normalized.lastIndexOf("/")
  return slash >= 0 ? normalized.slice(slash + 1) : normalized
}

/** Splits a filename into `[stem, extension]` while keeping compound `.tar.*` extensions intact. */
export function splitStemAndExtension(fileName: string): [string, string] {
  const leaf = leafName(fileName)
  const lower = leaf.toLowerCase()
  for (const compound of COMPOUND_EXTENSIONS) {
    if (lower.endsWith(compound) && leaf.length > compound.length) {
      const splitAt = leaf.length - compound.length
      return [leaf.slice(0, splitAt), leaf.slice(splitAt)]
    }
  }
  const dot = leaf.lastIndexOf(".")
  if (dot > 0 && dot < leaf.length - 1) {
    return [leaf.slice(0, dot), leaf.slice(dot)]
  }
  return [leaf, ""]
}

/** Validates a file stem or folder name using the same Windows path rules as the Rust core. */
export function validateRenameInput(raw: string): string | null {
  const text = strings.rename.validation
  const trimmed = raw.trim()
  if (trimmed.length === 0) return text.empty
  if (trimmed === "." || trimmed === "..") return text.dots
  if (trimmed.endsWith(".")) return text.trailingDot
  if (Array.from(trimmed).length > MAX_NAME_CHARS) return text.tooLong(MAX_NAME_CHARS)
  for (const ch of trimmed) {
    if (ch.charCodeAt(0) <= 0x1f || FORBIDDEN_CHARACTERS.test(ch)) {
      return text.forbidden
    }
  }
  const stem = (trimmed.split(".")[0] ?? trimmed).toUpperCase()
  if (WINDOWS_RESERVED_NAMES.has(stem)) {
    return text.reserved(stem)
  }
  return null
}

function pickedFileCount(video: VideoInfo): number | null {
  const postPicked = video.postFiles?.filter((file) => file.picked).length ?? 0
  if (postPicked > 0) return postPicked
  if (video.post) {
    return video.post.images + video.post.videos + video.post.others
  }
  const sharedPicked = video.sharedFiles?.filter((file) => file.picked).length ?? 0
  if (sharedPicked > 0) return sharedPicked
  if (video.files) return video.files.count
  return null
}

function isMultiFileVideo(video: VideoInfo): boolean {
  const count = pickedFileCount(video)
  return count !== null && count > 1
}

export function pendingRenameTarget(link: PendingLink): RenameTarget | null {
  if (link.state === "needsPicking") return null
  const preview = link.preview
  if (!preview || preview.inQueue) return null
  const { video } = preview
  if (isMultiFileVideo(video)) {
    return { kind: "folder", currentName: link.customName ?? video.title, extension: "" }
  }
  const [stem, extension] =
    video.direct || (video.files?.count ?? 0) === 1
      ? splitStemAndExtension(video.title)
      : [link.customName ?? video.title, ""]
  return {
    kind: "file",
    currentName: link.customName ?? stem,
    extension,
  }
}

export function queueRenameTarget(item: QueueItem): RenameTarget {
  const multi = isMultiFileVideo(item.video)
  const note = item.state === "running" ? strings.rename.willApplyOnFinish : undefined
  if (multi) {
    return {
      kind: "folder",
      currentName: item.customName ?? item.video.title,
      extension: "",
      note,
    }
  }
  if (item.state === "done" && item.result) {
    const [, extension] = splitStemAndExtension(item.result.filePath)
    return {
      kind: "file",
      currentName: item.customName ?? item.video.title,
      extension,
      note,
    }
  }
  if (item.video.direct || (item.video.files?.count ?? 0) === 1) {
    const [stem, extension] = splitStemAndExtension(item.video.title)
    return {
      kind: "file",
      currentName: item.customName ?? stem,
      extension,
      note,
    }
  }
  return {
    kind: "file",
    currentName: item.customName ?? item.video.title,
    extension: "",
    note,
  }
}

export function historyRenameTarget(video: HistoryVideo): RenameTarget | null {
  if (!video.lastDownload.fileExists) return null
  if (video.lastDownload.fileCount > 1) {
    return {
      kind: "folder",
      currentName: video.title,
      extension: "",
    }
  }
  const [, extension] = splitStemAndExtension(video.lastDownload.filePath)
  return {
    kind: "file",
    currentName: video.title,
    extension,
  }
}

export function torrentRenameTarget(torrent: Torrent): RenameTarget | null {
  if (torrent.state === "gettingFileList" || torrent.state === "moving" || !torrent.video) {
    return null
  }
  const count = torrent.video.files?.count ?? 0
  if (count > 1) {
    return {
      kind: "folder",
      currentName: torrent.customName ?? torrent.name ?? torrent.video.title,
      extension: "",
    }
  }
  const fallback = torrent.name ?? torrent.video.title
  const singlePath = torrent.video.sharedFiles?.[0]?.path ?? fallback
  const [, extension] = splitStemAndExtension(singlePath)
  const [stem] = splitStemAndExtension(fallback)
  return {
    kind: "file",
    currentName: torrent.customName ?? stem,
    extension,
  }
}
