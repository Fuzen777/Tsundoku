import { describe, expect, it } from "vitest"
import { chaptersOf, chosenFolderGroup, folderGroup, type ItemGroup } from "./arrange"
import type { Destination } from "./bindings/Destination"
import type { FolderRule } from "./bindings/FolderRule"
import type { Package } from "./bindings/Package"
import type { PendingLink } from "./bindings/PendingLink"
import {
  annotateDropChapters,
  clampOverlayPosition,
  collectPendingDropTargets,
  findDraggablePendingId,
  isPendingDragElement,
  packageDropTargetId,
  pickDropElement,
  planPendingDrop,
  resolveDraggedLinks,
  resolvePendingGroupDropTarget,
} from "./pendingDrag"

function makeRule(id: string, name: string, folder = String.raw`D:\Sorted\{site}`): FolderRule {
  return {
    id,
    name,
    enabled: true,
    manual: false,
    conditions: [],
    folder,
    fileName: "",
    missingValues: "standIn",
    presetId: null,
    downloadRightAway: null,
    unpack: null,
  }
}

function makePackage(id: number, name: string, folder = String.raw`D:\Packages\Pack`): Package {
  return {
    id,
    name,
    folder,
    baseFolder: String.raw`D:\Packages`,
    subfolderByName: true,
    createdAt: 1000,
    lastUsedAt: 1000,
  }
}

function makePending(id: number, overrides: Partial<PendingLink> = {}): PendingLink {
  return {
    id,
    link: `https://example.com/item-${id}`,
    state: "ready",
    preview: {
      video: {
        site: "youtube",
        siteName: "youtube.com",
        videoId: `vid-${id}`,
        url: `https://youtube.com/watch?v=${id}`,
        title: `Video ${id}`,
        uploader: "Uploader",
        durationSeconds: 30,
        uploadDate: "2026-12-01",
        thumbnailUrl: null,
        bestHeight: 1080,
        post: null,
        files: null,
      },
      lastDownload: null,
      inQueue: false,
      missingJsRuntime: false,
      mirrors: [],
    },
    error: null,
    presetId: null,
    folder: null,
    ruleId: null,
    startWhenRead: false,
    addedAt: 1000 + id,
    caught: false,
    fromFile: false,
    fromPage: false,
    hold: null,
    listing: null,
    creator: null,
    creatorPicture: null,
    savedListing: null,
    packageId: null,
    cookieSource: null,
    removedBefore: false,
    mirrors: [],
    ...overrides,
  }
}

