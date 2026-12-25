import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type RefCallback,
  type RefObject,
} from "react"
import { folderName, groupPath, sameFolder, type GroupPlace, type ItemGroup } from "./arrange"
import type { Destination } from "./bindings/Destination"
import type { FolderRule } from "./bindings/FolderRule"
import type { Package } from "./bindings/Package"
import type { PendingLink } from "./bindings/PendingLink"
import type { Chapter } from "./chapters"
import { linkLabel } from "./format"
import { DRAG_THRESHOLD_PX, edgeScrollDelta, findScrollContainer, isInteractiveTarget } from "./marqueeSelection"
import { acceptsBatchRuleOrFolder } from "./pendingBatch"
import { strings } from "./strings"
import { ruleLabel } from "./views/rules/ruleLabels"

/** Semantic drop targets accepted by Pending card/tile drags across group headers, packages, and sidebar chapters. */
export type PendingDropTarget =
  | { kind: "rule"; ruleId: string; label: string }
  | { kind: "defaultRule"; label: string }
  | { kind: "folder"; folder: string; label: string }
  | { kind: "package"; packageId: number; label: string }

/** Computed mutations needed to drop the dragged Pending links onto a target without losing or duplicating overrides. */
export interface PendingDropPlan {
  actionableIds: number[]
  clearFolderIds: number[]
  clearPackageIds: number[]
  setRule: { ids: number[]; ruleId: string | null } | null
  setFolder: { ids: number[]; folder: string } | null
  setPackage: { ids: number[]; packageId: number } | null
}

/** Live UI state for the floating drag pill while an internal Pending drag is active. */
export interface ActivePendingDrag {
  links: readonly PendingLink[]
  title: string
  hoveredTarget: PendingDropTarget | null
}

const DEFAULT_OVERLAY_WIDTH = 288
const DEFAULT_OVERLAY_HEIGHT = 64
const OVERLAY_CURSOR_OFFSET_PX = 14
const OVERLAY_VIEWPORT_MARGIN_PX = 8

/** Drop target ID used by collapsible Pending package header cards (distinct from `Group by: Rule` `/package:N` paths). */
export function packageDropTargetId(packageId: number): string {
  return `package-card:${packageId}`
}

/** Resolves a grouped Pending heading (`GroupPlace`) into a concrete drop target, or `null` if not droppable. */
export function resolvePendingGroupDropTarget(
  group: Pick<GroupPlace, "key" | "label" | "folderPath">,
  rules: readonly FolderRule[] | undefined,
  packagesById: ReadonlyMap<number, Package>,
): PendingDropTarget | null {
  if (group.key.startsWith("rule:")) {
    const number = Number(group.key.slice("rule:".length))
    const rule = Number.isInteger(number) && number >= 1 ? rules?.[number - 1] : undefined
    if (!rule) return null
    return { kind: "rule", ruleId: rule.id, label: ruleLabel(rules, number) }
  }
  if (group.key === "download-folder") {
    return { kind: "defaultRule", label: strings.lists.downloadFolderChapter }
  }
  if (group.key.startsWith("folder:") || group.key.startsWith("chosen:")) {
    const folder = group.folderPath ?? (group.key.startsWith("folder:") ? group.label : null)
    if (!folder) return null
    return { kind: "folder", folder, label: folderName(folder) }
  }
  if (group.key.startsWith("package:")) {
    const packageId = Number(group.key.slice("package:".length))
    const pkg = Number.isInteger(packageId) ? packagesById.get(packageId) : undefined
    if (!pkg) return null
    return { kind: "package", packageId: pkg.id, label: pkg.name }
  }
  return null
}

/** Collects every droppable group path from arranged Pending sections into a lookup map keyed by `groupPath`. */
export function collectPendingDropTargets(
  groups: readonly ItemGroup<PendingLink>[],
  rules: readonly FolderRule[] | undefined,
  packagesById: ReadonlyMap<number, Package>,
  parent = "",
  found = new Map<string, PendingDropTarget>(),
): Map<string, PendingDropTarget> {
  for (const group of groups) {
    const path = groupPath(parent, group.key)
    const target = resolvePendingGroupDropTarget(group, rules, packagesById)
    if (target) found.set(path, target)
    if (group.subgroups) collectPendingDropTargets(group.subgroups, rules, packagesById, path, found)
  }
  return found
}

