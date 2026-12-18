import { useEffect, useState } from "react"
import { useQueryClient } from "@tanstack/react-query"
import { AlertTriangle, Check, CheckCircle2, Copy, ShieldCheck, Terminal } from "lucide-react"
import {
  copyText,
  dismissLongPathsOffer,
  enableLongPaths,
  onLongPathsNeeded,
  queryKeys,
} from "../api"
import type { EnableLongPathsOutcome } from "../bindings/EnableLongPathsOutcome"
import type { LongPathsNotice } from "../bindings/LongPathsNotice"
import type { LongPathsStatus } from "../bindings/LongPathsStatus"
import { findPathTooLongQueueItem, shouldShowFirstRunLongPathsOffer, shouldShowLongPathsOffer } from "../longPaths"
import { useLongPathsStatus, useQueue } from "../queries"
import { strings } from "../strings"
import { Button } from "./Button"
import { Card } from "./Card"
import { StatusMessage } from "./StatusMessage"

const text = strings.settings.longPaths

/** Shared state machine for 1-click UAC elevation and elevated PowerShell fallback (`TSUN-107`). */
function useLongPathsAction(status: LongPathsStatus | undefined) {
  const queryClient = useQueryClient()
  const [enabling, setEnabling] = useState(false)
  const [outcome, setOutcome] = useState<EnableLongPathsOutcome | null>(null)
  const [showManual, setShowManual] = useState(false)
  const [copied, setCopied] = useState(false)

  const enable = async () => {
    if (enabling) return
    setEnabling(true)
    setOutcome(null)
    try {
      const result = await enableLongPaths()
      setOutcome(result)
      if (result.kind === "enabled") {
        setShowManual(false)
        if (status) {
          queryClient.setQueryData<LongPathsStatus>(queryKeys.longPathsStatus, {
            ...status,
            enabled: true,
          })
        }
        await Promise.all([
          queryClient.invalidateQueries({ queryKey: queryKeys.longPathsStatus }),
          queryClient.invalidateQueries({ queryKey: queryKeys.ruleExamples }),
        ])
      } else {
        setShowManual(true)
      }
    } finally {
      setEnabling(false)
    }
  }

  const dismiss = async () => {
    const updated = await dismissLongPathsOffer()
    queryClient.setQueryData<LongPathsStatus>(queryKeys.longPathsStatus, updated)
  }

  const copyFallback = async () => {
    if (!status) return
    await copyText(status.fallbackCommand)
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1800)
  }

  return { enabling, outcome, showManual, setShowManual, copied, enable, dismiss, copyFallback }
}

function LongPathsFallbackBox({
  status,
  outcome,
  copied,
  onCopy,
}: {
  status: LongPathsStatus
  outcome: EnableLongPathsOutcome | null
  copied: boolean
  onCopy: () => void
}) {
  return (
    <div className="flex flex-col gap-2 rounded-md border border-line bg-surface p-3 text-xs">
      {outcome?.kind === "cancelled" && <StatusMessage tone="warning" message={text.cancelledMessage} />}
      {outcome?.kind === "failed" && (
        <StatusMessage tone="danger" message={text.failedMessage} detail={outcome.detail} />
      )}
      <div className="flex items-center justify-between gap-2">
        <span className="flex items-center gap-1.5 font-medium text-fg">
          <Terminal size={13} className="text-accent" />
          {text.fallbackHeading}
        </span>
        <Button size="sm" variant="secondary" onClick={onCopy}>
          {copied ? <Check size={12} /> : <Copy size={12} />}
          {copied ? text.copied : text.copyCommand}
        </Button>
      </div>
      <p className="text-fg-secondary">{text.fallbackNote}</p>
      <code className="overflow-x-auto rounded border border-line bg-input px-2.5 py-2 font-mono text-[11px] text-fg select-all">
        {status.fallbackCommand}
      </code>
    </div>
  )
}

