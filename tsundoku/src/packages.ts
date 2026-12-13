import { FolderPlus, History, Package as PackageIcon, Undo2 } from "lucide-react"
import type { Package } from "./bindings/Package"
import type { PackagesOverview } from "./bindings/PackagesOverview"
import type { PendingLink } from "./bindings/PendingLink"
import type { QueueItem } from "./bindings/QueueItem"
import type { ContextMenuItem } from "./components/ContextMenu"
import { strings } from "./strings"

export const RECENT_PACKAGES_LIMIT = 8

/** Mirrors Rust `rules::safe_folder_name` so the dialog preview matches what the core saves. */
export function sanitizePackageFolderName(name: string, fallback = "Package"): string {
  let cleaned = ""
  for (const ch of name) {
    const code = ch.charCodeAt(0)
    if (code < 32 || code === 127 || '<>:"/\\|?*'.includes(ch)) {
      cleaned += "_"
    } else {
      cleaned += ch
    }
  }
  const trimmed = cleaned.replace(/^[. ]+|[. ]+$/g, "")
  return trimmed.length > 0 ? trimmed : fallback
}

function normalizeFolderDisplay(folder: string): string {
  const trimmed = folder.trim().replace(/[\\/]+$/, "")
  if (trimmed.endsWith(":")) return `${trimmed}\\`
  return trimmed
}

/** Joins `baseFolder` and sanitized `name` when `subfolderByName` is enabled. */
export function resolvePackageFolder(
  baseFolder: string,
  name: string,
  subfolderByName: boolean,
  defaultDownloadFolder = "",
): string {
  const rawBase = baseFolder.trim() || defaultDownloadFolder.trim()
  const normalizedBase = normalizeFolderDisplay(rawBase)
  if (!normalizedBase) return ""
  if (!subfolderByName) return normalizedBase
  const trimmedName = name.trim()
  if (!trimmedName) return normalizedBase
  const safeName = sanitizePackageFolderName(trimmedName)
  return normalizedBase.endsWith("\\") ? `${normalizedBase}${safeName}` : `${normalizedBase}\\${safeName}`
}

/** Returns the most recent inactive package matching `name` case-insensitively, or null. */
export function exactInactivePackage(inactive: readonly Package[], name: string): Package | null {
  const target = name.trim().toLowerCase()
  if (!target) return null
  return inactive.find((pkg) => pkg.name.trim().toLowerCase() === target) ?? null
}

/** Case-insensitive prefix/substring autocomplete matches among inactive past packages. */
export function matchingInactivePackages(
  inactive: readonly Package[],
  query: string,
  limit = 5,
): Package[] {
  const needle = query.trim().toLowerCase()
  if (!needle) return []
  return inactive.filter((pkg) => pkg.name.toLowerCase().includes(needle)).slice(0, limit)
}

/**
 * Returns the shared destination folder when every non-empty entry resolves to the same path
 * (case-insensitively on Windows), otherwise returns `fallback`.
 */
export function sharedBaseFolder(
  folders: readonly (string | null | undefined)[],
  fallback: string,
): string {
  const nonEmpty = folders
    .map((folder) => folder?.trim() ?? "")
    .filter((folder) => folder.length > 0)
  if (nonEmpty.length === 0) return fallback
  const first = nonEmpty[0]
  const target = first.toLowerCase()
  return nonEmpty.every((folder) => folder.toLowerCase() === target) ? first : fallback
}

/** Indexes active and inactive packages by ID. */
export function packageMap(overview: PackagesOverview | undefined): Map<number, Package> {
  const map = new Map<number, Package>()
  if (!overview) return map
  for (const pkg of overview.active) map.set(pkg.id, pkg)
  for (const pkg of overview.inactive) map.set(pkg.id, pkg)
  return map
}

/** Bundle key for Downloads: a Package takes precedence over a QueueSource. */
export function queueBundleKey(item: QueueItem): string | null {
  if (item.packageId !== null) return `pkg:${item.packageId}`
  return item.source ? `source:${item.source.url}` : null
}

/** Bundle key for Pending links. */
export function pendingBundleKey(link: PendingLink): string | null {
  return link.packageId !== null ? `pkg:${link.packageId}` : null
}

/** Packages always render inside a Package Header Card, even when they hold a single item. */
export function isPackageBundleKey(key: string): boolean {
  return key.startsWith("pkg:")
}

export function packageIdFromBundleKey(key: string): number | null {
  if (!isPackageBundleKey(key)) return null
  const parsed = Number(key.slice(4))
  return Number.isInteger(parsed) ? parsed : null
}

export interface PackageChoiceOptions {
  packages: PackagesOverview | undefined
  /** Package ID already shared by every target item, omitted from active choices. */
  currentPackageId?: number | null
  onSelectPackage: (packageId: number) => void
  onNewPackage: () => void
}

interface PackageMenuOptions extends PackageChoiceOptions {
  /** Whether any target item currently belongs to a package (shows Remove from Package). */
  hasAnyPackage?: boolean
  /** Override label for "Add to Package…" (e.g. group/batch count). */
  addLabel?: string
  /** Override label for "Remove from Package". */
  removeLabel?: string
  onRemoveFromPackage?: () => void
}

/**
 * Builds the flat package picker choices (`Active Packages`, optional `Recent Packages` submenu capped at 8,
 * and `New Package…`) used directly by `MenuButton` triggers and inside `Add to Package…` context submenus.
 */
export function packageChoiceItems({
  packages,
  currentPackageId = null,
  onSelectPackage,
  onNewPackage,
}: PackageChoiceOptions): ContextMenuItem[] {
  const active = (packages?.active ?? []).filter((pkg) => pkg.id !== currentPackageId)
  const recent = (packages?.inactive ?? []).slice(0, RECENT_PACKAGES_LIMIT)
  return [
    ...active.map((pkg) => ({
      label: pkg.name,
      icon: PackageIcon,
      group: strings.packages.activePackages,
      onSelect: () => onSelectPackage(pkg.id),
    })),
    ...(recent.length > 0
      ? [
          {
            label: strings.packages.recentPackages,
            icon: History,
            items: recent.map((pkg) => ({
              label: pkg.name,
              icon: PackageIcon,
              onSelect: () => onSelectPackage(pkg.id),
            })),
          },
        ]
      : []),
    {
      label: strings.packages.newPackage,
      icon: FolderPlus,
      onSelect: onNewPackage,
    },
  ]
}

/**
 * Builds the `Add to Package…` submenu (`packageChoiceItems`) plus an optional `Remove from Package` action
 * for item/group context menus.
 */
export function packageMenuItems({
  packages,
  currentPackageId = null,
  hasAnyPackage = false,
  addLabel = strings.packages.addToPackage,
  removeLabel = strings.packages.removeFromPackage,
  onSelectPackage,
  onNewPackage,
  onRemoveFromPackage,
}: PackageMenuOptions): ContextMenuItem[] {
  const submenuItems = packageChoiceItems({
    packages,
    currentPackageId,
    onSelectPackage,
    onNewPackage,
  })

  return [
    {
      label: addLabel,
      icon: PackageIcon,
      items: submenuItems,
    },
    ...(hasAnyPackage && onRemoveFromPackage
      ? [
          {
            label: removeLabel,
            icon: Undo2,
            onSelect: onRemoveFromPackage,
          },
        ]
      : []),
  ]
}
