import { useEffect, useLayoutEffect, useRef, useState } from "react"
import { createPortal } from "react-dom"
import { Check, ChevronDown, Cookie } from "lucide-react"
import type { CookieAttribution } from "../bindings/CookieAttribution"
import type { CookieSource } from "../bindings/CookieSource"
import type { DiscoveredCookieSource } from "../bindings/DiscoveredCookieSource"
import {
  containerColorDotClass,
  cookieSourceKey,
  findDiscoveredCookieSource,
  formatCookieAttributionLabel,
  formatCookieSourceLabel,
  formatCookieSourceOption,
  groupDiscoveredCookieSources,
  normalizeCookieSource,
  parseCookieSourceKey,
  sameCookieSource,
  shouldCloseOnScroll,
} from "../cookieSources"
import { useBrowserCookieSources } from "../queries"
import { strings } from "../strings"
import { SelectInput } from "./Field"
import { classes } from "./styles"

const POPOVER_EDGE = 8
const POPOVER_GAP = 4

interface CookieSourceSelectProps {
  id?: string
  value: CookieSource | null
  cookieSources?: readonly DiscoveredCookieSource[]
  includeDefaultOption?: boolean
  defaultLabel?: string
  disabled?: boolean
  className?: string
  "aria-label"?: string
  onChange: (value: CookieSource | null) => void
}

/** Unified Cookie Source selector grouped by browser, shared across Preview Card, Edit Feed, Rules, and Settings. */
export function CookieSourceSelect({
  id,
  value,
  cookieSources: providedSources,
  includeDefaultOption = true,
  defaultLabel = strings.cookieSources.useSetting,
  disabled = false,
  className,
  "aria-label": ariaLabel = strings.cookieSources.label,
  onChange,
}: CookieSourceSelectProps) {
  const { data: fetchedSources = [] } = useBrowserCookieSources()
  const sources = providedSources ?? fetchedSources
  const normalizedValue = normalizeCookieSource(value)
  const selectedKey = cookieSourceKey(normalizedValue)
  const matched = findDiscoveredCookieSource(normalizedValue, sources)
  const effectiveKey = matched ? cookieSourceKey(matched.source) : selectedKey
  const missingSaved = Boolean(normalizedValue) && !matched
  const fallbackLabel = normalizedValue ? formatCookieSourceLabel(normalizedValue, sources) : null
  const groups = groupDiscoveredCookieSources(sources)

  return (
    <SelectInput
      id={id}
      aria-label={ariaLabel}
      data-tooltip={ariaLabel}
      className={className}
      value={effectiveKey}
      disabled={disabled}
      onChange={(event) => onChange(parseCookieSourceKey(event.target.value))}
    >
      {includeDefaultOption && <option value="">{defaultLabel}</option>}
      {groups.map((group) => (
        <optgroup key={group.browser} label={group.label}>
          {group.items.map((item) => {
            const key = cookieSourceKey(item.source)
            return (
              <option key={key} value={key}>
                {formatCookieSourceOption(item)}
              </option>
            )
          })}
        </optgroup>
      ))}
      {missingSaved && normalizedValue && fallbackLabel && (
        <option value={selectedKey}>{fallbackLabel}</option>
      )}
    </SelectInput>
  )
}

interface CookieSourceSwitcherProps {
  value: CookieSource | null
  resolvedCookies?: CookieAttribution | null
  cookieSources?: readonly DiscoveredCookieSource[]
  disabled?: boolean
  compact?: boolean
  className?: string
  onChange: (value: CookieSource | null) => void
}

/**
 * Clickable cookie attribution pill + 1-click popover switcher shown on ListingPicker, Feeds cards, and Pending rows.
 * Shows the active resolved `Browser · Profile · Container` (with subtle `Auto` indicator when Automatic picked it)
 * so the user can verify and switch cookie accounts in one click without nesting inside other card buttons.
 */
