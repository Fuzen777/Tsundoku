import type { FileType } from "./bindings/FileType"
import type { SharedFile } from "./bindings/SharedFile"
import type { VideoInfo } from "./bindings/VideoInfo"
import { findType, typeOfFile } from "./fileTypes"
import { formatBytes } from "./format"
import { strings } from "./strings"

/** Folders start folded in a list of more files than this, so a big folder opens on its outline. */
export const FOLDED_ABOVE = 200

/** A file of the list: where it sits (its folders, then its name, joined with "/"), its size when known, and a post's
 * file's number in the post. A shared folder's files (`SharedFile`) are these, and so are a post's for a post of files
 * (`postListFiles`). */
export interface ListedFile {
  path: string
  size: number | null
  number?: number
  /** The type it's grouped under in place of its name's (`typeTree`), such as a page's supported links. */
  group?: { id: string; name: string }
  /** What its row says in place of a size it doesn't have: a page's file's site or dimensions. */
  detail?: string
}

/** One folder of a shared folder's list, with what's in it in the order the host gave it. */
export interface SharedFolder {
  /** Its path from the list's top, joined with "/": the key it's folded by. "" for the top. */
  path: string
  name: string
  folders: SharedFolder[]
  /** Its own files, by their place in the link's list (`VideoInfo.sharedFiles`). */
  files: number[]
  /** Every file under it, in its folders too. */
  allFiles: number[]
  /** Their size together. */
  bytes: number
}

/** A line of the list as it shows: a folder, open or folded, or a file, `depth` levels in. */
export type SharedRow =
  | { kind: "folder"; folder: SharedFolder; depth: number; open: boolean }
  | { kind: "file"; index: number; name: string; depth: number }

/** A file's path split into its folders and name, without the folder every file is in, when there's one. */
function partsOf(files: readonly ListedFile[]): string[][] {
  const split = files.map((file) => file.path.split("/").filter((part) => part !== ""))
  const top = split[0]?.[0]
  // Every host puts the shared folder's own name first, which the card's title already says: the list starts inside it.
  const oneTop = top !== undefined && split.every((parts) => parts.length > 1 && parts[0] === top)
  return oneTop ? split.map((parts) => parts.slice(1)) : split
}

/** The path a file shows at in the list, from its top: what the filter matches. */
export function shownPaths(files: readonly ListedFile[]): string[] {
  return partsOf(files).map((parts) => parts.join("/"))
}

/** The folders and files of a shared folder's list. Each folder holds its folders first, then its files, each in the
 * order the host gave them. */
export function sharedTree(files: readonly ListedFile[]): SharedFolder {
  const top: SharedFolder = { path: "", name: "", folders: [], files: [], allFiles: [], bytes: 0 }
  const byPath = new Map<string, SharedFolder>([["", top]])
  partsOf(files).forEach((parts, index) => {
    const size = files[index].size ?? 0
    let folder = top
    folder.allFiles.push(index)
    folder.bytes += size
    for (const name of parts.slice(0, -1)) {
      const path = folder.path === "" ? name : `${folder.path}/${name}`
      let inner = byPath.get(path)
      if (!inner) {
        inner = { path, name, folders: [], files: [], allFiles: [], bytes: 0 }
        byPath.set(path, inner)
        folder.folders.push(inner)
      }
      folder = inner
      folder.allFiles.push(index)
      folder.bytes += size
    }
    folder.files.push(index)
  })
  return top
}

/** The files under a folder for each of their types (Settings → File Types), in the types' order, then the groups files
 * name themselves (`ListedFile.group`): Group by Type. */
export function typeTree(files: readonly ListedFile[], types: readonly FileType[]): SharedFolder {
  const top: SharedFolder = { path: "", name: "", folders: [], files: [], allFiles: [], bytes: 0 }
  const byGroup = new Map<string, SharedFolder>()
  const folderOf = (id: string, name: string) => {
    const known = byGroup.get(id)
    if (known) return known
    const folder: SharedFolder = { path: name, name, folders: [], files: [], allFiles: [], bytes: 0 }
    byGroup.set(id, folder)
    return folder
  }
  files.forEach((file, index) => {
    const id = file.group?.id ?? typeOfFile(types, file.path)
    const folder = folderOf(id, findType(types, id)?.name ?? file.group?.name ?? id)
    const size = file.size ?? 0
    folder.files.push(index)
    folder.allFiles.push(index)
    folder.bytes += size
    top.allFiles.push(index)
    top.bytes += size
  })
  const ofTypes = types.flatMap((type) => byGroup.get(type.id) ?? [])
  const others = [...byGroup.values()].filter((folder) => !ofTypes.includes(folder))
  top.folders.push(...ofTypes, ...others)
  return top
}

/** Every folder's path under `folder`, for folding them all. */
export function folderPaths(folder: SharedFolder): string[] {
  return folder.folders.flatMap((inner) => [inner.path, ...folderPaths(inner)])
}

