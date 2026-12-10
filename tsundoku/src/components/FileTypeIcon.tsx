import { createElement } from "react"
import type { LucideProps } from "lucide-react"
import { fileTypeIcon } from "../fileIcons"

/** A file type's icon, by its ID (`fileTypeIcon`): a built-in's own, else the plain file's. */
export function FileTypeIcon({ id, ...props }: { id: string } & LucideProps) {
  return createElement(fileTypeIcon(id), props)
}