export function CookieSourceSwitcher({
  value,
  resolvedCookies = null,
  cookieSources: providedSources,
  disabled = false,
  compact = false,
  className,
  onChange,
}: CookieSourceSwitcherProps) {
  const { data: fetchedSources = [] } = useBrowserCookieSources()
  const sources = providedSources ?? fetchedSources
  const normalizedValue = normalizeCookieSource(value)
  const matchedExplicit = findDiscoveredCookieSource(normalizedValue, sources)
  const isAutomatic = normalizedValue === null

  const explicitLabel = formatCookieSourceLabel(normalizedValue, sources)
  const attributionLabel = formatCookieAttributionLabel(resolvedCookies, sources)
  const displayLabel = explicitLabel ?? attributionLabel ?? strings.cookieSources.automatic

  const dotColor = containerColorDotClass(
    matchedExplicit?.containerColor ?? (isAutomatic ? resolvedCookies?.containerColor : null),
  )

  const tooltip = explicitLabel
    ? strings.cookieSources.resolvedHint(explicitLabel, false)
    : attributionLabel
      ? strings.cookieSources.resolvedHint(attributionLabel, true)
      : strings.cookieSources.automaticUnresolvedHint

  const buttonRef = useRef<HTMLButtonElement>(null)
  const panelRef = useRef<HTMLDivElement>(null)
  const [open, setOpen] = useState(false)
  const [position, setPosition] = useState<{ x: number; y: number } | null>(null)

  useLayoutEffect(() => {
    if (!open || !buttonRef.current || !panelRef.current) return
    const trigger = buttonRef.current.getBoundingClientRect()
    const { width, height } = panelRef.current.getBoundingClientRect()
    const fitsBelow = trigger.bottom + POPOVER_GAP + height <= window.innerHeight - POPOVER_EDGE
    const y = fitsBelow
      ? trigger.bottom + POPOVER_GAP
      : Math.max(POPOVER_EDGE, trigger.top - POPOVER_GAP - height)
    const x = Math.max(POPOVER_EDGE, Math.min(trigger.right - width, window.innerWidth - width - POPOVER_EDGE))
    setPosition({ x, y })
  }, [open, sources.length])

  useEffect(() => {
    if (!open) return
    const handlePointerDown = (event: PointerEvent) => {
      const target = event.target as Node | null
      if (buttonRef.current?.contains(target) || panelRef.current?.contains(target)) return
      setOpen(false)
    }
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return
      event.preventDefault()
      event.stopPropagation()
      setOpen(false)
      buttonRef.current?.focus()
    }
    const handleResize = () => setOpen(false)
    const handleScroll = (event: Event) => {
      if (shouldCloseOnScroll(panelRef.current, event.target)) setOpen(false)
    }
    window.addEventListener("pointerdown", handlePointerDown, true)
    window.addEventListener("keydown", handleKeyDown, true)
    window.addEventListener("resize", handleResize)
    window.addEventListener("scroll", handleScroll, true)
    return () => {
      window.removeEventListener("pointerdown", handlePointerDown, true)
      window.removeEventListener("keydown", handleKeyDown, true)
      window.removeEventListener("resize", handleResize)
      window.removeEventListener("scroll", handleScroll, true)
    }
  }, [open])

  const groups = groupDiscoveredCookieSources(sources)

  const pick = (next: CookieSource | null) => {
    setOpen(false)
    if (!sameCookieSource(value, next)) {
      onChange(next)
    }
  }

  return (
    <>
      <button
        ref={buttonRef}
        type="button"
        disabled={disabled}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={`${strings.cookieSources.label}: ${displayLabel}`}
        data-tooltip={tooltip}
        onPointerDown={(event) => event.stopPropagation()}
        onDoubleClick={(event) => event.stopPropagation()}
        onClick={(event) => {
          event.stopPropagation()
          setPosition(null)
          setOpen((current) => !current)
        }}
        className={classes(
          "inline-flex max-w-60 shrink-0 items-center gap-1.5 rounded-md border border-line bg-input text-xs font-medium text-fg-secondary transition-colors",
          "hover:border-line-strong hover:bg-input-hover hover:text-fg focus-visible:outline-2 focus-visible:outline-accent disabled:opacity-40",
          compact ? "h-6 px-2 text-[11px]" : "h-7 px-2",
          className,
        )}
      >
        {dotColor ? (
          <span className={classes("size-2 shrink-0 rounded-full", dotColor)} aria-hidden />
        ) : (
          <Cookie size={12} className="shrink-0 text-fg-muted" aria-hidden />
        )}
        <span className="min-w-0 truncate">{displayLabel}</span>
        {isAutomatic && resolvedCookies !== null && (
          <span className="shrink-0 rounded bg-bg px-1 py-px text-[10px] font-medium text-fg-muted">
            {strings.cookieSources.autoTag}
          </span>
        )}
        <ChevronDown size={12} className="shrink-0 text-fg-muted" aria-hidden />
      </button>
      {open &&
        createPortal(
          <div
            ref={panelRef}
            role="listbox"
            aria-label={strings.cookieSources.label}
            style={{ left: position?.x ?? 0, top: position?.y ?? 0 }}
            onPointerDown={(event) => event.stopPropagation()}
            onClick={(event) => event.stopPropagation()}
            className={classes(
              "fixed z-50 flex max-h-[min(360px,calc(100vh-16px))] min-w-56 max-w-[calc(100vw-16px)] flex-col overflow-y-auto rounded-md border border-line-strong bg-bg p-1 shadow-lg",
              !position && "opacity-0",
            )}
          >
            <button
              type="button"
              role="option"
              aria-selected={isAutomatic}
              onClick={() => pick(null)}
              className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-xs text-fg transition-colors hover:bg-input-hover focus-visible:bg-input-hover focus-visible:outline-none"
            >
              <span className="flex w-3.5 shrink-0 justify-center">
                {isAutomatic && <Check size={12} className="text-accent" aria-hidden />}
              </span>
              <span className="min-w-0 flex-1">
                <span className="block font-medium">{strings.cookieSources.automatic}</span>
                {attributionLabel && (
                  <span className="block truncate text-[11px] text-fg-muted">{attributionLabel}</span>
                )}
              </span>
            </button>
            {groups.map((group) => (
              <div key={group.browser} className="mt-1 border-t border-line pt-1">
                <p
                  role="presentation"
                  className="px-2.5 py-1 text-[11px] font-medium text-fg-muted"
                >
                  {group.label}
                </p>
                {group.items.map((item) => {
                  const key = cookieSourceKey(item.source)
                  const active = !isAutomatic && sameCookieSource(matchedExplicit?.source ?? normalizedValue, item.source)
                  const itemDot = containerColorDotClass(item.containerColor)
                  return (
                    <button
                      key={key}
                      type="button"
                      role="option"
                      aria-selected={active}
                      onClick={() => pick(item.source)}
                      className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-xs text-fg transition-colors hover:bg-input-hover focus-visible:bg-input-hover focus-visible:outline-none"
                    >
                      <span className="flex w-3.5 shrink-0 justify-center">
                        {active && <Check size={12} className="text-accent" aria-hidden />}
                      </span>
                      {itemDot && <span className={classes("size-2 shrink-0 rounded-full", itemDot)} aria-hidden />}
                      <span className="min-w-0 flex-1 truncate">{formatCookieSourceOption(item)}</span>
                    </button>
                  )
                })}
              </div>
            ))}
            {sources.length === 0 && (
              <p className="px-2.5 py-2 text-xs text-fg-muted">{strings.cookieSources.noSourcesFound}</p>
            )}
          </div>,
          document.body,
        )}
    </>
  )
}

interface CookieSourceBadgeProps {
  source: CookieSource | null | undefined
  className?: string
}

/** Read-only pill shown where a fixed explicit cookie source is set. */
export function CookieSourceBadge({ source, className }: CookieSourceBadgeProps) {
  const { data: sources = [] } = useBrowserCookieSources()
  const label = formatCookieSourceLabel(source, sources)
  if (!label) return null
  const matched = findDiscoveredCookieSource(source, sources)
  const dotColor = containerColorDotClass(matched?.containerColor)
  return (
    <span
      className={classes(
        "inline-flex max-w-52 shrink-0 items-center gap-1 rounded border border-line bg-input px-1.5 py-0.5 text-[11px] font-medium text-fg-secondary",
        className,
      )}
      data-tooltip={strings.cookieSources.badgeHint(label)}
    >
      {dotColor && <span className={classes("size-1.5 shrink-0 rounded-full", dotColor)} aria-hidden />}
      <span className="truncate">{label}</span>
    </span>
  )
}
