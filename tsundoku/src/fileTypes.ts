import type { FileType } from "./bindings/FileType"
import type { PresetOutput } from "./bindings/PresetOutput"
import type { VideoInfo } from "./bindings/VideoInfo"
import fileTypesFile from "../core/src/file_types.json"

/** Settings → File Types as every install starts with them, from the file the core reads them from too
 * (`file_types::default_file_types`), with the cases both sides' tests check. */
export const DEFAULT_FILE_TYPES: readonly FileType[] = fileTypesFile.types

/** The built-in types the UI names in code: their IDs stay the same when they're renamed (`file_types` in the core). */
export const VIDEOS = "videos"
export const IMAGES = "images"
export const ARCHIVES = "archives"
export const MIXED = "mixed"
export const OTHER = "other"

/** Whether a type is Mixed or Other, which can't be removed and hold no extensions (`file_types::is_fixed`). */
export function isFixedType(id: string): boolean {
  return id === MIXED || id === OTHER
}

/** An extension as a type holds it: without spaces around it or dots before it, in lowercase
 * (`file_types::normalized_extension`). */
export function normalizedExtension(text: string): string {
  return text.trim().replace(/^\.+/, "").trim().toLowerCase()
}

/** A name's extension, in lowercase, from its last dot; null for one without, or that starts with it (".hidden"). */
function extensionOf(path: string): string | null {
  const name = path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1)
  const dot = name.lastIndexOf(".")
  return dot > 0 && dot < name.length - 1 ? name.slice(dot + 1).toLowerCase() : null
}

/** A type by its ID: undefined for one not in the list (removed since). */
export function findType(types: readonly FileType[], id: string): FileType | undefined {
  return types.find((type) => type.id === id)
}

/** A file's type by its name's extension, as an ID: the type listing it, else Archives for a split archive's part
 * (".001", ".r00") while Archives is a type, else Other (`file_types::type_of_file`). */
export function typeOfFile(types: readonly FileType[], path: string): string {
  const extension = extensionOf(path)
  if (extension === null) return OTHER
  const holder = types.find((type) => type.extensions.includes(extension))
  if (holder) return holder.id
  if (/^(r\d{2}|\d{3})$/.test(extension) && findType(types, ARCHIVES)) return ARCHIVES
  return OTHER
}

/** A built-in's ID, or Other's when the person removed it. */
function presentOrOther(types: readonly FileType[], id: string): string {
  return findType(types, id) ? id : OTHER
}

/** The extension a preset's file gets (`file_types::preset_extension`). */
export function presetExtension(output: PresetOutput): string {
  if (output.kind === "ask") return "mp4"
  if (output.kind === "video") return output.container === "mkv" ? "mkv" : "mp4"
  return output.format === "original" ? "m4a" : output.format
}

/** The type of most of `files` (each a type's ID and its size, null when not known), as the core decides it
 * (`file_types::most_of`): leaving out the types that don't decide unless nothing else is there, the type holding at
 * least half of the bytes (an empty file counting for one), or of the files when a size isn't known, the one listed
 * first on a tie; Mixed when none does, Other without files. */
export function mostOf(types: readonly FileType[], files: readonly (readonly [string, number | null])[]): string {
  if (files.length === 0) return OTHER
  const decides = (id: string) => findType(types, id)?.decidesKind ?? true
  const deciding = files.filter(([id]) => decides(id))
  const counted = deciding.length > 0 ? deciding : files
  const byBytes = counted.every(([, size]) => size !== null)
  const weight = (size: number | null) => (byBytes ? Math.max(size ?? 0, 1) : 1)
  const total = counted.reduce((sum, [, size]) => sum + weight(size), 0)
  let best: { id: string; held: number } | null = null
  for (const type of types) {
    const held = counted.filter(([id]) => id === type.id).reduce((sum, [, size]) => sum + weight(size), 0)
    if (held > 0 && (best === null || held > best.held)) best = { id: type.id, held }
  }
  return best && best.held * 2 >= total ? best.id : MIXED
}