describe("pendingDrag drop targets & sidebar chapters", () => {
  const rules = [makeRule("catch-all", ""), makeRule("rule-1", "Nat Geo"), makeRule("rule-2", "Archive")]
  const pkg = makePackage(5, "Summer Anime")
  const packagesById = new Map([[pkg.id, pkg]])

  it("resolves Rule, Download Folder, Folder, Picked Folder, and Package group headers", () => {
    expect(resolvePendingGroupDropTarget({ key: "rule:2", label: "Nat Geo · D:\\Sorted" }, rules, packagesById)).toEqual({
      kind: "rule",
      ruleId: "rule-1",
      label: "Nat Geo",
    })
    expect(resolvePendingGroupDropTarget({ key: "rule:1", label: "Rule 1 · D:\\Sorted" }, rules, packagesById)).toEqual({
      kind: "rule",
      ruleId: "catch-all",
      label: "Rule 1",
    })
    expect(
      resolvePendingGroupDropTarget({ key: "download-folder", label: "Download Folder · D:\\Downloads" }, rules, packagesById),
    ).toEqual({
      kind: "defaultRule",
      label: "Download Folder",
    })
    expect(resolvePendingGroupDropTarget(folderGroup(String.raw`D:\Media\Videos`), rules, packagesById)).toEqual({
      kind: "folder",
      folder: String.raw`D:\Media\Videos`,
      label: "Videos",
    })
    // Preserves raw folderPath on Picked Folder headers rather than formatted "Picked Folder · ..." text.
    expect(resolvePendingGroupDropTarget(chosenFolderGroup(String.raw`D:\Custom\Clip`), rules, packagesById)).toEqual({
      kind: "folder",
      folder: String.raw`D:\Custom\Clip`,
      label: "Clip",
    })
    expect(
      resolvePendingGroupDropTarget(
        { key: "package:5", label: "Package: Summer Anime · D:\\Packages\\Pack" },
        rules,
        packagesById,
      ),
    ).toEqual({
      kind: "package",
      packageId: 5,
      label: "Summer Anime",
    })
  })

  it("ignores non-droppable headers such as Site, Status, Needs Attention, Preset, and Deleted Rule", () => {
    expect(resolvePendingGroupDropTarget({ key: "site:youtube", label: "youtube.com" }, rules, packagesById)).toBeNull()
    expect(resolvePendingGroupDropTarget({ key: "ready", label: "Ready to Start" }, rules, packagesById)).toBeNull()
    expect(
      resolvePendingGroupDropTarget({ key: "needsAttention", label: "Needs Attention" }, rules, packagesById),
    ).toBeNull()
    expect(resolvePendingGroupDropTarget({ key: "preset:d:\\music", label: "Preset" }, rules, packagesById)).toBeNull()
    expect(
      resolvePendingGroupDropTarget({ key: "deleted-rule:abc", label: "Deleted Rule" }, rules, packagesById),
    ).toBeNull()
    expect(
      resolvePendingGroupDropTarget({ key: "unknown-rule:d:\\foo", label: "Unknown Rule" }, rules, packagesById),
    ).toBeNull()
  })

  it("collects nested status subgroups and annotates matching sidebar chapters only", () => {
    const link = makePending(1)
    const groups: ItemGroup<PendingLink>[] = [
      {
        key: "ready",
        label: "Ready to Start",
        rank: 1,
        items: [link],
        subgroups: [
          { key: "rule:2", label: "Nat Geo · D:\\Sorted", rank: 2, chapter: "Nat Geo", items: [link] },
          { key: "site:youtube", label: "youtube.com", rank: 0, items: [link] },
        ],
      },
      {
        key: "needsAttention",
        label: "Needs Attention",
        rank: 0,
        items: [],
      },
    ]

    const targets = collectPendingDropTargets(groups, rules, packagesById)
    expect(targets.get("/ready/rule:2")).toEqual({ kind: "rule", ruleId: "rule-1", label: "Nat Geo" })
    expect(targets.has("/ready")).toBe(false)
    expect(targets.has("/ready/site:youtube")).toBe(false)
    expect(targets.has("/needsAttention")).toBe(false)

    const annotated = annotateDropChapters(chaptersOf(groups), targets)
    expect(annotated[0].dropId).toBeUndefined()
    expect(annotated[0].subchapters?.[0].dropId).toBe("/ready/rule:2")
    expect(annotated[0].subchapters?.[1].dropId).toBeUndefined()
    expect(annotated[1].dropId).toBeUndefined()
  })
})

