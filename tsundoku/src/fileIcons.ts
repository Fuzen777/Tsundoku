import { Archive, AudioLines, BookOpen, Captions, Disc3, File, Film, Images, type LucideIcon } from "lucide-react"
import { fileTypeOf, isDiscImage, type FileType } from "./sharedFiles"

/** Each type of file's icon, as a torrent's tile, a file's card and the details panel's summary show it (DESIGN.md →
 * layout 13). */
export const FILE_TYPE_ICONS: Record<FileType, LucideIcon> = {
  videos: Film,
  audio: AudioLines,
  images: Images,
  subtitles: Captions,
  archives: Archive,
  documents: BookOpen,
  other: File,
}

/** A disc image's icon: the file types count it as Other, but it shows apart. */
export const DISC_IMAGE_ICON: LucideIcon = Disc3

/** What a file's icon shows: its type, or a disc image. */
export type FileIconKind = FileType | "discImage"

/** Each kind's icon (`fileIconKind`). */
export const FILE_ICONS: Record<FileIconKind, LucideIcon> = { ...FILE_TYPE_ICONS, discImage: DISC_IMAGE_ICON }

/** What a file's icon shows, by its name: its type, or a disc image. */
export function fileIconKind(path: string): FileIconKind {
  const type = fileTypeOf(path)
  return type === "other" && isDiscImage(path) ? "discImage" : type
}
