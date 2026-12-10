import type { Torrent } from "./bindings/Torrent"
import type { MenuItem } from "./components/Menu"
import { useCopy, type CopiedMessages } from "./copyLink"
import { strings } from "./strings"
import { torrentFolder, trackerCopies } from "./torrents"

/** A copy action: its label, and what its toast says. */
type CopyText = CopiedMessages & { label: string }

/**
 * A torrent's Copy list, as far as it's known: its magnet link (a .torrent file's written from its hashes, name and
 * trackers), its name, its v1 and v2 info hashes, its folder, and its trackers' addresses and names. Its right-click
 * menu has it as the Copy submenu, and the Copy button on its row and in the details panel opens it.
 */
export function useTorrentCopies(torrent: Torrent): MenuItem[] {
  const copy = useCopy()
  const text = strings.torrents.copy
  const { urls, names } = trackerCopies(torrent.trackers)
  const item = (copyText: CopyText, value: string | null): MenuItem[] =>
    value ? [{ label: copyText.label, onSelect: () => copy(value, copyText) }] : []
  return [
    ...item(text.magnetLink, torrent.magnetLink),
    ...item(text.name, torrent.name),
    ...item(text.v1Hash, torrent.v1Hash),
    ...item(text.v2Hash, torrent.v2Hash),
    ...item(text.folderPath, torrentFolder(torrent)),
    ...(urls.length > 0
      ? [
          ...item(text.trackerUrls(urls.length), urls.join("\n")),
          ...item(text.trackerNames(names.length), names.join("\n")),
        ]
      : []),
  ]
}
