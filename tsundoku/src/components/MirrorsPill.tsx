import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react"
import { createPortal } from "react-dom"
import { ArrowLeftRight, ExternalLink, Globe } from "lucide-react"
import { openWebPage } from "../api"
import type { MirrorEntry } from "../bindings/MirrorEntry"
import { alternateMirrors, displayMirrors, mirrorStatusMeta } from "../mirrors"
import { strings } from "../strings"
import { Button } from "./Button"
import { IconButton } from "./IconButton"
import { SiteIcon } from "./SiteIcon"
import { classes, TILE_BADGE_CLASSES } from "./styles"

const EDGE = 8
const GAP_PX = 4

interface MirrorsPillProps {
  mirrors: readonly MirrorEntry[]
  activeUrl: string
  activeHostName?: string
  onSwitch?: (mirrorUrl: string) => void
  /** `tile` for an icon and a count over a picture, `row` for the `+N Mirrors` pill. */
  variant?: "tile" | "row"
  className?: string
}

/** Compact `+N Mirrors` pill, or a picture's badge, omitted completely when there are no downloadable alternates. */
export function MirrorsPill({
  mirrors,
  activeUrl,
  activeHostName,
  onSwitch,
  variant = "row",
  className,
}: MirrorsPillProps) {
  const buttonRef = useRef<HTMLButtonElement>(null)
  const [open, setOpen] = useState(false)
  const alternates = alternateMirrors(mirrors, activeUrl)
  if (alternates.length === 0) return null
  const onTile = variant === "tile"
  const hint = onTile ? strings.mirrors.available(alternates.length) : strings.mirrors.popoverTitle

  return (
    <>
      <button
        ref={buttonRef}
        type="button"
        aria-expanded={open}
        aria-haspopup="dialog"
        aria-label={onTile ? hint : undefined}
        data-tooltip={hint}
        // A double-click opens the picture's item, which two quick clicks here aren't asking for.
        onDoubleClick={(event) => event.stopPropagation()}
        onClick={(event) => {
          event.stopPropagation()
          setOpen((current) => !current)
        }}
        className={classes(
          "inline-flex shrink-0 cursor-pointer items-center gap-1 px-1.5 py-0.5 font-medium transition-colors focus-visible:outline-2 focus-visible:outline-accent",
          onTile
            ? classes("rounded text-xs tabular-nums", TILE_BADGE_CLASSES)
            : "rounded-full border border-line bg-input text-[11px] leading-none text-fg-secondary hover:border-line-strong hover:bg-input-hover hover:text-fg",
          open && (onTile ? "text-accent" : "border-accent/50 text-fg"),
          className,
        )}
      >
        <ArrowLeftRight size={onTile ? 12 : 10} aria-hidden />
        <span>{onTile ? alternates.length.toLocaleString() : strings.mirrors.pill(alternates.length)}</span>
      </button>
      {open && (
        <MirrorsPopover
          anchorRef={buttonRef}
          mirrors={mirrors}
          activeUrl={activeUrl}
          activeHostName={activeHostName}
          onSwitch={onSwitch}
          onClose={() => setOpen(false)}
        />
      )}
    </>
  )
}

interface MirrorsPopoverProps {
  anchorRef: RefObject<HTMLElement | null>
  mirrors: readonly MirrorEntry[]
  activeUrl: string
  activeHostName?: string
  onSwitch?: (mirrorUrl: string) => void
  onClose: () => void
}

