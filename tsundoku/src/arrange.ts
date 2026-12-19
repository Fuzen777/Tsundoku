import type { Chapter } from "./chapters"
import type { Destination } from "./bindings/Destination"
import type { FolderFrom } from "./bindings/FolderFrom"
import type { FolderRule } from "./bindings/FolderRule"
import type { ListArrangement } from "./bindings/ListArrangement"
import type { ListGroup } from "./bindings/ListGroup"
import type { ListSort } from "./bindings/ListSort"
import { strings } from "./strings"
import { ruleLabel } from "./views/rules/ruleLabels"

/*
  Grouping and sorting the Pending and Queue views' lists, as each view's toolbar chose (ListArrangement, saved in
  settings.json). Each view says what an item's title, site… are and which group it falls in; this does the rest. The
  Torrents view sorts by keys of its own (`sortedBy`, `torrentList.ts`), then groups the same way (`groupSortedNested`).
*/

/** The Pending and Downloads views' groupings and sorts, in their toolbars' order. */
export const LIST_GROUPS: readonly ListGroup[] = ["none", "site", "destination", "rule"]
export const LIST_SORTS: readonly { value: ListSort; label: string }[] = (
  ["added", "title", "uploader", "site"] as const
).map((sort) => ({ value: sort, label: strings.lists.sorts[sort] }))

/** A list as it's stored: ungrouped, oldest first. Shown until the saved arrangement is read. */
export const STORED_ORDER: ListArrangement = { group: "none", byStatus: false, sort: "added", descending: false }

/** What sorting needs to know about an item. */
export interface SortFacts {
  /** The order items were added in, which breaks ties. */
  id: number
  /** In seconds since 1970. */
  addedAt: number
  title: string
  uploader: string | null
  /** The site as people know it ("youtube.com"), or null while it isn't known. */
  site: string | null
}

/** The group an item falls in. Groups come in `rank` order, then by label; items of one group share its `key`. */
export interface GroupPlace {
  key: string
  label: string
  rank: number
  /** The label is a folder's path, shown with a folder icon. */
  folder?: boolean
  /** Raw folder path preserved for folder groups (such as Picked Folder) without formatted labels. */
  folderPath?: string
  /** What the sidebar calls it, when the label is long: a folder's own name, a rule's name. */
  chapter?: string
}

export interface ItemGroup<Item> extends GroupPlace {
  items: Item[]
  /** Within a status's group, the items grouped again by the list's other grouping. */
  subgroups?: ItemGroup<Item>[]
}

/** An item in no group of the second grouping, such as a link not read yet when grouping by site: shown under its
 * status's heading without one of its own. */
export const NO_GROUP: GroupPlace = { key: "", label: "", rank: -1 }

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" })

/**
 * Sorts the items, then splits them into groups, in the order the items come in within each. Missing values (an
 * uploader not given, a site not known yet) come last whichever the direction, and ties go by when items were added,
 * in the same direction. Ungrouped (`groupOf` null), the list is one group with an empty key and label.
 */
export function arrange<Item>(
  items: readonly Item[],
  arrangement: ListArrangement,
  factsOf: (item: Item) => SortFacts,
  groupOf: ((item: Item) => GroupPlace) | null,
): ItemGroup<Item>[] {
  return groupSorted(sortedBy(items, arrangement.descending, factsKey(factsOf, arrangement.sort)), groupOf)
}

/**
 * Arranges the items as `arrange` does, grouped first by `statusOf` when given, then by `groupOf` within each of
 * those groups (or alone, without `statusOf`).
 */
export function arrangeNested<Item>(
  items: readonly Item[],
  arrangement: ListArrangement,
  factsOf: (item: Item) => SortFacts,
  statusOf: ((item: Item) => GroupPlace) | null,
  groupOf: ((item: Item) => GroupPlace) | null,
): ItemGroup<Item>[] {
  const sorted = sortedBy(items, arrangement.descending, factsKey(factsOf, arrangement.sort))
  return groupSortedNested(sorted, statusOf, groupOf)
}

/** Where an item comes in a sorted list: its value for the sort picked, null when it has none, and the order it was
 * added in, which breaks ties. */
export interface SortKey {
  value: string | number | null
  id: number
}

