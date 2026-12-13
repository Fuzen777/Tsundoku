import type { NotificationTarget } from "./bindings/NotificationTarget"
import type { NotificationToast } from "./bindings/NotificationToast"
import { strings } from "./strings"

/** How long a custom notification toast stays visible while not hovered. */
export const TOAST_DURATION_MS = 4000

/** Exit animation length before an unmounted card leaves the overlay stack. */
export const TOAST_EXIT_MS = 180

export interface RenderedToast {
  toast: NotificationToast
  exiting: boolean
}

/** Merges the authoritative backend `incoming` snapshot with currently animating `exiting` entries so removed toasts
 * slide out smoothly instead of vanishing abruptly. */
export function reconcileToastEntries(
  current: readonly RenderedToast[],
  incoming: readonly NotificationToast[],
): RenderedToast[] {
  const activeById = new Map<number, NotificationToast>()
  for (const toast of incoming) activeById.set(toast.id, toast)

  const seen = new Set<number>()
  const merged: RenderedToast[] = []
  for (const entry of current) {
    const updated = activeById.get(entry.toast.id)
    if (updated) {
      merged.push({ toast: updated, exiting: false })
      seen.add(updated.id)
    } else {
      merged.push({ toast: entry.toast, exiting: true })
    }
  }
  for (const toast of incoming) {
    if (!seen.has(toast.id)) {
      merged.push({ toast, exiting: false })
    }
  }
  return merged
}

/** Drops an entry after its exit transition finishes, unless the backend pushed the same id again. */
export function finishToastExit(current: readonly RenderedToast[], id: number): RenderedToast[] {
  return current.filter((entry) => !(entry.toast.id === id && entry.exiting))
}

/** Localized destination name shown on hover/accessibility hint for a toast target view. */
export function notificationTargetLabel(target: NotificationTarget): string {
  return strings.notifications.targets[target]
}