/** Portaled popover listing active primary, downloadable alternates, and reference aliases (mirror page / short link). */
export function MirrorsPopover({
  anchorRef,
  mirrors,
  activeUrl,
  activeHostName,
  onSwitch,
  onClose,
}: MirrorsPopoverProps) {
  const panelRef = useRef<HTMLDivElement>(null)
  const [place, setPlace] = useState<{ x: number; y: number } | null>(null)
  const closeRef = useRef(onClose)
  useLayoutEffect(() => {
    closeRef.current = onClose
  })

  useLayoutEffect(() => {
    const element = panelRef.current
    if (!element) return
    const placeNow = () => {
      const anchor = anchorRef.current?.getBoundingClientRect()
      if (!anchor || anchor.width === 0) {
        closeRef.current()
        return
      }
      const { width, height } = element.getBoundingClientRect()
      const x = Math.max(EDGE, Math.min(anchor.left, window.innerWidth - width - EDGE))
      const below = anchor.bottom + GAP_PX
      const y =
        below + height <= window.innerHeight - EDGE || anchor.top - EDGE < height
          ? Math.max(EDGE, Math.min(below, window.innerHeight - height - EDGE))
          : Math.max(EDGE, anchor.top - GAP_PX - height)
      setPlace({ x, y })
    }
    placeNow()
    window.addEventListener("resize", placeNow)
    return () => window.removeEventListener("resize", placeNow)
  }, [anchorRef])

  useEffect(() => {
    const closeOnOutside = (event: MouseEvent) => {
      if (panelRef.current?.contains(event.target as Node)) return
      if (anchorRef.current?.contains(event.target as Node)) return
      closeRef.current()
    }
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return
      event.preventDefault()
      event.stopPropagation()
      closeRef.current()
    }
    const closeOnScroll = (event: Event) => {
      if (!panelRef.current?.contains(event.target as Node)) closeRef.current()
    }
    document.addEventListener("mousedown", closeOnOutside)
    document.addEventListener("keydown", closeOnEscape)
    document.addEventListener("scroll", closeOnScroll, true)
    return () => {
      document.removeEventListener("mousedown", closeOnOutside)
      document.removeEventListener("keydown", closeOnEscape)
      document.removeEventListener("scroll", closeOnScroll, true)
    }
  }, [anchorRef])

  const entries = displayMirrors(mirrors, activeUrl, activeHostName)

  return createPortal(
    <div
      ref={panelRef}
      role="dialog"
      aria-label={strings.mirrors.popoverTitle}
      style={{ left: place?.x ?? 0, top: place?.y ?? 0 }}
      onClick={(event) => event.stopPropagation()}
      onMouseDown={(event) => event.stopPropagation()}
      className={classes(
        "fixed z-50 flex max-h-[calc(100vh-32px)] w-96 max-w-[calc(100vw-16px)] flex-col gap-2 overflow-y-auto rounded-md border border-line-strong bg-bg p-3 shadow-lg",
        !place && "opacity-0",
      )}
    >
      <h3 className="text-xs font-semibold text-fg-secondary">{strings.mirrors.popoverTitle}</h3>
      <div className="flex flex-col divide-y divide-line">
        {entries.map((entry) => {
          const status = mirrorStatusMeta(entry.status)
          return (
            <div key={entry.url} className="flex items-center gap-2 py-2 first:pt-0.5 last:pb-0.5">
              <SiteIcon
                page={entry.url}
                site={entry.hostName}
                fallback={<Globe size={14} className="shrink-0 text-fg-muted" />}
              />
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5">
                  <span className="truncate text-xs font-medium text-fg">{entry.hostName}</span>
                  {entry.isActive ? (
                    <span className="shrink-0 rounded-full border border-accent/40 bg-accent/10 px-1.5 py-0.5 text-[10px] leading-none font-medium text-accent">
                      {strings.mirrors.active}
                    </span>
                  ) : entry.kind !== "mirror" ? (
                    <span className="shrink-0 text-[11px] text-fg-muted">
                      {strings.mirrors.kind[entry.kind]}
                    </span>
                  ) : (
                    <span className={classes("shrink-0 text-[11px] font-medium", status.toneClass)}>
                      {status.label}
                    </span>
                  )}
                </div>
                <p className="truncate text-[11px] text-fg-muted" data-tooltip={entry.displayUrl}>
                  {entry.displayUrl}
                </p>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                {!entry.isActive && entry.kind === "mirror" && onSwitch && (
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => {
                      onClose()
                      onSwitch(entry.url)
                    }}
                  >
                    {strings.mirrors.useThisMirror}
                  </Button>
                )}
                <IconButton
                  label={strings.openLink}
                  icon={ExternalLink}
                  onClick={() => void openWebPage(entry.url)}
                />
              </div>
            </div>
          )
        })}
      </div>
    </div>,
    document.body,
  )
}