/** The files whose path from the list's top holds `filter`, ignoring case; null when there's nothing to filter by. */
export function matchingFiles(paths: readonly string[], filter: string): Set<number> | null {
  const wanted = filter.trim().toLowerCase()
  if (wanted === "") return null
  const matching = new Set<number>()
  paths.forEach((path, index) => {
    if (path.toLowerCase().includes(wanted)) matching.add(index)
  })
  return matching
}

/** The lines the list shows: open folders' contents under them, folded ones without. While filtering (`matching`),
 * only the files that match, under every folder that holds one, all open. Each folder's folders come before its files,
 * as in List; Gallery takes its files first (`filesFirst`), so a folder's cards sit right under its line. */
export function visibleRows(
  top: SharedFolder,
  files: readonly ListedFile[],
  folded: ReadonlySet<string>,
  matching: ReadonlySet<number> | null,
  filesFirst = false,
): SharedRow[] {
  const rows: SharedRow[] = []
  const nameOf = (index: number) => files[index].path.slice(files[index].path.lastIndexOf("/") + 1)
  const walk = (folder: SharedFolder, depth: number) => {
    const walkFolders = () => {
      for (const inner of folder.folders) {
        if (matching && !inner.allFiles.some((index) => matching.has(index))) continue
        const open = matching !== null || !folded.has(inner.path)
        rows.push({ kind: "folder", folder: inner, depth, open })
        if (open) walk(inner, depth + 1)
      }
    }
    const walkFiles = () => {
      for (const index of folder.files) {
        if (matching && !matching.has(index)) continue
        rows.push({ kind: "file", index, name: nameOf(index), depth })
      }
    }
    if (filesFirst) {
      walkFiles()
      walkFolders()
    } else {
      walkFolders()
      walkFiles()
    }
  }
  walk(top, 0)
  return rows
}

/** What Gallery shows of the lines (`visibleRows` with its files first): each folder's line, and each run of files in
 * one folder as one block of cards. */
export type GalleryBlock =
  | { kind: "folder"; row: Extract<SharedRow, { kind: "folder" }> }
  | { kind: "files"; depth: number; files: { index: number; name: string }[] }

/** The lines grouped for Gallery: a folder's line alone, the files after it together, so its cards share one grid. */
export function galleryBlocks(rows: readonly SharedRow[]): GalleryBlock[] {
  const blocks: GalleryBlock[] = []
  for (const row of rows) {
    if (row.kind === "folder") {
      blocks.push({ kind: "folder", row })
      continue
    }
    const last = blocks.at(-1)
    if (last?.kind === "files" && last.depth === row.depth) last.files.push({ index: row.index, name: row.name })
    else blocks.push({ kind: "files", depth: row.depth, files: [{ index: row.index, name: row.name }] })
  }
  return blocks
}

/** A virtualized entry in Gallery: either one folder header or one chunk of `perBlock` file cards. */
export type ChunkedGalleryEntry =
  | { kind: "folder"; key: string; row: Extract<SharedRow, { kind: "folder" }> }
  | {
      kind: "files"
      key: string
      depth: number
      files: { index: number; name: string }[]
      firstChunk: boolean
      lastChunk: boolean
    }

/** Slices `galleryBlocks` file runs into bounded chunks of `perBlock` for virtualized Gallery rendering. */
export function chunkGalleryBlocks(blocks: readonly GalleryBlock[], perBlock: number): ChunkedGalleryEntry[] {
  const entries: ChunkedGalleryEntry[] = []
  const chunkSize = Math.max(1, perBlock)
  for (const block of blocks) {
    if (block.kind === "folder") {
      entries.push({ kind: "folder", key: `folder:${block.row.folder.path}`, row: block.row })
      continue
    }
    for (let at = 0; at < block.files.length; at += chunkSize) {
      const files = block.files.slice(at, at + chunkSize)
      entries.push({
        kind: "files",
        key: `files:${block.depth}:${files[0].index}:${chunkSize}`,
        depth: block.depth,
        files,
        firstChunk: at === 0,
        lastChunk: at + chunkSize >= block.files.length,
      })
    }
  }
  return entries
}

/** Whether a folder's files are all ticked, some, or none: only those `matching`, while filtering. */
export function folderState(
  folder: SharedFolder,
  picked: ReadonlySet<number>,
  matching: ReadonlySet<number> | null,
): "all" | "some" | "none" {
  return pickState(matching ? folder.allFiles.filter((index) => matching.has(index)) : folder.allFiles, picked)
}

/** `picked` with `files` ticked or unticked. */
export function withFiles(picked: ReadonlySet<number>, files: Iterable<number>, on: boolean): Set<number> {
  const next = new Set(picked)
  for (const index of files) {
    if (on) next.add(index)
    else next.delete(index)
  }
  return next
}

/** The files among `scope` of each type (Settings → File Types, `typeOfFile`), in the types' order, leaving out the
 * types with none. */