/**
 * The items sorted by their keys: numbers as numbers, text as people read it ("Part 2" before "Part 10"). Missing
 * values come last whichever the direction, and ties go by the order items were added, in the same direction.
 */
export function sortedBy<Item>(items: readonly Item[], descending: boolean, keyOf: (item: Item) => SortKey): Item[] {
  const direction = descending ? -1 : 1
  return items
    .map((item) => ({ item, key: keyOf(item) }))
    .sort((first, second) => {
      const firstValue = first.key.value
      const secondValue = second.key.value
      if (firstValue === null || secondValue === null) {
        if (firstValue !== secondValue) return firstValue === null ? 1 : -1
      } else {
        const order = compareValues(firstValue, secondValue)
        if (order !== 0) return order * direction
      }
      return (first.key.id - second.key.id) * direction
    })
    .map(({ item }) => item)
}

/** Sorted items split into groups, in the order they come in within each. Ungrouped (`groupOf` null), the list is one
 * group with an empty key and label. */
export function groupSorted<Item>(
  sorted: readonly Item[],
  groupOf: ((item: Item) => GroupPlace) | null,
): ItemGroup<Item>[] {
  if (!groupOf) return [{ key: "", label: "", rank: 0, items: [...sorted] }]
  const groups = new Map<string, ItemGroup<Item>>()
  for (const item of sorted) {
    const place = groupOf(item)
    const group = groups.get(place.key)
    if (group) group.items.push(item)
    else groups.set(place.key, { ...place, items: [item] })
  }
  return [...groups.values()].sort(
    (first, second) => first.rank - second.rank || collator.compare(first.label, second.label),
  )
}

/** Sorted items grouped first by `statusOf` when given, then by `groupOf` within each of those groups (or alone,
 * without `statusOf`). */
export function groupSortedNested<Item>(
  sorted: readonly Item[],
  statusOf: ((item: Item) => GroupPlace) | null,
  groupOf: ((item: Item) => GroupPlace) | null,
): ItemGroup<Item>[] {
  if (!statusOf) return groupSorted(sorted, groupOf)
  const byStatus = groupSorted(sorted, statusOf)
  if (!groupOf) return byStatus
  return byStatus.map((group) => ({ ...group, subgroups: groupSorted(group.items, groupOf) }))
}

/** An item's key for one of the Pending and Downloads views' sorts, from what sorting needs to know of it. */
function factsKey<Item>(factsOf: (item: Item) => SortFacts, sort: ListSort): (item: Item) => SortKey {
  return (item) => {
    const facts = factsOf(item)
    return { value: sortValue(facts, sort), id: facts.id }
  }
}

/** Items that came from one source, such as the downloads picked from one channel, kept together in a list. */
export interface ItemBundle<Item> {
  key: string
  items: Item[]
}

/** One entry of a list: an item on its own, or a bundle of items from one source. */
export type ListEntry<Item> = { item: Item; bundle?: undefined } | { bundle: ItemBundle<Item>; item?: undefined }

/** The bundles two or more of the items share. An item whose bundle holds no other is better shown on its own. */
export function sharedBundles<Item>(items: readonly Item[], bundleOf: (item: Item) => string | null): Set<string> {
  const seen = new Set<string>()
  const shared = new Set<string>()
  for (const item of items) {
    const key = bundleOf(item)
    if (key === null) continue
    if (seen.has(key)) shared.add(key)
    else seen.add(key)
  }
  return shared
}

/**
 * Gathers the items of each bundle (`bundleOf`, null for none) where the first of them comes, keeping their order, so a
 * source's items stay together whatever the sort, and the rest keep their places.
 */
export function bundled<Item>(items: readonly Item[], bundleOf: (item: Item) => string | null): ListEntry<Item>[] {
  const entries: ListEntry<Item>[] = []
  const bundles = new Map<string, ItemBundle<Item>>()
  for (const item of items) {
    const key = bundleOf(item)
    if (key === null) {
      entries.push({ item })
      continue
    }
    const bundle = bundles.get(key)
    if (bundle) bundle.items.push(item)
    else {
      const added = { key, items: [item] }
      bundles.set(key, added)
      entries.push({ bundle: added })
    }
  }
  return entries
}

