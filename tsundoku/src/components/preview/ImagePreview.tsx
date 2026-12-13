import { useRef, useState } from "react"
import { Maximize2, Minus, Plus, Scan } from "lucide-react"
import type { ImageZoom } from "../../filePreview"
import { stepImageZoom } from "../../filePreview"
import { strings } from "../../strings"
import { IconButton } from "../IconButton"
import { classes } from "../styles"

interface ImagePreviewProps {
  url: string
  fileName: string
  zoom: ImageZoom
  onZoomChange: (zoom: ImageZoom) => void
  onError?: () => void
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
export function ImagePreview({ url, fileName, zoom, onZoomChange, onError }: ImagePreviewProps) {
  const [pan, setPan] = useState({ x: 0, y: 0 })
  const dragging = useRef<{ startX: number; startY: number; origX: number; origY: number } | null>(null)
  const isZoomed = zoom !== "fit"

  return (
    <div
      className="flex size-full items-center justify-center overflow-auto p-6"
      onDoubleClick={() => {
        setPan({ x: 0, y: 0 })
        onZoomChange(isZoomed ? "fit" : 1)
      }}
      onPointerDown={(event) => {
        if (!isZoomed || event.button !== 0) return
        event.currentTarget.setPointerCapture(event.pointerId)
        dragging.current = { startX: event.clientX, startY: event.clientY, origX: pan.x, origY: pan.y }
      }}
      onPointerMove={(event) => {
        const drag = dragging.current
        if (!drag) return
        setPan({ x: drag.origX + (event.clientX - drag.startX), y: drag.origY + (event.clientY - drag.startY) })
      }}
      onPointerUp={() => {
        dragging.current = null
      }}
      onPointerCancel={() => {
        dragging.current = null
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
