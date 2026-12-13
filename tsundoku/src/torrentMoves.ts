import { FolderPen, FolderTree, Undo2 } from "lucide-react"
import { pickFolder, setTorrentFolder, setTorrentRule } from "./api"
import type { Torrent } from "./bindings/Torrent"
import type { ContextMenuItem } from "./components/ContextMenu"
import type { MenuItem } from "./components/Menu"
import { useFolderRules, useRuleLabel } from "./queries"
import { ruleChoices } from "./ruleChoices"
import { strings } from "./strings"
import { canMoveFiles, torrentFolder } from "./torrents"

/** Runs an action of a torrent's, showing why it failed where its caller shows errors. */
export type TorrentAct = (action: () => Promise<unknown>) => void

/** Changing a started torrent's folder or rule, its files following (the core's `relocating`): what its right-click
 * menu and its details panel offer. Change Folder… picks one in Windows' dialog, starting where its files are; Apply a
 * Rule… lists the rules as the destination line does; Use the Usual Folder and Use the Matching Rules drop either. */
export interface TorrentMoves {
  /** Whether they apply now (`canMoveFiles`). */
  movable: boolean
  chooseFolder: () => void
  /** Apply a Rule…'s list, null until the rules are read. */
  rules: MenuItem[] | null
  usualFolder: (() => void) | null
  matchingRules: (() => void) | null
  /** Them all, for a right-click menu: none while they don't apply. */
  menuItems: ContextMenuItem[]
}

export function useTorrentMoves(torrent: Torrent, act: TorrentAct): TorrentMoves {
  const { data: rules } = useFolderRules()
  const ruleLabel = useRuleLabel()
  const movable = canMoveFiles(torrent)
  const text = strings.preview
  const chooseFolder = () => {
    void pickFolder(strings.torrents.moveTitle, torrentFolder(torrent) ?? undefined).then((folder) => {
      if (folder) act(() => setTorrentFolder(torrent.id, folder))
    })
  }
  const ruleItems = rules
    ? ruleChoices(rules, ruleLabel, (ruleId) => act(() => setTorrentRule(torrent.id, ruleId)), {
        prioritizeTorrents: true,
      })
    : null
  const usualFolder = torrent.folder ? () => act(() => setTorrentFolder(torrent.id, null)) : null
  const matchingRules = torrent.ruleId ? () => act(() => setTorrentRule(torrent.id, null)) : null
  const menuItems: ContextMenuItem[] = movable
    ? [
        { label: text.chooseFolder, icon: FolderPen, onSelect: chooseFolder },
        ...(ruleItems && ruleItems.length > 0 ? [{ label: text.applyRule, icon: FolderTree, items: ruleItems }] : []),
        ...(usualFolder ? [{ label: text.usualFolder, icon: Undo2, onSelect: usualFolder }] : []),
        ...(matchingRules ? [{ label: text.matchingRules, icon: Undo2, onSelect: matchingRules }] : []),
      ]
    : []
  return { movable, chooseFolder, rules: ruleItems, usualFolder, matchingRules, menuItems }
}
