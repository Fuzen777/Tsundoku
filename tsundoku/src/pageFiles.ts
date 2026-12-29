import type { PageItem } from "./bindings/PageItem"
import type { ListedFile } from "./sharedFiles"
import { strings } from "./strings"

/** The group of a page's supported links, as the core names it (`page_files::LINKS`). */
const LINKS = "links"

/** A page's items as the shared files list shows them: each under the type the core gave it, with its dimensions or
 * where it is in place of a size, which only downloading it tells. */
export function pageListFiles(items: readonly PageItem[]): ListedFile[] {
  return items.map(({ name, group, site, width, height }) => ({
    // A link's words may hold a slash, which the list would take for a folder.
    path: name.replaceAll("/", "∕"),
    size: null,
    group: { id: group, name: group === LINKS ? strings.pageFiles.supportedLinks : group },
    detail: width && height ? strings.pageFiles.dimensions(width, height) : site,
  }))
}
