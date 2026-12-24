import { useState } from "react"
import { Check, Globe, History, Loader2, Send } from "lucide-react"
import type { BrowserStatus } from "../../bindings/BrowserStatus"
import type { SeenDownload } from "../../bindings/SeenDownload"
import type { TakeBrowserAction } from "../../bindings/TakeBrowserAction"
import { showBrowserExtension } from "../../api"
import { seenDetails, seenReason } from "../../browserSeen"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { ChoiceOption } from "../../components/ChoiceOption"
import { ContextMenu } from "../../components/ContextMenu"
import { EmptyState } from "../../components/EmptyState"
import { Menu } from "../../components/Menu"
import { Section } from "../../components/Section"
import { StatusMessage } from "../../components/StatusMessage"
import { explainRuleMenuItem, moreExplainSubmenu } from "../../explainRule"
import { formatDay, formatTimeAgo } from "../../format"
import { useAppActions } from "../../navigation"
import { useContextMenu } from "../../useContextMenu"
import {
  useBrowserSeen,
  useBrowserStatus,
  useClearBrowserSeen,
  useRepairBrowserConnection,
  useSaveBrowserOptions,
} from "../../queries"
import { strings } from "../../strings"

const text = strings.settings.browser

const TAKE_ACTIONS: readonly TakeBrowserAction[] = ["take", "adopt", "leave"]

/**
 * Settings → Browser & Capture → Browser Extension: what happens to browser downloads no rule decides, which browser
 * connected last through Tsundoku's extension, how to install and repair the
 * connection, and what the browser showed Tsundoku since it started.
 */
export function BrowserSection() {
  const { data: status } = useBrowserStatus()
  const { data: seen } = useBrowserSeen()
  const { save, saving, error: saveError } = useSaveBrowserOptions()
  const { repair, repairing, error: repairError } = useRepairBrowserConnection()
  const { clear, clearing } = useClearBrowserSeen()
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
  const needsRepair =
    status !== undefined &&
    (status.helper.kind === "missing" ||
      status.helper.kind === "otherCopy" ||
      status.helper.kind === "failed" ||
      status.pipeError !== null)

  return (
    <Section title={text.title}>
      <Card className="flex flex-col gap-2 p-4">
        <fieldset className="flex flex-col gap-1" disabled={!status || saving}>
          <legend className="font-medium">{text.take}</legend>
          <p className="mb-1 text-fg-secondary">{text.takeHint}</p>
          {TAKE_ACTIONS.map((action) => (
            <ChoiceOption
              key={action}
              name="settings-take-browser"
              checked={status?.take === action}
              onSelect={() => {
                if (status?.take !== action) void save({ take: action })
              }}
              label={text.takeChoices[action].label}
              detail={text.takeChoices[action].detail}
            />
          ))}
        </fieldset>
        <p className="text-xs text-fg-muted">{text.shortcutsHint}</p>
        {saveError && <StatusMessage tone="danger" message={saveError.message} detail={saveError.detail} />}
      </Card>
      <Card className="flex flex-col gap-3 px-4 py-3">
        <div className="min-w-0">
          <p className="font-medium">{text.extension}</p>
          <p className="text-fg-secondary">{text.extensionHint}</p>
          {status && <p className="text-xs text-fg-muted">{connectionLine(status)}</p>}
        </div>
        {status?.helper.kind === "missing" && (
          <StatusMessage tone="warning" message={text.helperMissing}>
            <Button size="sm" loading={repairing} onClick={() => void repair()}>
              {text.repairConnection}
            </Button>
          </StatusMessage>
        )}
        {status?.helper.kind === "otherCopy" && (
          <StatusMessage tone="warning" message={text.helperOtherCopy(status.helper.path)}>
            <Button size="sm" loading={repairing} onClick={() => void repair()}>
              {text.repairConnection}
            </Button>
          </StatusMessage>
        )}
        {status?.helper.kind === "failed" && (
          <StatusMessage tone="danger" message={text.helperFailed} detail={status.helper.error}>
            <Button size="sm" loading={repairing} onClick={() => void repair()}>
              {text.repairConnection}
            </Button>
          </StatusMessage>
        )}
        {status?.pipeError && (
          <StatusMessage tone="danger" message={text.pipeFailed} detail={status.pipeError}>
            {needsRepair && status.helper.kind === "registered" && (
              <Button size="sm" loading={repairing} onClick={() => void repair()}>
                {text.repairConnection}
              </Button>
            )}
          </StatusMessage>
        )}
        {repairError && (
          <StatusMessage tone="danger" message={text.repairFailed} detail={repairError.detail ?? repairError.message} />
        )}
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
        <div className="flex items-center justify-between gap-2 pb-2">
          <div className="flex items-baseline gap-2">
            <p className="font-medium">{text.seen}</p>
            {seen && seen.length > 0 && <p className="text-xs text-fg-muted tabular-nums">{seen.length}</p>}
          </div>
          {seen && seen.length > 0 && (
            <Button size="sm" variant="ghost" loading={clearing} onClick={() => void clear()}>
              {text.clearSeen}
            </Button>
          )}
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
  const { explainRule } = useAppActions()
  const menu = useContextMenu()
  const target = { kind: "browserSeen" as const, id: download.id }
  return (
    <li
      className="flex flex-col gap-0.5 border-t border-line py-2"
      onContextMenu={menu.onContextMenu}
      onKeyDown={menu.openFromKey}
    >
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
        {verdict.kind === "duplicate" && (
          <span className="flex shrink-0 items-center gap-1 text-xs font-medium text-warning">
            <History size={14} />
            {text.duplicate}
          </span>
        )}
        {verdict.kind === "sent" && (
          <span className="flex shrink-0 items-center gap-1 text-xs font-medium text-accent">
            <Send size={14} />
            {text.sent}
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
        <Menu label={strings.rules.explain.moreMenu} items={[explainRuleMenuItem(explainRule, target)]} />
      </div>
      <p className="text-xs text-fg-secondary tabular-nums">{seenDetails(download)}</p>
      {verdict.kind === "duplicate" && (
        <p className="text-xs text-fg-muted">{text.downloadedBeforeAt(formatDay(verdict.downloadedAt))}</p>
      )}
      {verdict.kind === "left" && <p className="text-xs text-fg-muted">{seenReason(verdict.reason)}</p>}
      {menu.at && (
        <ContextMenu
          label={strings.tiles.menu(download.name || text.unnamed)}
          items={[moreExplainSubmenu(explainRule, target)]}
          at={menu.at}
          onClose={menu.close}
        />
      )}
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
