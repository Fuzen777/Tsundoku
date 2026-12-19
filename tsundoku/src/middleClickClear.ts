export const MIDDLE_MOUSE_BUTTON = 1

export interface MiddleClickEvent {
  button: number
  preventDefault: () => void
  stopPropagation: () => void
}

export interface MiddleClickClearOption {
  active: boolean
  onClear: () => void
}

export interface MiddleClickClearOptions {
  active?: boolean
  preventAutoscrollWhenInactive?: boolean
}

export interface MiddleClickClearProps {
  onMouseDown: (event: MiddleClickEvent) => void
  onAuxClick: (event: MiddleClickEvent) => void
}

/**
 * Returns `onMouseDown` and `onAuxClick` handlers that let middle-click clear or reset a filter control
 * while suppressing Windows WebView2's 4-way autoscroll wheel.
 */
export function middleClickClearProps(
  onClear: () => void,
  options?: MiddleClickClearOptions,
): MiddleClickClearProps {
  const active = options?.active ?? true
  const preventAutoscrollWhenInactive = options?.preventAutoscrollWhenInactive ?? true

  return {
    onMouseDown(event) {
      if (event.button === MIDDLE_MOUSE_BUTTON && (active || preventAutoscrollWhenInactive)) {
        event.preventDefault()
      }
    },
    onAuxClick(event) {
      if (event.button !== MIDDLE_MOUSE_BUTTON) return
      if (active) {
        event.preventDefault()
        event.stopPropagation()
        onClear()
      } else if (preventAutoscrollWhenInactive) {
        event.preventDefault()
      }
    },
  }
}