describe("pendingDrag selection & drop planning", () => {
  const rules = [makeRule("catch-all", ""), makeRule("rule-1", "Nat Geo"), makeRule("rule-2", "Archive")]
  const emptyDest = new Map<number, Destination | undefined>()

  it("carries all eligible selected links on batch drag and falls back to the dragged link when unselected", () => {
    const eligible1 = makePending(1)
    const eligible2 = makePending(2)
    const channel = makePending(3, { state: "needsPicking" })
    const inQueue = makePending(4, {
      preview: { ...makePending(4).preview!, inQueue: true },
    })
    const all = [eligible1, eligible2, channel, inQueue]
    const selection = new Set([1, 2, 3, 4])

    expect(resolveDraggedLinks(1, all, selection).map((l) => l.id)).toEqual([1, 2])
    expect(resolveDraggedLinks(1, all, new Set([2])).map((l) => l.id)).toEqual([1])
    expect(resolveDraggedLinks(3, all, selection)).toEqual([])
    expect(resolveDraggedLinks(4, all, selection)).toEqual([])
  })

  it("plans single and batch Rule drops, clearing custom folders and packages cleanly", () => {
    const customFolderLink = makePending(1, { folder: String.raw`D:\Custom`, ruleId: null })
    const packagedLink = makePending(2, { packageId: 7, ruleId: null })
    const alreadyExplicit = makePending(3, { ruleId: "rule-1" })
    const naturalSameRule = makePending(4, { ruleId: null })
    const customSameNatural = makePending(5, { folder: String.raw`D:\Manual`, ruleId: null })

    const destMap = new Map<number, Destination | undefined>([
      [4, { folder: String.raw`D:\Sorted\youtube`, source: { kind: "rule", number: 2 } }],
      [5, { folder: String.raw`D:\Sorted\youtube`, source: { kind: "rule", number: 2 } }],
    ])

    const plan = planPendingDrop(
      { kind: "rule", ruleId: "rule-1", label: "Nat Geo" },
      [customFolderLink, packagedLink, alreadyExplicit, naturalSameRule, customSameNatural],
      destMap,
      rules,
    )

    expect(plan.actionableIds).toEqual([1, 2, 5])
    expect(plan.clearFolderIds).toEqual([1, 5])
    expect(plan.clearPackageIds).toEqual([2])
    expect(plan.setRule).toEqual({ ids: [1, 2], ruleId: "rule-1" })
    expect(plan.setFolder).toBeNull()
    expect(plan.setPackage).toBeNull()
  })

  it("plans Default / No Rule drops to clear explicit rule, folder, and package overrides", () => {
    const withRule = makePending(1, { ruleId: "rule-2" })
    const withFolder = makePending(2, { folder: String.raw`D:\Temp` })
    const withPkgAndRule = makePending(3, { ruleId: "rule-1", packageId: 9 })
    const alreadyDefault = makePending(4)

    const plan = planPendingDrop(
      { kind: "defaultRule", label: "Download Folder" },
      [withRule, withFolder, withPkgAndRule, alreadyDefault],
      emptyDest,
      rules,
    )

    expect(plan.actionableIds).toEqual([1, 2, 3])
    expect(plan.clearFolderIds).toEqual([2])
    expect(plan.clearPackageIds).toEqual([3])
    expect(plan.setRule).toEqual({ ids: [1, 3], ruleId: null })
  })

  it("plans Folder and Package drops and skips same-destination no-ops (case-insensitive on Windows)", () => {
    const samePicked = makePending(1, { folder: String.raw`d:\videos` })
    const differentLink = makePending(2, { folder: String.raw`D:\Other` })
    const sameDestNoOverride = makePending(3)
    const destMap = new Map<number, Destination | undefined>([
      [3, { folder: String.raw`D:\Videos`, source: { kind: "rule", number: 2 } }],
    ])

    const folderPlan = planPendingDrop(
      { kind: "folder", folder: String.raw`D:\Videos`, label: "Videos" },
      [samePicked, differentLink, sameDestNoOverride],
      destMap,
      rules,
    )
    expect(folderPlan.actionableIds).toEqual([2])
    expect(folderPlan.setFolder).toEqual({ ids: [2], folder: String.raw`D:\Videos` })

    const inPackSame = makePending(10, { packageId: 5, folder: null })
    const inPackWithFolder = makePending(11, { packageId: 5, folder: String.raw`D:\Override` })
    const otherLink = makePending(12)
    const pkgPlan = planPendingDrop(
      { kind: "package", packageId: 5, label: "Summer Anime" },
      [inPackSame, inPackWithFolder, otherLink],
      emptyDest,
      rules,
    )
    expect(pkgPlan.actionableIds).toEqual([11, 12])
    expect(pkgPlan.setPackage).toEqual({ ids: [11, 12], packageId: 5 })
    expect(packageDropTargetId(5)).toBe("package-card:5")
  })
})

