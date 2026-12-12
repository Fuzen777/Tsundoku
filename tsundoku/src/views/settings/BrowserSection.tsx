import { useState } from "react"
import { Check, Globe, Loader2 } from "lucide-react"
import type { BrowserStatus } from "../../bindings/BrowserStatus"
import type { SeenDownload } from "../../bindings/SeenDownload"
import { showBrowserExtension } from "../../api"
import { seenDetails, seenReason } from "../../browserSeen"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { EmptyState } from "../../components/EmptyState"
import { Checkbox } from "../../components/Field"
import { Section } from "../../components/Section"
import { StatusMessage } from "../../components/StatusMessage"
import { formatTimeAgo } from "../../format"
import { useBrowserSeen, useBrowserStatus, useSaveBrowserOptions } from "../../queries"
import { strings } from "../../strings"

const text = strings.settings.browser

/**
 * Settings → Browser: which browser connected last through Tsundoku's extension, how to install the extension, and
 * what the browser showed Tsundoku since it started, with what Tsundoku would have done with each download.
 */
export function BrowserSection() {
  const { data: status } = useBrowserStatus()
  const { data: seen } = useBrowserSeen()
  const { save, saving, error: saveError } = useSaveBrowserOptions()
  const [showError, setShowError] = useState<string | null>(null)

  async function showFile() {
    setShowError(null)
    try {
      await showBrowserExtension()
    } catch (caught) {
      setShowError(String(caught))
    }
  }

  const shipped = status?.extension
  return (
    <Section title={text.title}>
      <Card className="flex flex-col gap-3 px-4 py-3">
        <div className="min-w-0">
          <p className="font-medium">{text.extension}</p>
          <p className="text-fg-secondary">{text.extensionHint}</p>
          {status && <p className="text-xs text-fg-muted">{connectionLine(status)}</p>}
        </div>
        <div className="flex flex-col gap-1 border-t border-line pt-3">
          <Checkbox
            label={text.take}
            checked={status?.take ?? false}
            disabled={!status || saving}
            onChange={(checked) => void save({ take: checked })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.takeHint}</p>
        </div>
        {saveError && <StatusMessage tone="danger" message={saveError.message} detail={saveError.detail} />}
        {status?.helper.kind === "failed" && (
          <StatusMessage tone="danger" message={text.helperFailed} detail={status.helper.error} />
        )}
        {status?.pipeError && <StatusMessage tone="danger" message={text.pipeFailed} detail={status.pipeError} />}
        {status?.last?.mode === "off" && <StatusMessage tone="neutral" message={text.modeOff} />}
        {status?.extensionOutdated && (
          <StatusMessage
            tone="warning"
            message={text.olderExtension(status.last?.extension ?? "", status.extension.version)}
          />
        )}
        <div className="flex items-start gap-3 border-t border-line pt-3">
          <div className="min-w-0 flex-1">
            <p className="font-medium">{text.install}</p>
            <ol className="list-decimal pl-5 text-fg-secondary">
              {text.installSteps.map((step) => (
                <li key={step}>{step}</li>
              ))}
            </ol>
            {shipped?.file && (
              <p className="truncate text-xs text-fg-muted select-text" data-tooltip={shipped.file}>
                {shipped.file}
              </p>
            )}
          </div>
          <Button size="sm" disabled={!shipped?.file} onClick={() => void showFile()}>
            {text.showFile}
          </Button>
        </div>
        {shipped?.error && <StatusMessage tone="danger" message={text.packFailed} detail={shipped.error} />}
        {showError !== null && <StatusMessage tone="danger" message={text.showFailed} detail={showError} />}
      </Card>
      <Card className="flex flex-col px-4 py-3">
        <div className="flex items-baseline gap-2 pb-2">
          <p className="font-medium">{text.seen}</p>
          {seen && seen.length > 0 && <p className="text-xs text-fg-muted tabular-nums">{seen.length}</p>}
        </div>
        <p className="pb-3 text-xs text-fg-secondary">{text.seenHint}</p>
        {seen && seen.length > 0 ? (
          <ul className="flex flex-col">
            {seen.map((download) => (
              <SeenRow key={download.id} download={download} />
            ))}
          </ul>
        ) : (
          <EmptyState icon={Globe} title={text.seenEmptyTitle} body={text.seenEmpty} />
        )}
      </Card>
    </Section>
  )
}

/** A download the browser showed, with what Tsundoku would have done. */
function SeenRow({ download }: { download: SeenDownload }) {
  const { verdict } = download
  return (
    <li className="flex flex-col gap-0.5 border-t border-line py-2">
      <div className="flex items-center gap-3">
        <p className="min-w-0 flex-1 truncate font-medium" data-tooltip={download.name}>
          {download.name || text.unnamed}
        </p>
        {verdict.kind === "taken" && (
          <span className="flex shrink-0 items-center gap-1 text-xs font-medium text-success">
            <Check size={14} />
            {text.taken}
          </span>
        )}
        {verdict.kind === "adopted" && (
          <span className="flex shrink-0 items-center gap-1 text-xs font-medium text-accent">
            <Check size={14} />
            {text.adopted}
          </span>
        )}
        {verdict.kind === "wouldTake" && (
          <span className="flex shrink-0 items-center gap-1 text-xs font-medium text-success">
            <Check size={14} />
            {text.wouldTake}
          </span>
        )}
        {verdict.kind === "left" && <span className="shrink-0 text-xs text-fg-secondary">{text.left}</span>}
        {verdict.kind === "looking" && (
          <span className="flex shrink-0 items-center gap-1 text-xs text-fg-muted">
            <Loader2 size={14} className="motion-safe:animate-spin" />
            {text.looking}
          </span>
        )}
      </div>
      <p className="text-xs text-fg-secondary tabular-nums">{seenDetails(download)}</p>
      {verdict.kind === "left" && <p className="text-xs text-fg-muted">{seenReason(verdict.reason)}</p>}
    </li>
  )
}

/** Which browser connected last and when, or that none has. */
function connectionLine(status: BrowserStatus): string {
  const last = status.last
  if (!last) return text.neverConnected
  const browser =
    last.browser && last.engine ? `${last.browser} (${last.engine})` : (last.browser ?? last.engine ?? text.aBrowser)
  return status.connected
    ? text.connectedNow(browser, last.extension ?? "?")
    : text.connectedAgo(browser, last.extension ?? "?", formatTimeAgo(last.at / 1000))
}
