import { useState, type ReactNode } from "react"
import { siteIconUrl } from "../api"
import {
  getCachedSiteIconMetrics,
  measureSiteIcon,
  siteIconPresentation,
  type SiteIconMetrics,
} from "../siteIconContrast"
import { useResolvedTheme } from "../theme"

interface SiteIconProps {
  /** A page on the site, whose host names the icon. */
  page: string
  /** The site as people know it ("youtube.com"): the icon's hover text, and what screen readers say. */
  site: string
  /** Shown in its place while there's none: in a browser, or for a site without one. */
  fallback?: ReactNode
  className?: string
}

/** The icon of the site a page is on (its favicon, read once by the core and kept: `siteIconUrl`), 16 px. */
export function SiteIcon({ page, site, fallback = null, className }: SiteIconProps) {
  const url = siteIconUrl(page)
  const resolvedTheme = useResolvedTheme()
  const [failed, setFailed] = useState<string | null>(null)
  const [measured, setMeasured] = useState<{ url: string; metrics: SiteIconMetrics | null } | null>(null)

  if (!url || failed === url) return fallback

  const cached = getCachedSiteIconMetrics(url)
  const metrics = cached !== undefined ? cached : measured?.url === url ? measured.metrics : null
  const { treatment, imgClassName, wrapperClassName } = siteIconPresentation(metrics, resolvedTheme, className)

  const img = (
    <img
      src={url}
      alt={site}
      draggable={false}
      crossOrigin="anonymous"
      data-tooltip={wrapperClassName === null ? site : undefined}
      data-contrast-treatment={treatment}
      data-icon-theme={resolvedTheme}
      className={imgClassName}
      onLoad={(event) => {
        const next = measureSiteIcon(event.currentTarget, url)
        setMeasured({ url, metrics: next })
      }}
      onError={() => setFailed(url)}
    />
  )

  if (wrapperClassName === null) return img

  return (
    <span
      data-tooltip={site}
      data-icon-backing={treatment === "backing" ? "true" : undefined}
      className={wrapperClassName}
    >
      {img}
    </span>
  )
}