/**
 * The part of a rule's folder that doesn't change from one download to the next: the folders before the first one
 * with a placeholder, joined to the download folder when it isn't a full path. `Downloads\{site}` gives `Downloads`.
 */
export function fixedFolder(template: string, downloadFolder: string): string {
  const network = template.startsWith("\\\\")
  const parts = (network ? template.slice(2) : template).split(/[\\/]/)
  const placeholder = parts.findIndex((part) => /\{[^{}]+\}/.test(part))
  const fixed = (placeholder === -1 ? parts : parts.slice(0, placeholder)).filter(Boolean)
  const joined = (network ? "\\\\" : "") + fixed.join("\\")
  if (network || /^[A-Za-z]:/.test(template)) return joined || template
  return joined ? `${downloadFolder.replace(/[\\/]+$/, "")}\\${joined}` : downloadFolder
}

function sortValue(facts: SortFacts, sort: ListSort): string | number | null {
  switch (sort) {
    case "added":
      return facts.addedAt
    case "title":
      return facts.title
    case "uploader":
      return facts.uploader
    case "site":
      return facts.site
  }
}

function compareValues(first: string | number, second: string | number): number {
  if (typeof first === "number" && typeof second === "number") return first - second
  return collator.compare(String(first), String(second))
}

/** The groups holding the first `count` items, the last of them cut short: a long list shown a page at a time. */
export function firstItems<Item>(groups: readonly ItemGroup<Item>[], count: number): ItemGroup<Item>[] {
  const shown: ItemGroup<Item>[] = []
  let left = count
  for (const group of groups) {
    if (left <= 0) break
    if (group.items.length <= left) shown.push(group)
    else
      shown.push({
        ...group,
        items: group.items.slice(0, left),
        subgroups: group.subgroups && firstItems(group.subgroups, left),
      })
    left -= group.items.length
  }
  return shown
}

/** The group of a folder. Windows doesn't tell letter case apart in paths, so neither do the groups. */
export function folderGroup(folder: string): GroupPlace {
  return {
    key: `folder:${folder.toLowerCase()}`,
    label: folder,
    rank: 0,
    folder: true,
    folderPath: folder,
    chapter: folderName(folder),
  }
}

/** A folder's own name, the last of its path: `Videos` for `D:\Downloads\Videos`, `D:` for `D:\`. */
export function folderName(folder: string): string {
  return folder.split(/[\\/]/).filter(Boolean).at(-1) ?? folder
}

/** Every group's items by its heading's name (`groupPath`), a status's groups' too: a heading acts on its whole group
 * while the list shows only some of its items (Pending's first page). */
export function itemsByPath<Item>(groups: readonly ItemGroup<Item>[], parent = ""): Map<string, readonly Item[]> {
  const found = new Map<string, readonly Item[]>()
  for (const group of groups) {
    const path = groupPath(parent, group.key)
    found.set(path, group.items)
    for (const [subpath, items] of itemsByPath(group.subgroups ?? [], path)) found.set(subpath, items)
  }
  return found
}

/** How a list names a group's heading (`GroupedList`), from the path of the group holding it ("" at the top): `/done`,
 * then `/done/site:youtube` for a group inside it. The sidebar's chapters go to it by that name. */
export function groupPath(parent: string, key: string): string {
  return `${parent}/${key}`
}

/** A grouped list's groups as the sidebar's chapters, each with how many items it holds, a status's groups (or any
 * group's subgroups) as its subchapters. Items in no group have no heading, so no chapter. */
export function chaptersOf<Item>(groups: readonly ItemGroup<Item>[], parent = ""): Chapter[] {
  return groups
    .filter((group) => group.key !== "")
    .map((group) => {
      const path = groupPath(parent, group.key)
      return {
        id: path,
        title: group.chapter ?? group.label,
        hint: group.label,
        count: group.items.length,
        subchapters: group.subgroups && chaptersOf(group.subgroups, path),
      }
    })
}

/** Where a group's first item comes in a grouped list as it's shown, counting every item before it, by the group's
 * chapter ID (`groupPath`, a status's groups inside it), or null when no group has it. */
