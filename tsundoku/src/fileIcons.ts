import {
  AppWindow,
  Archive,
  AudioLines,
  BookOpen,
  Captions,
  Disc3,
  File,
  Film,
  Images,
  Layers,
  type LucideIcon,
} from "lucide-react"
import type { FileType } from "./bindings/FileType"
import { typeOfFile } from "./fileTypes"

/** The built-in file types' icons, by their IDs, as a torrent's tile, a file's card and the details panel's summary
 * show them (DESIGN.md → layout 13). A type the person added has the plain file's. */
const BUILT_IN_ICONS: Readonly<Record<string, LucideIcon>> = {
  videos: Film,
  images: Images,
  audio: AudioLines,
  archives: Archive,
  discImages: Disc3,
  documents: BookOpen,
  programs: AppWindow,
  subtitles: Captions,
  mixed: Layers,
  other: File,
}

/** A file type's icon, by its ID: a built-in's own, else the plain file's. */
export function fileTypeIcon(id: string): LucideIcon {
  return BUILT_IN_ICONS[id] ?? File
}

/** A file's icon, by its name's type. */
export function fileIcon(types: readonly FileType[], path: string): LucideIcon {
  return fileTypeIcon(typeOfFile(types, path))
}
