import { useEffect, useState, type RefObject } from "react"

/** How long a first click (or Delete press) stays armed before resetting on its own, in milliseconds. */
export const TWO_STEP_CONFIRM_MS = 3000

/** Which target is currently armed for confirmation (`null` when unarmed). */
export type ArmedConfirmState = string | null

/** Keeps `armedKey` only while confirmations are enabled and the target still matches; otherwise resets to `null`. */
export function resolveArmedState(
  armedKey: ArmedConfirmState,
  targetKey: string | null,
  enabled: boolean,
): ArmedConfirmState {
  return enabled && armedKey !== null && targetKey !== null && armedKey === targetKey ? armedKey : null
}

/** Advances a two-step confirmation: the first activation arms `targetKey`, the second confirms it. */
export function stepTwoStepConfirm(
  armedKey: ArmedConfirmState,
  targetKey: string | null,
  enabled: boolean,
): { next: ArmedConfirmState; confirmed: boolean } {
  if (!enabled || targetKey === null) return { next: null, confirmed: false }
  if (resolveArmedState(armedKey, targetKey, enabled) === targetKey) {
    return { next: null, confirmed: true }
  }
  return { next: targetKey, confirmed: false }
}

/** Identifies the exact set of link IDs a bulk confirm acts on, so changing the group or selection disarms it. */
export function confirmTargetForIds(ids: readonly number[]): string {
  return ids.join(",")
}

/** Stable key identifying a confirmable menu item at its position and target. */
export function menuConfirmTarget(
  index: number,
  item: { confirmLabel?: string; confirmTarget?: string; label: string } | undefined,
): string | null {
  if (!item?.confirmLabel) return null
  return `${index}:${item.confirmTarget ?? item.label}`
}

interface UseTwoStepConfirmOptions {
  targetKey: string | null
  enabled?: boolean
  containerRef?: RefObject<HTMLElement | null>
  timeoutMs?: number
}

/**
 * Two-step confirmation for bulk destructive buttons and heading icons: the first activation arms the control in
 * danger red, and the second executes `onConfirm`. Resets after ~3 seconds, on Escape, window blur, clicking/focusing
 * outside `containerRef`, or whenever `targetKey` changes or `enabled` becomes false.
 */
export function useTwoStepConfirm({
  targetKey,
  enabled = true,
  containerRef,
  timeoutMs = TWO_STEP_CONFIRM_MS,
}: UseTwoStepConfirmOptions) {
  const [armedKey, setArmedKey] = useState<ArmedConfirmState>(null)
  if (armedKey !== null && resolveArmedState(armedKey, targetKey, enabled) === null) {
    setArmedKey(null)
  }
  const armed = resolveArmedState(armedKey, targetKey, enabled) !== null

  useEffect(() => {
    if (!armed) return
    const reset = () => setArmedKey(null)
    const timer = window.setTimeout(reset, timeoutMs)
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") reset()
    }
    const onOutside = (event: Event) => {
      const element = containerRef?.current
      if (element && !element.contains(event.target as Node)) reset()
    }
    window.addEventListener("keydown", onKeyDown)
    window.addEventListener("blur", reset)
    document.addEventListener("mousedown", onOutside, true)
    document.addEventListener("focusin", onOutside)
    return () => {
      window.clearTimeout(timer)
      window.removeEventListener("keydown", onKeyDown)
      window.removeEventListener("blur", reset)
      document.removeEventListener("mousedown", onOutside, true)
      document.removeEventListener("focusin", onOutside)
    }
  }, [armed, containerRef, timeoutMs])

  return {
    armed,
    trigger: (onConfirm: () => void) => {
      const { next, confirmed } = stepTwoStepConfirm(armedKey, targetKey, enabled)
      setArmedKey(next)
      if (confirmed) onConfirm()
    },
    disarm: () => setArmedKey(null),
  }
}
