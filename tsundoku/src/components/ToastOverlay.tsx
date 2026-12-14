import { useCallback, useEffect, useRef, useState } from "react"
import { AlertTriangle, CheckCircle2, Info, X, XCircle } from "lucide-react"
import {
  dismissToastNotification,
  getToastNotifications,
  hideToastOverlay,
  onAppearanceChanged,
  onToastNotificationsChanged,
  openToastNotification,
  resizeToastOverlay,
} from "../api"
import type { NotificationToast } from "../bindings/NotificationToast"
import type { NotificationTone } from "../bindings/NotificationTone"
import { strings } from "../strings"
import { applyAccent, applyTheme } from "../theme"
import {
  finishToastExit,
  notificationTargetLabel,
  reconcileToastEntries,
  TOAST_DURATION_MS,
  TOAST_EXIT_MS,
  type RenderedToast,
} from "../toastOverlay"

const TONE_ACCENTS: Record<NotificationTone, { bar: string; icon: string; Icon: typeof Info }> = {
  info: { bar: "bg-accent", icon: "text-accent", Icon: Info },
  success: { bar: "bg-success", icon: "text-success", Icon: CheckCircle2 },
  warning: { bar: "bg-warning", icon: "text-warning", Icon: AlertTriangle },
  error: { bar: "bg-danger", icon: "text-danger", Icon: XCircle },
}

/**
 * Custom stacking toast overlay (`?window=toasts`): hosts up to 5 compact Fluent-styled notification cards anchored
 * bottom-right above the taskbar, dynamically resizing the transparent window as cards enter or leave.
 */
export function ToastOverlay() {
  const [entries, setEntries] = useState<RenderedToast[]>([])
  const [locallyDismissed, setLocallyDismissed] = useState<Set<number>>(() => new Set())
  const containerRef = useRef<HTMLDivElement | null>(null)
  const exitTimersRef = useRef<Map<number, number>>(new Map())

  const applyIncoming = useCallback((incoming: readonly NotificationToast[]) => {
    setLocallyDismissed((dismissed) => {
      if (dismissed.size === 0) return dismissed
      const incomingIds = new Set(incoming.map((toast) => toast.id))
      const next = new Set([...dismissed].filter((id) => incomingIds.has(id)))
      return next.size === dismissed.size ? dismissed : next
    })
    setEntries((previous) => {
      const next = reconcileToastEntries(previous, incoming)
      for (const entry of next) {
        if (entry.exiting && !exitTimersRef.current.has(entry.toast.id)) {
          const id = entry.toast.id
          const handle = window.setTimeout(() => {
            exitTimersRef.current.delete(id)
            setEntries((latest) => finishToastExit(latest, id))
          }, TOAST_EXIT_MS)
          exitTimersRef.current.set(id, handle)
        } else if (!entry.exiting) {
          const existing = exitTimersRef.current.get(entry.toast.id)
          if (existing !== undefined) {
            window.clearTimeout(existing)
            exitTimersRef.current.delete(entry.toast.id)
          }
        }
      }
      return next
    })
  }, [])

  useEffect(() => {
    const timers = exitTimersRef.current
    return () => {
      for (const handle of timers.values()) window.clearTimeout(handle)
      timers.clear()
    }
  }, [])

  useEffect(() => {
    let active = true
    void getToastNotifications().then((initial) => {
      if (active) applyIncoming(initial)
    })
    const unlistenToasts = onToastNotificationsChanged((next) => {
      if (active) applyIncoming(next)
    })
    const unlistenAppearance = onAppearanceChanged((appearance) => {
      if (!active) return
      applyTheme(appearance.theme)
      applyAccent(appearance.accent, appearance.customAccent)
    })
    return () => {
      active = false
      void unlistenToasts.then((unlisten) => unlisten())
      void unlistenAppearance.then((unlisten) => unlisten())
    }
  }, [applyIncoming])

  const visibleEntries = entries.filter((entry) => !locallyDismissed.has(entry.toast.id))

  useEffect(() => {
    if (visibleEntries.length === 0) {
      void hideToastOverlay()
    }
  }, [visibleEntries.length])

  useEffect(() => {
    if (visibleEntries.length === 0) return
    const node = containerRef.current
    if (!node) return
    const measure = () => {
      const height = Math.ceil(node.getBoundingClientRect().height)
      if (height > 0) void resizeToastOverlay(height)
    }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(node)
    return () => observer.disconnect()
  }, [visibleEntries.length])

  const dismiss = useCallback((id: number) => {
    setLocallyDismissed((previous) => new Set(previous).add(id))
    void dismissToastNotification(id)
  }, [])

  const open = useCallback((toast: NotificationToast) => {
    setLocallyDismissed((previous) => new Set(previous).add(toast.id))
    void openToastNotification(toast.id, toast.target)
  }, [])

  return (
    <div
      ref={containerRef}
      role="region"
      aria-label={strings.notifications.region}
      className={
        visibleEntries.length > 0
          ? "flex w-full flex-col justify-end gap-2 p-3 select-none"
          : "w-full select-none"
      }
    >
      {visibleEntries.map(({ toast, exiting }) => (
        <ToastCard key={toast.id} toast={toast} exiting={exiting} onDismiss={dismiss} onOpen={open} />
      ))}
    </div>
  )
}

