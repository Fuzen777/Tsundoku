import { useDeferredValue, useEffect, useMemo, useState, type ReactNode } from "react"
import type { SupportedSite } from "../../bindings/SupportedSite"
import { Card } from "../../components/Card"
import { TextInput } from "../../components/Field"
import { Section } from "../../components/Section"
import { StatusMessage } from "../../components/StatusMessage"
import { describeToolError } from "../../errors"
import { useSupportedSites } from "../../queries"
import { middleClickClearProps } from "../../middleClickClear"
import { strings } from "../../strings"
import { useVirtualRows } from "../../virtualRows"

const text = strings.settings.sites

const SITE_MIN_WIDTH_PX = 160
const SITE_GAP_PX = 16
const SITE_ROW_ESTIMATE_PX = 24
const SITE_OVERSCAN_PX = 240

/**
 * Settings → Supported Sites: every site Tsundoku can read, as one list whatever tool reads it. Sites that need an
 * account come first, with the browser profiles signed in to them, so it's clear which sign-ins Tsundoku will use.
 */
export function SupportedSitesSection() {
  const { data, error, isPending } = useSupportedSites()
  const [search, setSearch] = useState("")
  const query = useDeferredValue(search.trim().toLowerCase())
  const matches = (site: SupportedSite) => site.name.toLowerCase().includes(query)
  const sites = data?.sites.filter(matches) ?? []
  const accountSites = sites.filter((site) => site.signedIn !== null)
  const signedIn = accountSites.filter((site) => site.signedIn?.length)
  const notSignedIn = accountSites.filter((site) => !site.signedIn?.length)
  const others = sites.filter((site) => site.signedIn === null)

  return (
    <Section title={text.title}>
      <Card className="flex flex-col gap-4 p-4">
        <p className="text-xs text-fg-secondary">{text.intro}</p>
        {isPending && <p className="text-sm text-fg-muted">{text.loading}</p>}
        {error && <StatusMessage tone="danger" {...describeToolError(error, "ytDlp")} />}
        {data && (
          <>
            <TextInput
              aria-label={text.search}
              placeholder={text.search}
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              {...middleClickClearProps(() => setSearch(""), { active: search.length > 0 })}
            />
            {signedIn.length > 0 && (
              <SiteGroup title={text.signedIn}>
                {signedIn.map((site) => (
                  <AccountRow key={site.name} site={site} />
                ))}
              </SiteGroup>
            )}
            {notSignedIn.length > 0 && (
              <SiteGroup title={text.notSignedIn}>
                {notSignedIn.map((site) => (
                  <AccountRow key={site.name} site={site} />
                ))}
              </SiteGroup>
            )}
            <SiteGroup title={text.allSites(others.length)}>
              {others.length === 0 ? (
                <p className="text-sm text-fg-muted">{text.noMatches}</p>
              ) : (
                <VirtualSitesGrid sites={others} query={query} />
              )}
            </SiteGroup>
            {!data.imagesSetUp && <p className="text-xs text-fg-muted">{text.imagesNotSetUp}</p>}
          </>
        )}
      </Card>
    </Section>
  )
}

/** Virtualized multi-column grid of supported sites so hundreds/thousands of extractors stay lightweight. */
function VirtualSitesGrid({ sites, query }: { sites: readonly SupportedSite[]; query: string }) {
  const [scrollerEl, setScrollerEl] = useState<HTMLDivElement | null>(null)
  const [width, setWidth] = useState(0)

  useEffect(() => {
    if (!scrollerEl) return
    const update = () => {
      const next = scrollerEl.clientWidth
      setWidth((current) => (current === next ? current : next))
    }
    const observer = new ResizeObserver(update)
    observer.observe(scrollerEl)
    return () => observer.disconnect()
  }, [scrollerEl])

  useEffect(() => {
    scrollerEl?.scrollTo({ top: 0 })
  }, [query, scrollerEl])

  const columns = Math.max(1, Math.floor((width + SITE_GAP_PX) / (SITE_MIN_WIDTH_PX + SITE_GAP_PX)))
  const logicalRows = useMemo(() => {
    const out: { key: string; items: SupportedSite[] }[] = []
    for (let at = 0; at < sites.length; at += columns) {
      out.push({ key: `${columns}:${at / columns}`, items: sites.slice(at, at + columns) })
    }
    return out
  }, [sites, columns])
  const rowKeys = useMemo(() => logicalRows.map((row) => row.key), [logicalRows])
  const rows = useVirtualRows({
    keys: rowKeys,
    scrollElement: scrollerEl,
    offset: 0,
    estimate: SITE_ROW_ESTIMATE_PX,
    overscan: SITE_OVERSCAN_PX,
  })

  return (
    <div ref={setScrollerEl} className="max-h-72 overflow-y-auto text-sm">
      {rows.before > 0 && <div style={{ height: rows.before }} />}
      {logicalRows.slice(rows.first, rows.last + 1).map((row) => (
        <ul
          key={row.key}
          data-row-key={row.key}
          ref={rows.measure}
          className="grid gap-x-4 pb-1 last:pb-0"
          style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}
        >
          {row.items.map((site) => (
            <li key={site.name} className="truncate" data-tooltip={site.name}>
              {site.name}
            </li>
          ))}
        </ul>
      ))}
      {rows.after > 0 && <div style={{ height: rows.after }} />}
    </div>
  )
}

function SiteGroup({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <h3 className="text-xs font-semibold text-fg-secondary">{title}</h3>
      {children}
    </div>
  )
}

/** A site that needs an account, and the browser profiles signed in to it, the one Tsundoku uses first. */
function AccountRow({ site }: { site: SupportedSite }) {
  const profiles = site.signedIn ?? []
  return (
    <div className="flex items-baseline justify-between gap-4 text-sm">
      <span>{site.name}</span>
      <span className={profiles.length ? "text-success text-right" : "text-fg-muted text-right"}>
        {profiles.length
          ? profiles
              .map((profile) => text.profile(strings.settings.browsers[profile.browser], profile.profile))
              .join(", ")
          : text.signInHint(site.name)}
      </span>
    </div>
  )
}
