import { useEffect, useId, useState } from "react"
import { FolderOpen, Globe, X } from "lucide-react"
import type { HistoryInsights } from "../bindings/HistoryInsights"
import type { HistorySize } from "../bindings/HistorySize"
import type { HistoryStorageEntry } from "../bindings/HistoryStorageEntry"
import { formatBytes } from "../format"
import { storageBarPercents } from "../historyList"
import { strings } from "../strings"
import { Button } from "./Button"
import { IconButton } from "./IconButton"
import { SegmentedControl } from "./SegmentedControl"
import { SiteIcon } from "./SiteIcon"

type InsightsTab = "site" | "folder"

interface StorageInsightsDialogProps {
  open: boolean
  isFiltered: boolean
  isLoading: boolean
  size: HistorySize | undefined
  insights: HistoryInsights | undefined
  onSelectSite: (siteKey: string) => void
  onSelectFolder: (folderKey: string, folderLabel: string) => void
  onClose: () => void
}

/** Modal breaking down on-disk and total downloaded storage by site and by download folder (`TSUN-093`). */
export function StorageInsightsDialog({
  open,
  isFiltered,
  isLoading,
  size,
  insights,
  onSelectSite,
  onSelectFolder,
  onClose,
}: StorageInsightsDialogProps) {
  const [tab, setTab] = useState<InsightsTab>("site")
  const titleId = useId()
  const text = strings.history

  useEffect(() => {
    if (!open) return
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault()
        onClose()
      }
    }
    document.addEventListener("keydown", onKeyDown)
    return () => document.removeEventListener("keydown", onKeyDown)
  }, [open, onClose])

  if (!open) return null

  const entries: readonly HistoryStorageEntry[] =
    tab === "site" ? (insights?.bySite ?? []) : (insights?.byFolder ?? [])
  const maxTotalBytes = entries.reduce((max, entry) => Math.max(max, entry.totalBytes, entry.onDiskBytes), 0)
  const missingBytes = size ? Math.max(0, size.totalBytes - size.bytes) : 0

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-scrim p-4 backdrop-blur-xs"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose()
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        className="flex max-h-[82vh] w-xl max-w-[calc(100vw-2rem)] flex-col gap-3 rounded-md border border-line-strong bg-bg p-5 shadow-lg"
      >
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0">
            <h2 id={titleId} className="text-base font-semibold text-fg">
              {text.storageInsightsTitle}
            </h2>
            <p className="mt-0.5 text-xs text-fg-secondary">
              {isFiltered ? text.storageInsightsFilteredScope : text.storageInsightsAllScope}
            </p>
          </div>
          <IconButton label={strings.dialogs.close} icon={X} onClick={onClose} />
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-line bg-card px-3 py-2">
          <div className="flex flex-wrap items-baseline gap-x-5 gap-y-1">
            <div>
              <div className="text-[11px] font-medium text-fg-muted">{text.onDiskLabel}</div>
              <div className="text-sm font-semibold tabular-nums text-fg">
                {size ? formatBytes(size.bytes) : "—"}
              </div>
            </div>
            <div>
              <div className="text-[11px] font-medium text-fg-muted">{text.totalDownloadedLabel}</div>
              <div className="text-sm font-semibold tabular-nums text-fg">
                {size ? formatBytes(size.totalBytes) : "—"}
              </div>
            </div>
            {size && size.missing > 0 && (
              <div className="text-xs text-fg-secondary">
                {text.insightsMissingCount(size.missing, formatBytes(missingBytes))}
              </div>
            )}
          </div>
          <SegmentedControl
            label={text.storageInsightsTitle}
            value={tab}
            onChange={setTab}
            options={[
              { value: "site", label: text.bySite },
              { value: "folder", label: text.byFolder },
            ]}
          />
        </div>

        <div className="flex min-h-40 flex-1 flex-col gap-1.5 overflow-y-auto pr-0.5">
          {isLoading && entries.length === 0 ? (
            <div className="py-10 text-center text-xs text-fg-muted">{text.insightsLoading}</div>
          ) : entries.length === 0 ? (
            <div className="py-10 text-center text-xs text-fg-muted">{text.insightsEmpty}</div>
          ) : (
            entries.map((entry) => {
              const { onDiskPercent, totalPercent } = storageBarPercents(entry, maxTotalBytes)
              return (
                <button
                  key={`${tab}:${entry.key}`}
                  type="button"
                  onClick={() => {
                    if (tab === "site") onSelectSite(entry.key)
                    else onSelectFolder(entry.key, entry.label)
                  }}
                  className="flex cursor-pointer flex-col gap-1.5 rounded-md border border-line bg-card px-3 py-2 text-left transition-colors hover:border-line-strong hover:bg-input focus-visible:outline-2 focus-visible:outline-accent"
                >
                  <div className="flex items-center justify-between gap-3">
                    <div className="flex min-w-0 items-center gap-2">
                      {tab === "site" ? (
                        <SiteIcon
                          page={entry.key.includes(".") ? `https://${entry.key}` : `https://${entry.key}.com`}
                          site={entry.label}
                          fallback={<Globe size={15} className="shrink-0 text-fg-muted" />}
                        />
                      ) : (
                        <FolderOpen size={15} className="shrink-0 text-accent" />
                      )}
                      <span className="truncate text-xs font-medium text-fg" data-tooltip={entry.label}>
                        {entry.label}
                      </span>
                      <span className="shrink-0 text-[11px] text-fg-muted">{text.itemCount(entry.items)}</span>
                    </div>
                    <div className="flex shrink-0 items-baseline gap-2 text-xs tabular-nums">
                      <span className="font-medium text-fg">{formatBytes(entry.onDiskBytes)}</span>
                      {entry.totalBytes > entry.onDiskBytes && (
                        <span className="text-[11px] text-fg-muted">
                          {"/ "}
                          {formatBytes(entry.totalBytes)}
                        </span>
                      )}
                    </div>
                  </div>
                  <div className="relative h-1.5 w-full overflow-hidden rounded-full bg-input">
                    <div
                      className="absolute inset-y-0 left-0 rounded-full bg-line-strong"
                      style={{ width: `${totalPercent}%` }}
                    />
                    <div
                      className="absolute inset-y-0 left-0 rounded-full bg-accent-fill"
                      style={{ width: `${onDiskPercent}%` }}
                    />
                  </div>
                </button>
              )
            })
          )}
        </div>

        <div className="flex justify-end">
          <Button size="sm" variant="secondary" onClick={onClose}>
            {strings.dialogs.close}
          </Button>
        </div>
      </div>
    </div>
  )
}