export function firstIndexOf<Item>(
  groups: readonly ItemGroup<Item>[],
  id: string,
  parent = "",
  before = 0,
): number | null {
  let count = before
  for (const group of groups) {
    const path = groupPath(parent, group.key)
    if (path === id) return count
    if (group.subgroups && id.startsWith(`${path}/`)) return firstIndexOf(group.subgroups, id, path, count)
    count += group.items.length
  }
  return null
}

/** Ranks that put a group after every rule's group, and after every group of the list's grouping. */
const AFTER_RULES = 1_000_000
export const AFTER_GROUPS = 2_000_000

/**
 * The group of a download by what picks its folder: the rule, with the part of its folder that doesn't change, then
 * the preset's own folder, then the download folder. `rules` are the rules in their order, each named by its name or
 * its number.
 */
export function ruleGroup(destination: Destination, rules: readonly FolderRule[], downloadFolder: string): GroupPlace {
  const { source } = destination
  switch (source.kind) {
    case "rule": {
      const template = rules[source.number - 1]?.folder
      const folder = template ? fixedFolder(template, downloadFolder) : destination.folder
      const name = ruleLabel(rules, source.number)
      const label = strings.lists.ruleGroup(name, folder)
      return { key: `rule:${source.number}`, label, rank: source.number, chapter: name }
    }
    case "preset":
      return {
        key: `preset:${destination.folder.toLowerCase()}`,
        label: strings.lists.presetFolderGroup(destination.folder),
        rank: AFTER_RULES,
        chapter: strings.lists.presetFolderGroup(folderName(destination.folder)),
      }
    case "downloadFolder":
      return {
        key: "download-folder",
        label: strings.lists.downloadFolderGroup(destination.folder),
        rank: AFTER_RULES + 1,
        chapter: strings.lists.downloadFolderChapter,
      }
    case "chosen":
      return chosenFolderGroup(destination.folder)
    case "package":
      return packageGroup(source.id, source.name, destination.folder)
  }
}

/**
 * The group of a download by what gave it its folder when it was added (`QueueItem.folderFrom`), rather than what the
 * rules would give it now: its rule, found by its ID and named and numbered as it is now, the preset's own folder or the
 * download folder. A rule deleted since has a group of its own, after the others.
 */
export function folderFromGroup(
  from: FolderFrom,
  folder: string,
  rules: readonly FolderRule[],
  downloadFolder: string,
): GroupPlace {
  if (from.kind !== "rule") return ruleGroup({ folder, source: from }, rules, downloadFolder)
  const index = rules.findIndex((rule) => rule.id === from.id)
  if (index === -1) {
    const label = strings.lists.deletedRuleGroup
    return { key: `deleted-rule:${from.id}`, label, rank: AFTER_RULES + 3 }
  }
  return ruleGroup({ folder, source: { kind: "rule", number: index + 1 } }, rules, downloadFolder)
}

/** The group of a download added before what gave its folder was kept, when the rules now give it another folder: its
 * folder alone, after the others. */
export function unknownRuleGroup(folder: string): GroupPlace {
  return {
    key: `unknown-rule:${folder.toLowerCase()}`,
    label: strings.lists.unknownRuleGroup(folder),
    rank: AFTER_RULES + 4,
    chapter: strings.lists.unknownRuleGroup(folderName(folder)),
  }
}

/** Whether two folders are the same one: Windows doesn't tell letter case apart in paths. */
export function sameFolder(first: string, second: string): boolean {
  return first.toLowerCase() === second.toLowerCase()
}

/** The group of downloads whose folder was picked for them, by folder, after the rules' and the presets'. */
export function chosenFolderGroup(folder: string): GroupPlace {
  return {
    key: `chosen:${folder.toLowerCase()}`,
    label: strings.lists.chosenFolderGroup(folder),
    rank: AFTER_RULES + 2,
    folderPath: folder,
    chapter: strings.lists.chosenFolderGroup(folderName(folder)),
  }
}

/** The group of a named download package when grouped by Rule. */
export function packageGroup(id: number, name: string, folder: string): GroupPlace {
  return {
    key: `package:${id}`,
    label: strings.lists.packageGroup(name, folder),
    rank: AFTER_RULES + 2,
    chapter: name,
  }
}
