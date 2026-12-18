import { useRef, useState } from "react"
import { Maximize2, Minus, Plus, Scan } from "lucide-react"
import type { ImageZoom } from "../../filePreview"
import { stepImageZoom } from "../../filePreview"
import { shouldDismissOnBackdropClick } from "../../multiImagePreview"
import { strings } from "../../strings"
import { IconButton } from "../IconButton"
import { classes } from "../styles"

interface ImagePreviewProps {
  url: string
  fileName: string
  zoom: ImageZoom
  onZoomChange: (zoom: ImageZoom) => void
  onError?: () => void
  onBackdropClick?: () => void
  paddingClassName?: string
}

export function ImagePreviewToolbar({
  zoom,
  onZoomChange,
}: {
  zoom: ImageZoom
  onZoomChange: (zoom: ImageZoom) => void
}) {
  const text = strings.filePreview
  return (
    <div className="flex items-center gap-1 rounded-md border border-line bg-input px-1 py-0.5">
      <IconButton label={text.zoomOut} icon={Minus} onClick={() => onZoomChange(stepImageZoom(zoom, -1))} />
      <span className="min-w-12 text-center text-xs text-fg-secondary tabular-nums">
        {zoom === "fit" ? text.fitToScreen : `${Math.round(zoom * 100)}%`}
      </span>
      <IconButton label={text.zoomIn} icon={Plus} onClick={() => onZoomChange(stepImageZoom(zoom, 1))} />
      <IconButton
        label={zoom === "fit" ? text.actualSize : text.fitToScreen}
        icon={zoom === "fit" ? Maximize2 : Scan}
        onClick={() => onZoomChange(zoom === "fit" ? 1 : "fit")}
      />
    </div>
  )
}

/** Zoomable image canvas. SVGs stay strictly inside `<img>` (never inline DOM or scripts). */
export function ImagePreview({
  url,
  fileName,
  zoom,
  onZoomChange,
  onError,
  onBackdropClick,
  paddingClassName = "p-6",
}: ImagePreviewProps) {
  const [pan, setPan] = useState({ x: 0, y: 0 })
  const dragging = useRef<{ startX: number; startY: number; origX: number; origY: number } | null>(null)
  const pointerDownOnBackdrop = useRef(false)
  const didDrag = useRef(false)
  const isZoomed = zoom !== "fit"

  return (
    <div
      className={classes("flex size-full items-center justify-center overflow-auto", paddingClassName)}
      onDoubleClick={(event) => {
        if (event.target === event.currentTarget) return
        setPan({ x: 0, y: 0 })
        onZoomChange(isZoomed ? "fit" : 1)
      }}
      onPointerDown={(event) => {
        pointerDownOnBackdrop.current = event.target === event.currentTarget
        didDrag.current = false
        if (!isZoomed || event.button !== 0 || pointerDownOnBackdrop.current) return
        event.currentTarget.setPointerCapture(event.pointerId)
        dragging.current = { startX: event.clientX, startY: event.clientY, origX: pan.x, origY: pan.y }
      }}
      onPointerMove={(event) => {
        const drag = dragging.current
        if (!drag) return
        if (Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY) > 4) {
          didDrag.current = true
        }
        setPan({ x: drag.origX + (event.clientX - drag.startX), y: drag.origY + (event.clientY - drag.startY) })
      }}
      onPointerUp={() => {
        dragging.current = null
      }}
      onPointerCancel={() => {
        dragging.current = null
        pointerDownOnBackdrop.current = false
      }}
      onClick={(event) => {
        const dismiss = shouldDismissOnBackdropClick(
          pointerDownOnBackdrop.current,
          event.target === event.currentTarget,
          didDrag.current,
        )
        pointerDownOnBackdrop.current = false
        didDrag.current = false
        if (dismiss) onBackdropClick?.()
      }}
    >
      <img
        src={url}
        alt={fileName}
        draggable={false}
        referrerPolicy="no-referrer"
        onError={onError}
        style={
          zoom === "fit"
            ? undefined
            : { transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`, transformOrigin: "center" }
        }
        className={classes(
          "select-none rounded-sm shadow-md transition-transform duration-150 motion-reduce:transition-none",
          zoom === "fit" ? "max-h-full max-w-full object-contain" : "max-h-none max-w-none cursor-grab active:cursor-grabbing",
        )}
      />
    </div>
  )
}
