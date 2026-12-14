import { describe, expect, it, vi } from "vitest"
import type { Package } from "./bindings/Package"
import type { PackagesOverview } from "./bindings/PackagesOverview"
import type { QueueItem } from "./bindings/QueueItem"
import type { QueueSource } from "./bindings/QueueSource"
import { NO_GROUP, type ItemGroup } from "./arrange"
import {
  RECENT_PACKAGES_LIMIT,
  exactInactivePackage,
  isPackageBundleKey,
  matchingInactivePackages,
  packageChoiceItems,
  packageMenuItems,
  pendingBundleKey,
  queueBundleKey,
  resolvePackageFolder,
  sharedBaseFolder,
} from "./packages"
import { flattenGroupedSections } from "./virtualGroups"
import { strings } from "./strings"

function samplePackage(id: number, name: string, baseFolder = String.raw`D:\Packs`): Package {
  return {
    id,
    name,
    baseFolder,
    folder: `${baseFolder}\\${name}`,
    subfolderByName: true,
    createdAt: id * 10,
    lastUsedAt: id * 100,
  }
}

describe("resolvePackageFolder", () => {
  it("appends a sanitized package subfolder by default or leaves base folder when disabled", () => {
    expect(resolvePackageFolder("D:\\Media\\", "  Anime: Season 1?  ", true, "D:\\DL")).toBe(
      "D:\\Media\\Anime_ Season 1_",
    )
    expect(resolvePackageFolder("", "Direct Pack", false, "D:\\Downloads")).toBe("D:\\Downloads")
    expect(resolvePackageFolder("E:\\", "Root Pack", true, "D:\\Downloads")).toBe("E:\\Root Pack")
  })
})

describe("inactive package resurrection matching", () => {
  const inactive = [
    samplePackage(1, "Summer Anime 2026"),
    samplePackage(2, "Wallpaper Archive"),
    samplePackage(3, "Winter Classics"),
  ]

  it("matches exact names case-insensitively after trimming", () => {
    expect(exactInactivePackage(inactive, "  summer anime 2026  ")?.id).toBe(1)
    expect(exactInactivePackage(inactive, "Summer")).toBeNull()
  })

  it("filters autocomplete suggestions case-insensitively", () => {
    expect(matchingInactivePackages(inactive, "anIm")).toEqual([inactive[0]])
    expect(matchingInactivePackages(inactive, "")).toEqual([])
  })
})

describe("sharedBaseFolder", () => {
  it("keeps the shared folder case-insensitively or falls back when destinations differ", () => {
    expect(sharedBaseFolder(["D:\\Shows\\One", "d:\\shows\\one"], "D:\\Default")).toBe("D:\\Shows\\One")
    expect(sharedBaseFolder(["D:\\Shows\\One", "D:\\Shows\\Two"], "D:\\Default")).toBe("D:\\Default")
    expect(sharedBaseFolder([null, undefined, "  "], "D:\\Default")).toBe("D:\\Default")
  })
})

describe("package bundling precedence and keepSingle", () => {
  it("gives Package precedence over QueueSource when an item has both", () => {
    const source: QueueSource = {
      url: "https://youtube.com/@chan",
      kind: "channel",
      name: "Chan",
      siteName: "youtube.com",
      thumbnailUrl: null,
      cookieContainer: null,
    }
    const packaged = { id: 1, packageId: 42, source } as unknown as QueueItem
    const sourcedOnly = { id: 2, packageId: null, source } as unknown as QueueItem
    const plain = { id: 3, packageId: null, source: null } as unknown as QueueItem

    expect(queueBundleKey(packaged)).toBe("pkg:42")
    expect(queueBundleKey(sourcedOnly)).toBe("source:https://youtube.com/@chan")
    expect(queueBundleKey(plain)).toBeNull()
    expect(pendingBundleKey({ id: 9, packageId: 7 } as never)).toBe("pkg:7")
    expect(pendingBundleKey({ id: 10, packageId: null } as never)).toBeNull()
  })

  it("keeps 1-item package bundles even ungrouped while hiding 1-item source bundles", () => {
    const items = [
      { id: 1, key: "pkg:5" },
      { id: 2, key: "source:https://example.com" },
    ]
    const groups: ItemGroup<(typeof items)[number]>[] = [{ ...NO_GROUP, items }]
    const entries = flattenGroupedSections({
      sections: [{ groups, grouped: false }],
      collapsed: new Set(),
      keyOf: (entry) => entry.id,
      bundleKeyOf: (entry) => entry.key,
      keepSingle: isPackageBundleKey,
      perBlock: null,
    })

    expect(entries.map((entry) => entry.kind)).toEqual(["bundleHeader", "row", "row"])
    expect(entries[0].kind === "bundleHeader" && entries[0].bundleKey).toBe("pkg:5")
    expect(entries[1].kind === "row" && entries[1].inBundle).toBe(true)
    expect(entries[2].kind === "row" && entries[2].inBundle).toBe(false)
  })
})

describe("packageMenuItems", () => {
  it("lists Active Packages, caps Recent Packages at 8, includes New Package, and omits Remove when unused", () => {
    const overview: PackagesOverview = {
      active: [samplePackage(10, "Active One"), samplePackage(11, "Active Two")],
      inactive: Array.from({ length: 12 }, (_, idx) => samplePackage(100 + idx, `Past ${idx + 1}`)),
    }
    const onSelectPackage = vi.fn()
    const onNewPackage = vi.fn()
    const onRemoveFromPackage = vi.fn()

    const items = packageMenuItems({
      packages: overview,
      currentPackageId: 10,
      hasAnyPackage: true,
      onSelectPackage,
      onNewPackage,
      onRemoveFromPackage,
    })

    expect(items).toHaveLength(2)
    expect(items[0].label).toBe(strings.packages.addToPackage)
    expect(items[1].label).toBe(strings.packages.removeFromPackage)

    const submenu = "items" in items[0] ? items[0].items : []
    expect(submenu.map((entry) => entry.label)).toEqual([
      "Active Two",
      strings.packages.recentPackages,
      strings.packages.newPackage,
    ])
    const recentSubmenu = "items" in submenu[1] ? submenu[1].items : []
    expect(recentSubmenu).toHaveLength(RECENT_PACKAGES_LIMIT)
  })

  it("packageChoiceItems returns flat package picker choices directly without wrapping Add to Package", () => {
    const overview: PackagesOverview = {
      active: [samplePackage(10, "Active One")],
      inactive: [samplePackage(20, "Past One")],
    }
    const choices = packageChoiceItems({
      packages: overview,
      currentPackageId: null,
      onSelectPackage: vi.fn(),
      onNewPackage: vi.fn(),
    })

    expect(choices.map((entry) => entry.label)).toEqual([
      "Active One",
      strings.packages.recentPackages,
      strings.packages.newPackage,
    ])
  })
})
