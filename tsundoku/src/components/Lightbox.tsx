import { useEffect, useRef, type ReactNode } from "react"
import { createPortal } from "react-dom"
import { ArrowLeft, ChevronLeft, ChevronRight, X } from "lucide-react"
import { shouldDismissOnBackdropClick } from "../multiImagePreview"
import { isTextEntry } from "../shortcuts"
import { strings } from "../strings"
import { IconButton } from "./IconButton"

export interface LightboxProps {
  title: string
  subtitle?: string
  counter?: string
  onBack?: () => void
  backLabel?: string
  toolbar?: ReactNode
  actions?: ReactNode
  footer?: ReactNode
  hasPrev?: boolean
  hasNext?: boolean
  onPrev?: () => void
  onNext?: () => void
  onClose: () => void
  children: ReactNode
}

/**
 * Full-window lightbox overlay sitting directly below the 56 px title bar (`top-14`), shared between the built-in
 * file previewer (`TSUN-008`) and multi-image post gallery (`TSUN-009`).
 */
export function Lightbox({
  title,
  subtitle,
  counter,
  onBack,
  backLabel,
  toolbar,
  actions,
  footer,
  hasPrev = false,
  hasNext = false,
  onPrev,
  onNext,
  onClose,
  children,
}: LightboxProps) {
  const dialogRef = useRef<HTMLDivElement>(null)
  const pointerDownOnBackdrop = useRef(false)

  useEffect(() => {
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null
    dialogRef.current?.focus({ preventScroll: true })
    return () => {
      if (previous?.isConnected) previous.focus({ preventScroll: true })
    }
  }, [])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return
      if (event.key === "Escape") {
        event.preventDefault()
        if (onBack) onBack()
        else onClose()
        return
      }
      if (isTextEntry(document.activeElement)) return
      if (event.key === "ArrowLeft" && hasPrev && onPrev) {
        event.preventDefault()
        onPrev()
      } else if (event.key === "ArrowRight" && hasNext && onNext) {
        event.preventDefault()
        onNext()
      }
    }
    window.addEventListener("keydown", onKeyDown, true)
    return () => window.removeEventListener("keydown", onKeyDown, true)
  }, [hasNext, hasPrev, onBack, onClose, onNext, onPrev])

  return createPortal(
    <div
      ref={dialogRef}
      role="dialog"
      aria-modal="true"
      aria-label={title}
      tabIndex={-1}
      className="fixed inset-x-0 top-14 bottom-0 z-[45] flex flex-col border-t border-line bg-bg/95 outline-none backdrop-blur-sm"
    >
      <header className="flex shrink-0 items-center gap-2 border-b border-line bg-surface px-4 py-2.5">
        {onBack && (
          <IconButton
            label={backLabel ?? strings.filePreview.backToArchive}
            icon={ArrowLeft}
            onClick={onBack}
          />
        )}
        <div className="min-w-0 flex-1">
          <p className="truncate font-semibold text-fg" data-tooltip={title}>
            {title}
          </p>
          {subtitle && (
            <p className="truncate text-xs text-fg-secondary tabular-nums" data-tooltip={subtitle}>
              {subtitle}
            </p>
          )}
        </div>
        {counter && <span className="shrink-0 text-xs font-medium text-fg-muted tabular-nums">{counter}</span>}
        {toolbar && <div className="flex shrink-0 items-center gap-1">{toolbar}</div>}
        {actions && <div className="flex shrink-0 items-center gap-1">{actions}</div>}
        <IconButton label={strings.filePreview.close} icon={X} onClick={onClose} />
      </header>

      <div
        className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden"
        onPointerDown={(event) => {
          pointerDownOnBackdrop.current = event.target === event.currentTarget
        }}
        onClick={(event) => {
          const dismiss = shouldDismissOnBackdropClick(
            pointerDownOnBackdrop.current,
            event.target === event.currentTarget,
            false,
          )
          pointerDownOnBackdrop.current = false
          if (dismiss) onClose()
        }}
      >
        {hasPrev && onPrev && (
          <div className="pointer-events-none absolute inset-y-0 left-3 z-10 flex items-center">
            <IconButton
              label={strings.filePreview.previous}
              icon={ChevronLeft}
              variant="secondary"
              className="pointer-events-auto shadow-md"
              onClick={onPrev}
            />
          </div>
        )}
        {children}
        {hasNext && onNext && (
          <div className="pointer-events-none absolute inset-y-0 right-3 z-10 flex items-center">
            <IconButton
              label={strings.filePreview.next}
              icon={ChevronRight}
              variant="secondary"
              className="pointer-events-auto shadow-md"
              onClick={onNext}
            />
          </div>
        )}
      </div>

      {footer && (
        <footer className="shrink-0 border-t border-line bg-surface px-4 py-2">{footer}</footer>
      )}
    </div>,
    document.body,
  )
}