/** Marks sidebar chapters whose IDs appear in `targets` so they accept Pending drops while dragging. */
export function annotateDropChapters(
  chapters: readonly Chapter[],
  targets: ReadonlyMap<string, PendingDropTarget>,
): Chapter[] {
  return chapters.map((chapter) => ({
    ...chapter,
    dropId: targets.has(chapter.id) ? chapter.id : undefined,
    subchapters: chapter.subchapters ? annotateDropChapters(chapter.subchapters, targets) : undefined,
  }))
}

/** Returns the Pending link ID owned by `target` if it sits inside a draggable card body, else `null`. */
export function findDraggablePendingId(target: EventTarget | null): number | null {
  if (!target || typeof (target as Element).closest !== "function") return null
  if (isInteractiveTarget(target)) return null
  const element = target as Element
  if (element.closest("[data-pending-drag-ignore]") !== null) return null
  const host = element.closest<HTMLElement>("[data-pending-drag-id]")
  if (!host) return null
  const raw = host.dataset?.pendingDragId ?? host.getAttribute?.("data-pending-drag-id")
  if (!raw) return null
  const id = Number(raw)
  return Number.isInteger(id) && id > 0 ? id : null
}

/** Marquee `ignorePointerDown` predicate: yields marquee selection to card/tile body drags on eligible links. */
export function isPendingDragElement(target: EventTarget | null): boolean {
  return findDraggablePendingId(target) !== null
}

/** Resolves all eligible Pending links carried when dragging `draggedId` (all eligible selected items, or just it). */
export function resolveDraggedLinks(
  draggedId: number,
  allLinks: readonly PendingLink[],
  selection: ReadonlySet<number>,
): PendingLink[] {
  const dragged = allLinks.find((link) => link.id === draggedId)
  if (!dragged || !acceptsBatchRuleOrFolder(dragged)) return []
  if (selection.has(draggedId)) {
    return allLinks.filter((link) => selection.has(link.id) && acceptsBatchRuleOrFolder(link))
  }
  return [dragged]
}

function naturalRuleMatches(
  link: PendingLink,
  ruleId: string,
  destination: Destination | undefined,
  rules: readonly FolderRule[] | undefined,
): boolean {
  if (link.ruleId !== null || destination?.source.kind !== "rule") return false
  return rules?.[destination.source.number - 1]?.id === ruleId
}

/** Returns whether dropping `link` onto `target` would leave its effective destination unchanged. */
export function isDropNoOpForLink(
  link: PendingLink,
  target: PendingDropTarget,
  destination: Destination | undefined,
  rules: readonly FolderRule[] | undefined,
): boolean {
  switch (target.kind) {
    case "rule":
      return (
        link.folder === null &&
        link.packageId === null &&
        (link.ruleId === target.ruleId || naturalRuleMatches(link, target.ruleId, destination, rules))
      )
    case "defaultRule":
      return link.ruleId === null && link.folder === null && link.packageId === null
    case "folder":
      return (
        link.packageId === null &&
        ((link.folder !== null && sameFolder(link.folder, target.folder)) ||
          (link.folder === null && destination !== undefined && sameFolder(destination.folder, target.folder)))
      )
    case "package":
      return link.packageId === target.packageId && link.folder === null
  }
}

