import { createPortal } from "react-dom"
import type { Ref } from "react"
import { ArrowRight, Layers, Link } from "lucide-react"
import type { ActivePendingDrag, PendingDropTarget } from "../pendingDrag"
import { strings } from "../strings"

function targetActionLabel(target: PendingDropTarget): string {
  switch (target.kind) {
    case "rule":
      return strings.pending.drag.assignRule(target.label)
    case "defaultRule":
      return strings.pending.drag.clearRule
    case "folder":
      return strings.pending.drag.assignFolder(target.label)
    case "package":
      return strings.pending.drag.assignPackage(target.label)
  }
}

/**
 * Floating cursor-following pill shown while dragging Pending cards or tiles toward Rule, Folder, Package, or
 * sidebar headers (`usePendingDrag`).
 */
export function PendingDragOverlay({
  overlayRef,
  active,
}: {
  overlayRef: Ref<HTMLDivElement>
  active: ActivePendingDrag | null
}) {
  if (!active) return null
  const multiple = active.links.length > 1
  return createPortal(
    <div
      ref={overlayRef}
      data-pending-drag-overlay
      aria-hidden
      className="pointer-events-none fixed top-0 left-0 z-50 flex max-w-72 flex-col gap-1 rounded-md border border-accent bg-bg/95 px-2.5 py-1.5 text-xs text-fg shadow-lg"
    >
      <div className="flex min-w-0 items-center gap-1.5">
        {multiple ? (
          <>
            <Layers size={14} className="shrink-0 text-accent" />
            <span className="rounded-full bg-accent-fill px-1.5 py-0.5 text-[11px] font-semibold text-on-accent tabular-nums">
              {strings.pending.drag.links(active.links.length)}
            </span>
          </>
        ) : (
          <>
            <Link size={14} className="shrink-0 text-accent" />
            <span className="truncate font-medium">{active.title}</span>
          </>
        )}
      </div>
      {active.hoveredTarget && (
        <div className="flex min-w-0 items-center gap-1 text-[11px] font-medium text-accent">
          <ArrowRight size={12} className="shrink-0" />
          <span className="truncate">{targetActionLabel(active.hoveredTarget)}</span>
        </div>
      )}
    </div>,
    document.body,
  )
}