describe("pendingDrag marquee vs card-body disambiguation & hit-testing", () => {
  const makeFakeEl = ({
    dragId = null as string | null,
    interactive = false,
    dragIgnored = false,
    dropId = null as string | null,
  }) => {
    const host = dragId ? { dataset: { pendingDragId: dragId } } : null
    const dropHost = dropId ? { dataset: { pendingDropId: dropId } } : null
    return {
      closest(selector: string) {
        if (interactive && selector.includes("button")) return {}
        if (dragIgnored && selector === "[data-pending-drag-ignore]") return {}
        if (selector === "[data-pending-drag-id]") return host
        if (selector === "[data-pending-drop-id]") return dropHost
        return null
      },
    } as unknown as Element
  }

  it("starts marquee on background padding, drag on card body, and ignores interactive or file-picker regions", () => {
    const paddingBg = makeFakeEl({})
    const cardBody = makeFakeEl({ dragId: "42" })
    const interactiveBtn = makeFakeEl({ dragId: "42", interactive: true })
    const filePicker = makeFakeEl({ dragId: "42", dragIgnored: true })

    expect(findDraggablePendingId(paddingBg)).toBeNull()
    expect(isPendingDragElement(paddingBg)).toBe(false)

    expect(findDraggablePendingId(cardBody)).toBe(42)
    expect(isPendingDragElement(cardBody)).toBe(true)

    expect(findDraggablePendingId(interactiveBtn)).toBeNull()
    expect(isPendingDragElement(interactiveBtn)).toBe(false)

    expect(findDraggablePendingId(filePicker)).toBeNull()
    expect(isPendingDragElement(filePicker)).toBe(false)
  })

  it("picks topmost matching drop target and clamps floating overlay inside viewport", () => {
    const overlay = makeFakeEl({})
    const groupText = makeFakeEl({ dropId: "/rule:2" })
    expect(pickDropElement([overlay, groupText])).toEqual({
      element: expect.objectContaining({ dataset: { pendingDropId: "/rule:2" } }),
      dropId: "/rule:2",
    })
    expect(pickDropElement([overlay])).toBeNull()

    expect(clampOverlayPosition(100, 120, 1280, 800, 200, 50)).toEqual({ x: 114, y: 134 })
    expect(clampOverlayPosition(1270, 790, 1280, 800, 200, 50)).toEqual({ x: 1072, y: 742 })
    expect(clampOverlayPosition(-20, -10, 1280, 800, 200, 50)).toEqual({ x: 8, y: 8 })
  })

  it("prefers inner package drop zone over outer rule/folder and treats own-package drops as no-ops", () => {
    const packageRow = makeFakeEl({ dropId: packageDropTargetId(5) })
    const outerRuleSection = makeFakeEl({ dropId: "/rule:2" })
    expect(pickDropElement([packageRow, outerRuleSection])).toEqual({
      element: expect.objectContaining({ dataset: { pendingDropId: "package-card:5" } }),
      dropId: "package-card:5",
    })

    const linkInPkg = makePending(9, { packageId: 5, folder: null })
    const ownPkgPlan = planPendingDrop(
      { kind: "package", packageId: 5, label: "Summer Anime" },
      [linkInPkg],
      new Map(),
      [],
    )
    expect(ownPkgPlan.actionableIds).toEqual([])
    expect(ownPkgPlan.setPackage).toBeNull()
  })

  it("resolves drops on group content rows/tiles to their enclosing group target", () => {
    const contentRow = makeFakeEl({ dropId: "/folder:D:\\Media" })
    expect(pickDropElement([contentRow])).toEqual({
      element: expect.objectContaining({ dataset: { pendingDropId: "/folder:D:\\Media" } }),
      dropId: "/folder:D:\\Media",
    })
  })
})