/** Builds the exact backend updates needed to assign `draggedLinks` to `target`, skipping no-ops. */
export function planPendingDrop(
  target: PendingDropTarget,
  draggedLinks: readonly PendingLink[],
  destinationOf: ReadonlyMap<number, Destination | undefined>,
  rules: readonly FolderRule[] | undefined,
): PendingDropPlan {
  const actionable = draggedLinks.filter(
    (link) =>
      acceptsBatchRuleOrFolder(link) && !isDropNoOpForLink(link, target, destinationOf.get(link.id), rules),
  )
  const actionableIds = actionable.map((link) => link.id)
  if (actionableIds.length === 0) {
    return {
      actionableIds: [],
      clearFolderIds: [],
      clearPackageIds: [],
      setRule: null,
      setFolder: null,
      setPackage: null,
    }
  }
  switch (target.kind) {
    case "rule": {
      const clearFolderIds = actionable.filter((link) => link.folder !== null).map((link) => link.id)
      const clearPackageIds = actionable.filter((link) => link.packageId !== null).map((link) => link.id)
      const ruleIds = actionable
        .filter(
          (link) =>
            link.ruleId !== target.ruleId && !naturalRuleMatches(link, target.ruleId, destinationOf.get(link.id), rules),
        )
        .map((link) => link.id)
      return {
        actionableIds,
        clearFolderIds,
        clearPackageIds,
        setRule: ruleIds.length > 0 ? { ids: ruleIds, ruleId: target.ruleId } : null,
        setFolder: null,
        setPackage: null,
      }
    }
    case "defaultRule": {
      const clearFolderIds = actionable.filter((link) => link.folder !== null).map((link) => link.id)
      const clearPackageIds = actionable.filter((link) => link.packageId !== null).map((link) => link.id)
      const ruleIds = actionable.filter((link) => link.ruleId !== null).map((link) => link.id)
      return {
        actionableIds,
        clearFolderIds,
        clearPackageIds,
        setRule: ruleIds.length > 0 ? { ids: ruleIds, ruleId: null } : null,
        setFolder: null,
        setPackage: null,
      }
    }
    case "folder":
      return {
        actionableIds,
        clearFolderIds: [],
        clearPackageIds: [],
        setRule: null,
        setFolder: { ids: actionableIds, folder: target.folder },
        setPackage: null,
      }
    case "package":
      return {
        actionableIds,
        clearFolderIds: [],
        clearPackageIds: [],
        setRule: null,
        setFolder: null,
        setPackage: { ids: actionableIds, packageId: target.packageId },
      }
  }
}

/** Picks the topmost element matching `[data-pending-drop-id]` from an elements stack (such as `elementsFromPoint`). */
export function pickDropElement(
  elements: Iterable<Element>,
): { element: HTMLElement; dropId: string } | null {
  for (const el of elements) {
    if (typeof el.closest !== "function") continue
    const host = el.closest<HTMLElement>("[data-pending-drop-id]")
    if (!host) continue
    const dropId = host.dataset?.pendingDropId ?? host.getAttribute?.("data-pending-drop-id")
    if (dropId) return { element: host, dropId }
  }
  return null
}

/** Clamps floating drag pill screen coordinates cleanly inside the viewport bounds. */
export function clampOverlayPosition(
  clientX: number,
  clientY: number,
  viewportWidth: number,
  viewportHeight: number,
  overlayWidth = DEFAULT_OVERLAY_WIDTH,
  overlayHeight = DEFAULT_OVERLAY_HEIGHT,
): { x: number; y: number } {
  const maxX = Math.max(OVERLAY_VIEWPORT_MARGIN_PX, viewportWidth - overlayWidth - OVERLAY_VIEWPORT_MARGIN_PX)
  const maxY = Math.max(OVERLAY_VIEWPORT_MARGIN_PX, viewportHeight - overlayHeight - OVERLAY_VIEWPORT_MARGIN_PX)
  return {
    x: Math.min(Math.max(OVERLAY_VIEWPORT_MARGIN_PX, clientX + OVERLAY_CURSOR_OFFSET_PX), maxX),
    y: Math.min(Math.max(OVERLAY_VIEWPORT_MARGIN_PX, clientY + OVERLAY_CURSOR_OFFSET_PX), maxY),
  }
}