/** What a download holds, as a type's ID, as the core decides it for the rules' Kind and `{kind}`
 * (`file_types::content_type`): a torrent's, a file host's or a post's files picked, a video site's preset, mp4 before
 * its preset is known. */
export function contentType(types: readonly FileType[], video: VideoInfo, output: PresetOutput | null): string {
  if (video.files) {
    const shared = video.sharedFiles ?? []
    if (shared.length === 0) return typeOfFile(types, video.title)
    const anyPicked = shared.some((file) => file.picked)
    return mostOf(
      types,
      shared.filter((file) => file.picked || !anyPicked).map((file) => [typeOfFile(types, file.path), file.size]),
    )
  }
  if (video.post) {
    const postFiles = video.postFiles ?? []
    if (postFiles.length === 0) {
      const counted: [string, number][] = [
        [presentOrOther(types, IMAGES), video.post.images],
        [presentOrOther(types, VIDEOS), video.post.videos],
        [OTHER, video.post.others],
      ]
      return mostOf(
        types,
        counted.flatMap(([id, count]) => Array.from({ length: count }, () => [id, null] as const)),
      )
    }
    const anyPicked = postFiles.some((file) => file.picked)
    return mostOf(
      types,
      postFiles
        .filter((file) => file.picked || !anyPicked)
        .map((file) => [
          file.name
            ? typeOfFile(types, file.name)
            : presentOrOther(types, file.video ? VIDEOS : IMAGES),
          file.size ?? null,
        ]),
    )
  }
  if (video.site === "torrent") return OTHER
  const extension = output ? presetExtension(output) : "mp4"
  return types.find((type) => type.extensions.includes(extension))?.id ?? OTHER
}

/** A type's name by its ID, or `fallback` for one not in the list. */
export function typeName(types: readonly FileType[], id: string, fallback: string): string {
  return findType(types, id)?.name ?? fallback
}

/** The types with `index`'s extensions set to `values`, normalized (`normalizedExtension`), each once; one another type
 * held moves here, and is listed in `moved` with the type it was taken from. */
export function withExtensions(
  types: readonly FileType[],
  index: number,
  values: readonly string[],
): { types: FileType[]; moved: { extension: string; from: string }[] } {
  const extensions = [...new Set(values.map(normalizedExtension).filter((extension) => extension !== ""))]
  const moved: { extension: string; from: string }[] = []
  const next = types.map((type, at) => {
    if (at === index) return { ...type, extensions }
    const kept = type.extensions.filter((extension) => !extensions.includes(extension))
    for (const extension of type.extensions) {
      if (!kept.includes(extension)) moved.push({ extension, from: type.name })
    }
    return kept.length === type.extensions.length ? type : { ...type, extensions: kept }
  })
  return { types: next, moved }
}

/** The types with the one at `index` moved one place up (-1) or down (1). */
export function withTypeMoved(types: readonly FileType[], index: number, by: -1 | 1): FileType[] {
  const to = index + by
  if (to < 0 || to >= types.length) return [...types]
  const next = [...types]
  ;[next[index], next[to]] = [next[to], next[index]]
  return next
}

/** The types without the one at `index`, unless it's Mixed or Other. */
export function withTypeRemoved(types: readonly FileType[], index: number): FileType[] {
  return isFixedType(types[index].id) ? [...types] : types.filter((_, at) => at !== index)
}

/** The types with a new one named `name`, without extensions, before Mixed and Other: saving gives it its ID. */
export function withNewType(types: readonly FileType[], name: string): FileType[] {
  const firstFixed = types.findIndex((type) => isFixedType(type.id))
  const at = firstFixed < 0 ? types.length : firstFixed
  return [...types.slice(0, at), { id: "", name, extensions: [], decidesKind: true }, ...types.slice(at)]
}