/** Settings → Downloads → Posts of Images card showing live Long Paths status + 1-click UAC enablement. */
export function LongPathsSettingsCard() {
  const { data: status } = useLongPathsStatus()
  const action = useLongPathsAction(status)
  if (!status) return null

  return (
    <div id="settings-long-paths" className="flex flex-col gap-2.5 border-t border-line pt-3">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="text-sm font-medium text-fg">{text.title}</span>
            <span
              className={
                status.enabled
                  ? "inline-flex items-center gap-1 rounded border border-success/40 bg-input px-1.5 py-0.5 text-[11px] font-medium text-success"
                  : "inline-flex items-center gap-1 rounded border border-warning/40 bg-input px-1.5 py-0.5 text-[11px] font-medium text-warning"
              }
            >
              {status.enabled ? <CheckCircle2 size={11} /> : <AlertTriangle size={11} />}
              {status.enabled ? text.enabled : text.disabled}
            </span>
          </div>
          <p className="mt-1 text-xs text-fg-secondary">{text.settingsDescription}</p>
        </div>
        {!status.enabled && (
          <div className="flex shrink-0 items-center gap-2">
            <Button size="sm" variant="ghost" onClick={() => action.setShowManual((shown) => !shown)}>
              {text.manualCommand}
            </Button>
            <Button size="sm" variant="primary" loading={action.enabling} onClick={() => void action.enable()}>
              <ShieldCheck size={14} />
              {text.enable}
            </Button>
          </div>
        )}
      </div>
      {action.outcome?.kind === "enabled" && status.enabled && (
        <StatusMessage tone="success" message={text.enabledConfirmation} />
      )}
      {!status.enabled && action.showManual && (
        <LongPathsFallbackBox
          status={status}
          outcome={action.outcome}
          copied={action.copied}
          onCopy={() => void action.copyFallback()}
        />
      )}
    </div>
  )
}

/** Contextual banner surfaced when tag truncation or a path-too-long failure occurs while disabled. */
export function LongPathsBanner() {
  const { data: status } = useLongPathsStatus()
  const { data: queueItems = [] } = useQueue()
  const action = useLongPathsAction(status)
  const [notice, setNotice] = useState<LongPathsNotice | null>(null)
  const [dismissedForSession, setDismissedForSession] = useState(false)

  useEffect(() => {
    let active = true
    let unlisten: (() => void) | undefined
    void onLongPathsNeeded((incoming) => {
      if (active) setNotice(incoming)
    }).then((fn) => {
      if (active) unlisten = fn
      else fn()
    })
    return () => {
      active = false
      unlisten?.()
    }
  }, [])

  const failedItem = findPathTooLongQueueItem(queueItems)
  const activeNotice: LongPathsNotice | null =
    notice ?? (failedItem ? { kind: "pathTooLongError", itemTitle: failedItem.video.title } : null)

  if (!status || !shouldShowLongPathsOffer(status, activeNotice !== null, dismissedForSession)) {
    return null
  }
  const shown = activeNotice!
  const heading =
    shown.kind === "pathTooLongError" ? text.errorHeading(shown.itemTitle) : text.truncatedHeading(shown.itemTitle)
  const detail = shown.kind === "pathTooLongError" ? text.errorDetail : text.truncatedDetail

  return (
    <Card className="flex flex-col gap-3 p-4">
      <div className="flex flex-wrap items-center gap-3">
        <AlertTriangle size={18} className="shrink-0 text-warning" />
        <div className="min-w-0 flex-1">
          <p className="font-medium text-fg">{heading}</p>
          <p className="text-xs text-fg-secondary">{detail}</p>
        </div>
        <div className="flex shrink-0 flex-wrap items-center gap-2">
          <Button size="sm" variant="ghost" onClick={() => setDismissedForSession(true)}>
            {text.later}
          </Button>
          <Button size="sm" variant="ghost" onClick={() => void action.dismiss()}>
            {text.dontAskAgain}
          </Button>
          <Button size="sm" variant="primary" loading={action.enabling} onClick={() => void action.enable()}>
            <ShieldCheck size={14} />
            {text.enable}
          </Button>
        </div>
      </div>
      {action.showManual && (
        <LongPathsFallbackBox
          status={status}
          outcome={action.outcome}
          copied={action.copied}
          onCopy={() => void action.copyFallback()}
        />
      )}
    </Card>
  )
}

/** Optional quiet prompt inside First-Run Setup when Windows Long Paths is disabled. */
export function LongPathsFirstRunCard() {
  const { data: status } = useLongPathsStatus()
  const action = useLongPathsAction(status)
  if (!status || !shouldShowFirstRunLongPathsOffer(status)) return null

  return (
    <Card className="flex flex-col gap-3 p-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex min-w-0 flex-1 items-start gap-3">
          <ShieldCheck size={18} className="mt-0.5 shrink-0 text-accent" />
          <div className="min-w-0">
            <h3 className="text-sm font-medium text-fg">{text.title}</h3>
            <p className="mt-0.5 text-xs text-fg-secondary">{text.firstRunDetail}</p>
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          <Button size="sm" variant="ghost" onClick={() => void action.dismiss()}>
            {text.dontAskAgain}
          </Button>
          <Button size="sm" variant="secondary" loading={action.enabling} onClick={() => void action.enable()}>
            {text.enable}
          </Button>
        </div>
      </div>
      {action.showManual && (
        <LongPathsFallbackBox
          status={status}
          outcome={action.outcome}
          copied={action.copied}
          onCopy={() => void action.copyFallback()}
        />
      )}
    </Card>
  )
}