interface ToastCardProps {
  toast: NotificationToast
  exiting: boolean
  onDismiss: (id: number) => void
  onOpen: (toast: NotificationToast) => void
}

function ToastCard({ toast, exiting, onDismiss, onOpen }: ToastCardProps) {
  const [hovered, setHovered] = useState(false)
  const timerState = useRef<{ revision: number; remaining: number; startedAt: number | null }>({
    revision: toast.revision,
    remaining: TOAST_DURATION_MS,
    startedAt: null,
  })

  useEffect(() => {
    if (exiting) return
    const state = timerState.current
    if (state.revision !== toast.revision) {
      state.revision = toast.revision
      state.remaining = TOAST_DURATION_MS
      state.startedAt = null
    }
    if (hovered || state.remaining <= 0) return
    state.startedAt = Date.now()
    const handle = window.setTimeout(() => {
      state.startedAt = null
      state.remaining = 0
      onDismiss(toast.id)
    }, state.remaining)
    return () => {
      window.clearTimeout(handle)
      if (state.startedAt !== null) {
        state.remaining = Math.max(0, state.remaining - (Date.now() - state.startedAt))
        state.startedAt = null
      }
    }
  }, [toast.id, toast.revision, exiting, hovered, onDismiss])

  const { bar, icon, Icon } = TONE_ACCENTS[toast.tone]
  const targetLabel = notificationTargetLabel(toast.target)

  return (
    <div
      data-toast-id={toast.id}
      data-toast-kind={toast.kind}
      data-hovered={hovered ? "true" : "false"}
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      onClick={() => onOpen(toast)}
      onContextMenu={(event) => {
        event.preventDefault()
        onDismiss(toast.id)
      }}
      className={`group relative flex cursor-pointer items-start gap-2.5 overflow-hidden rounded-lg border border-line-strong bg-[light-dark(#ffffff,#2b2b2b)] p-3 text-fg shadow-lg transition-colors hover:border-accent ${
        exiting ? "toast-card-exit" : "toast-card-enter"
      }`}
    >
      <span className={`absolute inset-y-0 left-0 w-1 ${bar}`} aria-hidden="true" />
      <Icon size={16} className={`mt-0.5 ml-1 shrink-0 ${icon}`} aria-hidden="true" />
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          <p className="min-w-0 flex-1 truncate text-sm font-semibold">{toast.title}</p>
          {toast.count > 1 && toast.revision > 0 && (
            <span className="shrink-0 rounded-full bg-accent-fill px-1.5 py-0.5 text-[11px] leading-none font-medium text-on-accent tabular-nums">
              ×{toast.count}
            </span>
          )}
        </div>
        <p className="mt-0.5 line-clamp-2 text-xs text-fg-secondary">{toast.body}</p>
        <p className="mt-1 text-[11px] text-fg-muted opacity-0 transition-opacity group-hover:opacity-100">
          {strings.notifications.openIn(targetLabel)}
        </p>
      </div>
      <button
        type="button"
        aria-label={strings.notifications.dismiss}
        onClick={(event) => {
          event.stopPropagation()
          onDismiss(toast.id)
        }}
        className="-mt-1 -mr-1 flex size-6 shrink-0 items-center justify-center rounded text-fg-muted transition-colors hover:bg-input hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
      >
        <X size={14} aria-hidden="true" />
      </button>
    </div>
  )
}
