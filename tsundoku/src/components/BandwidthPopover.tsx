import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react"
import { createPortal } from "react-dom"
import { useSaveDownloadOptions, useSaveTorrentOptions } from "../queries"
import { NO_LIMIT } from "../speedLimits"
import { strings } from "../strings"
import { speedLimitField } from "../torrents"
import { AtOnceSelect } from "./AtOnceSelect"
import { SpeedLimitField } from "./SpeedLimitInput"
import { StatusMessage } from "./StatusMessage"
import { classes } from "./styles"

/** Room kept from the window's edges, in pixels. */
const EDGE = 8
/** Gap between the title-bar button and the popover, in pixels. */
const GAP_PX = 4

type PopoverPlace = { x: number; y: number }

interface BandwidthPopoverProps {
  anchorRef: RefObject<HTMLButtonElement | null>
  onClose: (why: "escape" | "elsewhere") => void
}

/**
 * Title-bar quick-control popover for Downloads and Torrents speed limits and concurrency counts. Portaled so it stays
 * above views and inside the window; `Esc` cancels any uncommitted draft, while clicking outside blurs to commit
 * valid input before closing.
 */
export function BandwidthPopover({ anchorRef, onClose }: BandwidthPopoverProps) {
  const panel = useRef<HTMLDivElement>(null)
  const [place, setPlace] = useState<PopoverPlace | null>(null)
  const { options: downloadOptions, save: saveDownloads, error: downloadError } = useSaveDownloadOptions()
  const { options: torrentOptions, save: saveTorrents, error: torrentError } = useSaveTorrentOptions()

  const close = useRef(onClose)
  useLayoutEffect(() => {
    close.current = onClose
  })

  useLayoutEffect(() => {
    const element = panel.current
    if (!element) return
    const placeNow = () => {
      const anchor = anchorRef.current?.getBoundingClientRect()
      if (!anchor || anchor.width === 0) {
        close.current("elsewhere")
        return
      }
      const { width, height } = element.getBoundingClientRect()
      const x = Math.max(EDGE, Math.min(anchor.right - width, window.innerWidth - width - EDGE))
      const y = Math.max(EDGE, Math.min(anchor.bottom + GAP_PX, window.innerHeight - height - EDGE))
      setPlace({ x, y })
    }
    placeNow()
    window.addEventListener("resize", placeNow)
    return () => window.removeEventListener("resize", placeNow)
  }, [anchorRef])

  useEffect(() => {
    const closeOnOutsideClick = (event: MouseEvent) => {
      if (panel.current?.contains(event.target as Node)) return
      const active = document.activeElement
      if (active instanceof HTMLElement && panel.current?.contains(active)) {
        active.blur()
      }
      close.current("elsewhere")
    }
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return
      event.preventDefault()
      event.stopPropagation()
      close.current("escape")
    }
    document.addEventListener("mousedown", closeOnOutsideClick)
    document.addEventListener("keydown", closeOnEscape)
    return () => {
      document.removeEventListener("mousedown", closeOnOutsideClick)
      document.removeEventListener("keydown", closeOnEscape)
    }
  }, [])

  return createPortal(
    <div
      ref={panel}
      role="dialog"
      aria-label={strings.bandwidth.popover.label}
      style={{ left: place?.x ?? 0, top: place?.y ?? 0 }}
      className={classes(
        "fixed z-50 flex max-h-[calc(100vh-72px)] w-88 max-w-[calc(100vw-16px)] flex-col gap-3.5 overflow-y-auto rounded-md border border-line-strong bg-bg p-4 shadow-lg",
        !place && "opacity-0",
      )}
    >
      <div className="flex flex-col gap-2.5">
        <h3 className="text-xs font-semibold text-fg-secondary">{strings.bandwidth.popover.downloads}</h3>
        <SpeedLimitField
          id="popover-rate-limit"
          label={strings.settings.rateLimit}
          plainUnit="B"
          compact
          saved={downloadOptions?.rateLimit ?? ""}
          disabled={!downloadOptions}
          onSave={(rateLimit) => saveDownloads({ rateLimit })}
        />
        <div className="grid grid-cols-2 gap-3">
          <div className="flex flex-col gap-1">
            <label htmlFor="popover-at-once" className="text-xs font-medium text-fg">
              {strings.settings.atOnce}
            </label>
            <AtOnceSelect
              id="popover-at-once"
              className="w-full"
              value={downloadOptions?.atOnce ?? 2}
              disabled={!downloadOptions}
              onChange={(atOnce) => void saveDownloads({ atOnce })}
            />
          </div>
          <div className="flex flex-col gap-1">
            <label htmlFor="popover-site-at-once" className="text-xs font-medium text-fg">
              {strings.settings.perSite}
            </label>
            <AtOnceSelect
              id="popover-site-at-once"
              className="w-full"
              value={downloadOptions?.siteAtOnce ?? NO_LIMIT}
              disabled={!downloadOptions}
              onChange={(siteAtOnce) => void saveDownloads({ siteAtOnce })}
            />
          </div>
        </div>
      </div>

      <div className="flex flex-col gap-2.5 border-t border-line pt-3">
        <h3 className="text-xs font-semibold text-fg-secondary">{strings.bandwidth.popover.torrents}</h3>
        <SpeedLimitField
          id="popover-torrent-download-limit"
          label={strings.settings.downloadLimit}
          plainUnit="K"
          compact
          saved={speedLimitField(torrentOptions?.downloadLimit ?? null)}
          disabled={!torrentOptions}
          onSave={(downloadLimit) => saveTorrents({ downloadLimit })}
        />
        <SpeedLimitField
          id="popover-torrent-upload-limit"
          label={strings.settings.uploadLimit}
          plainUnit="K"
          compact
          saved={speedLimitField(torrentOptions?.uploadLimit ?? null)}
          disabled={!torrentOptions}
          onSave={(uploadLimit) => saveTorrents({ uploadLimit })}
        />
        <div className="flex flex-col gap-1">
          <label htmlFor="popover-torrents-at-once" className="text-xs font-medium text-fg">
            {strings.settings.torrentsAtOnce}
          </label>
          <AtOnceSelect
            id="popover-torrents-at-once"
            className="w-36"
            value={torrentOptions?.downloadsAtOnce ?? 3}
            disabled={!torrentOptions}
            onChange={(downloadsAtOnce) => void saveTorrents({ downloadsAtOnce })}
          />
        </div>
      </div>

      <p className="border-t border-line pt-2.5 text-xs text-fg-muted">{strings.bandwidth.popover.timingHint}</p>
      {downloadError && <StatusMessage tone="danger" {...downloadError} />}
      {torrentError && <StatusMessage tone="danger" {...torrentError} />}
    </div>,
    document.body,
  )
}