export function filesByType(
  files: readonly ListedFile[],
  scope: readonly number[],
  types: readonly FileType[],
): { type: FileType; files: number[] }[] {
  const byType = new Map<string, number[]>()
  for (const index of scope) {
    const type = typeOfFile(types, files[index].path)
    const ofType = byType.get(type)
    if (ofType) ofType.push(index)
    else byType.set(type, [index])
  }
  return types.flatMap((type) => {
    const ofType = byType.get(type.id)
    return ofType ? [{ type, files: ofType }] : []
  })
}

/** A file as a summary counts it: its path, size, whether it's picked, and, for a torrent's, how much of it is
 * downloaded (null while that isn't known). */
export interface CountedFile {
  path: string
  size: number
  picked: boolean
  done?: number | null
}

/** One type's files, as a summary of what's in a folder or a torrent says them. */
export interface TypeTotal {
  type: FileType
  files: number
  picked: number
  bytes: number
  pickedBytes: number
  /** How much of the files picked is downloaded, null while it isn't known for one of them (or none was asked). */
  doneBytes: number | null
}

/** The files of each type, in the types' order, those with none left out: how many, how many picked, and their
 * sizes. */
export function typeTotals(files: readonly CountedFile[], types: readonly FileType[]): TypeTotal[] {
  const byType = new Map<string, TypeTotal>()
  for (const file of files) {
    const id = typeOfFile(types, file.path)
    let total = byType.get(id)
    if (!total) {
      const type = findType(types, id) ?? { id, name: id, extensions: [], decidesKind: true }
      total = { type, files: 0, picked: 0, bytes: 0, pickedBytes: 0, doneBytes: 0 }
      byType.set(id, total)
    }
    total.files += 1
    total.bytes += file.size
    if (!file.picked) continue
    total.picked += 1
    total.pickedBytes += file.size
    const done = file.done ?? null
    total.doneBytes = total.doneBytes === null || done === null ? null : total.doneBytes + done
  }
  return types.flatMap((type) => byType.get(type.id) ?? [])
}

/** How many folders a list of files spreads over, below the one every file is in. */
export function folderCount(files: readonly ListedFile[]): number {
  return folderPaths(sharedTree(files)).length
}

/** Whether `files` are all ticked, some, or none. */
export function pickState(files: readonly number[], picked: ReadonlySet<number>): "all" | "some" | "none" {
  const ticked = files.filter((index) => picked.has(index)).length
  return ticked === 0 ? "none" : ticked === files.length ? "all" : "some"
}

/** The files ticked to start with: those its downloads left out, when they left some out, else every one. */
export function defaultSharedPick(
  files: readonly SharedFile[],
  leftOut: readonly number[] | null | undefined,
): Set<number> {
  return new Set(leftOut && leftOut.length > 0 ? leftOut : files.map((_, index) => index))
}

/** The files a shared folder's download takes now, as its files say (`SharedFile.picked`). */
export function sharedPickedOf(files: readonly SharedFile[]): Set<number> {
  const picked = new Set<number>()
  files.forEach((file, index) => {
    if (file.picked) picked.add(index)
  })
  return picked
}

/** The shared folder with only the `picked` files taken, to download. */
export function withSharedPicked(video: VideoInfo, picked: ReadonlySet<number>): VideoInfo {
  return { ...video, sharedFiles: video.sharedFiles?.map((file, index) => ({ ...file, picked: picked.has(index) })) }
}

/** Whether two picks tick the same files. */
export function sameFiles(first: ReadonlySet<number>, second: ReadonlySet<number>): boolean {
  if (first.size !== second.size) return false
  for (const index of first) if (!second.has(index)) return false
  return true
}

/** The size of the `picked` files together, those whose size isn't known counting for nothing. */
export function pickedBytes(files: readonly ListedFile[], picked: ReadonlySet<number>): number {
  let bytes = 0
  for (const index of picked) bytes += files[index]?.size ?? 0
  return bytes
}

/** Whether every file's size is known, so the list can say what the files ticked weigh. */
export function allSized(files: readonly ListedFile[]): boolean {
  return files.every((file) => file.size !== null)
}

/** What a folder downloaded before says over its list: how many files it didn't take, and, while they're the ones
 * ticked, that downloading again gets just those. */
export function sharedLeftOutMessage(leftOut: readonly number[], picked: ReadonlySet<number>): string {
  return sameFiles(new Set(leftOut), picked)
    ? strings.sharedFiles.leftOut(leftOut.length)
    : strings.sharedFiles.leftOutCount(leftOut.length)
}

/** "12 of 340 files, 1.2 GB" for a shared folder whose download leaves some files out; null when it takes them all,
 * or the link lists no files. */
export function sharedPickSummary(video: VideoInfo): string | null {
  const files = video.sharedFiles ?? []
  const picked = sharedPickedOf(files)
  return picked.size < files.length
    ? strings.sharedFiles.summary(picked.size, files.length, formatBytes(pickedBytes(files, picked)))
    : null
}