function findDropElementAtPoint(clientX: number, clientY: number): { element: HTMLElement; dropId: string } | null {
  if (typeof document.elementsFromPoint === "function") {
    const picked = pickDropElement(document.elementsFromPoint(clientX, clientY))
    if (picked) return picked
  }
  for (const el of Array.from(document.querySelectorAll<HTMLElement>("[data-pending-drop-id]")).reverse()) {
    const rect = el.getBoundingClientRect()
    if (rect.width === 0 && rect.height === 0) continue
    if (clientX >= rect.left && clientX <= rect.right && clientY >= rect.top && clientY <= rect.bottom) {
      const dropId = el.dataset.pendingDropId
      if (dropId) return { element: el, dropId }
    }
  }
  return null
}

function dragTitleOf(link: PendingLink): string {
  return link.preview?.video.title ?? link.savedListing?.title ?? linkLabel(link.link)
}

export interface UsePendingDragOptions {
  enabled: boolean
  scrollRef: RefObject<HTMLElement | null>
  links: readonly PendingLink[]
  selection: ReadonlySet<number>
  dropTargets: ReadonlyMap<string, PendingDropTarget>
  destinationOf: ReadonlyMap<number, Destination | undefined>
  rules: readonly FolderRule[] | undefined
  onDrop: (target: PendingDropTarget, draggedLinks: readonly PendingLink[], plan: PendingDropPlan) => void
}

export interface PendingDragController {
  bindDragContainer: RefCallback<HTMLElement>
  dragOverlayRef: RefObject<HTMLDivElement | null>
  activeDrag: ActivePendingDrag | null
}

/**
 * Pointer-based internal drag-and-drop controller for Pending cards and tiles. Uses pointer events rather than HTML5
 * `draggable` so WebView2 external link/file drops (`useLinkDrop`) remain completely undisturbed.
 */
export function usePendingDrag(options: UsePendingDragOptions): PendingDragController {
  const [container, setContainer] = useState<HTMLElement | null>(null)
  const bindDragContainer = useCallback<RefCallback<HTMLElement>>((node) => {
    setContainer((current) => (current === node ? current : node))
  }, [])
  const dragOverlayRef = useRef<HTMLDivElement | null>(null)
  const [activeDrag, setActiveDrag] = useState<ActivePendingDrag | null>(null)
  const pointerPosRef = useRef({ x: 0, y: 0 })

  const optionsRef = useRef(options)
  useLayoutEffect(() => {
    optionsRef.current = options
  })

  const positionOverlay = useCallback((clientX: number, clientY: number) => {
    const overlay = dragOverlayRef.current
    if (!overlay) return
    const { x, y } = clampOverlayPosition(
      clientX,
      clientY,
      window.innerWidth,
      window.innerHeight,
      overlay.offsetWidth || DEFAULT_OVERLAY_WIDTH,
      overlay.offsetHeight || DEFAULT_OVERLAY_HEIGHT,
    )
    overlay.style.transform = `translate3d(${x}px, ${y}px, 0)`
  }, [])

  useLayoutEffect(() => {
    if (!activeDrag) return
    positionOverlay(pointerPosRef.current.x, pointerPosRef.current.y)
  }, [activeDrag, positionOverlay])

  useEffect(() => {
    if (!container) return

    let pendingStart = false
    let active = false
    let pointerId = -1
    let startClientX = 0
    let startClientY = 0
    let curClientX = 0
    let curClientY = 0
    let draggedLinks: PendingLink[] = []
    let scrollEl: HTMLElement = container
    let hoveredDropId: string | null = null
    let hoveredTarget: PendingDropTarget | null = null
    let resyncAfterScroll = false
    let rafId = 0

    const isActionableTarget = (target: PendingDropTarget): boolean => {
      const { destinationOf, rules } = optionsRef.current
      return planPendingDrop(target, draggedLinks, destinationOf, rules).actionableIds.length > 0
    }

    const syncDropMarks = () => {
      const { dropTargets } = optionsRef.current
      for (const el of Array.from(document.querySelectorAll<HTMLElement>("[data-pending-drop-id]")).reverse()) {
        const dropId = el.dataset.pendingDropId
        const target = dropId ? dropTargets.get(dropId) : undefined
        if (target && isActionableTarget(target)) {
          el.setAttribute("data-pending-drop-valid", "true")
        } else {
          el.removeAttribute("data-pending-drop-valid")
        }
        if (dropId && dropId === hoveredDropId) {
          el.setAttribute("data-pending-drop-over", "true")
        } else {
          el.removeAttribute("data-pending-drop-over")
        }
      }
      const draggedIds = new Set(draggedLinks.map((link) => String(link.id)))
      for (const el of container.querySelectorAll<HTMLElement>("[data-pending-drag-id]")) {
        const id = el.dataset.pendingDragId
        if (id && draggedIds.has(id)) el.setAttribute("data-pending-dragging-item", "true")
        else el.removeAttribute("data-pending-dragging-item")
      }
    }

    const clearDomMarks = () => {
      delete document.documentElement.dataset.pendingDragging
      for (const el of document.querySelectorAll<HTMLElement>(
        "[data-pending-drop-valid], [data-pending-drop-over], [data-pending-dragging-item]",
      )) {
        el.removeAttribute("data-pending-drop-valid")
        el.removeAttribute("data-pending-drop-over")
        el.removeAttribute("data-pending-dragging-item")
      }
    }

    const updateHitTest = () => {
      const { dropTargets } = optionsRef.current
      const hit = findDropElementAtPoint(curClientX, curClientY)
      const candidate = hit ? (dropTargets.get(hit.dropId) ?? null) : null
      const valid = candidate !== null && isActionableTarget(candidate)
      const nextDropId = hit && valid ? hit.dropId : null
      const nextTarget = valid ? candidate : null

      if (nextDropId !== hoveredDropId || nextTarget !== hoveredTarget) {
        hoveredDropId = nextDropId
        hoveredTarget = nextTarget
        setActiveDrag((current) => (current ? { ...current, hoveredTarget: nextTarget } : null))
      }
      syncDropMarks()
    }

    const tickAutoScroll = () => {
      if (!active) return
      let scrolled = false
      const scrollRect = scrollEl.getBoundingClientRect()
      if (curClientX >= scrollRect.left && curClientX <= scrollRect.right) {
        const delta = edgeScrollDelta(curClientY, scrollRect.top, scrollRect.bottom)
        if (delta !== 0) {
          const prev = scrollEl.scrollTop
          scrollEl.scrollTop = prev + delta
          if (scrollEl.scrollTop !== prev) scrolled = true
        }
      }
      const sidebarNav = document.querySelector<HTMLElement>("nav [data-pending-drop-id]")?.closest("nav") ?? null
      if (sidebarNav && sidebarNav.scrollHeight > sidebarNav.clientHeight + 1) {
        const navRect = sidebarNav.getBoundingClientRect()
        if (curClientX >= navRect.left && curClientX <= navRect.right) {
          const delta = edgeScrollDelta(curClientY, navRect.top, navRect.bottom)
          if (delta !== 0) {
            const prev = sidebarNav.scrollTop
            sidebarNav.scrollTop = prev + delta
            if (sidebarNav.scrollTop !== prev) scrolled = true
          }
        }
      }
      if (scrolled || resyncAfterScroll) updateHitTest()
      resyncAfterScroll = scrolled
      rafId = window.requestAnimationFrame(tickAutoScroll)
    }

    const cleanup = () => {
      pendingStart = false
      active = false
      draggedLinks = []
      hoveredDropId = null
      hoveredTarget = null
      if (rafId) {
        window.cancelAnimationFrame(rafId)
        rafId = 0
      }
      pointerId = -1
      clearDomMarks()
      setActiveDrag(null)
      window.removeEventListener("pointermove", onPointerMove)
      window.removeEventListener("pointerup", onPointerUp)
      window.removeEventListener("pointercancel", onPointerCancel)
      window.removeEventListener("blur", onCancelDrag)
      window.removeEventListener("keydown", onKeyDown)
    }

    const onCancelDrag = () => {
      cleanup()
    }

    const onPointerCancel = () => {
      cleanup()
    }

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && (active || pendingStart)) {
        event.preventDefault()
        cleanup()
      }
    }

    const onPointerMove = (event: PointerEvent) => {
      if (!pendingStart || event.pointerId !== pointerId) return
      curClientX = event.clientX
      curClientY = event.clientY
      pointerPosRef.current = { x: curClientX, y: curClientY }

      if (!active) {
        if (Math.hypot(curClientX - startClientX, curClientY - startClientY) < DRAG_THRESHOLD_PX) return
        active = true
        window.getSelection()?.removeAllRanges()
        document.documentElement.dataset.pendingDragging = "true"
        syncDropMarks()
        setActiveDrag({
          links: draggedLinks,
          title: dragTitleOf(draggedLinks[0]),
          hoveredTarget: null,
        })
        rafId = window.requestAnimationFrame(tickAutoScroll)
      }

      positionOverlay(curClientX, curClientY)
      updateHitTest()
    }

    const onPointerUp = (event: PointerEvent) => {
      if (!pendingStart || event.pointerId !== pointerId) return
      const wasActive = active
      const carriedLinks = draggedLinks
      // Re-resolve at release coordinates so fast moves onto a target right before mouse-up still drop accurately.
      if (wasActive) {
        curClientX = event.clientX
        curClientY = event.clientY
      }
      const { dropTargets, destinationOf, rules, onDrop } = optionsRef.current
      const releaseHit = wasActive ? findDropElementAtPoint(event.clientX, event.clientY) : null
      const dropTarget = releaseHit ? (dropTargets.get(releaseHit.dropId) ?? null) : null
      const plan =
        wasActive && dropTarget
          ? planPendingDrop(dropTarget, carriedLinks, destinationOf, rules)
          : null

      cleanup()
      if (!wasActive) return

      const stopClick = (clickEvent: MouseEvent) => {
        clickEvent.preventDefault()
        clickEvent.stopPropagation()
      }
      window.addEventListener("click", stopClick, true)
      window.setTimeout(() => window.removeEventListener("click", stopClick, true), 0)

      if (dropTarget && plan && plan.actionableIds.length > 0) {
        onDrop(dropTarget, carriedLinks, plan)
      }
    }

    const onPointerDown = (event: PointerEvent) => {
      if (!optionsRef.current.enabled) return
      if (event.button !== 0 || event.pointerType === "touch") return
      const targetEl = event.target as Element | null
      if (targetEl?.closest("[data-marquee-scope]") !== container) return
      const draggedId = findDraggablePendingId(event.target)
      if (draggedId === null) return

      const { links, selection, scrollRef } = optionsRef.current
      const resolved = resolveDraggedLinks(draggedId, links, selection)
      if (resolved.length === 0) return

      pendingStart = true
      active = false
      pointerId = event.pointerId
      draggedLinks = resolved
      scrollEl = scrollRef.current ?? findScrollContainer(container)
      startClientX = event.clientX
      startClientY = event.clientY
      curClientX = event.clientX
      curClientY = event.clientY
      pointerPosRef.current = { x: event.clientX, y: event.clientY }
      hoveredDropId = null
      hoveredTarget = null

      window.addEventListener("pointermove", onPointerMove)
      window.addEventListener("pointerup", onPointerUp)
      window.addEventListener("pointercancel", onPointerCancel)
      window.addEventListener("blur", onCancelDrag)
      window.addEventListener("keydown", onKeyDown)
    }

    const onDragStart = (event: DragEvent) => {
      const target = event.target as Element | null
      if (!target || typeof target.closest !== "function") return
      if (target.closest("input, textarea")) return
      if (target.closest("[data-pending-drag-id]")) event.preventDefault()
    }

    container.addEventListener("pointerdown", onPointerDown, true)
    container.addEventListener("dragstart", onDragStart, true)
    return () => {
      cleanup()
      container.removeEventListener("pointerdown", onPointerDown, true)
      container.removeEventListener("dragstart", onDragStart, true)
    }
  }, [container, positionOverlay])

  return { bindDragContainer, dragOverlayRef, activeDrag }
}
