import { useEffect, useId, useRef, useState } from "react"
import { Archive, Check, Copy, Download, ShieldCheck, X } from "lucide-react"
import {
  buildDebugLogExport,
  chooseDebugLogExportDestination,
  copyText,
  previewDebugLogExport,
  saveDebugLogExport,
} from "../api"
import type { DebugLogExportFormat } from "../bindings/DebugLogExportFormat"
import type { DebugLogExportOptions } from "../bindings/DebugLogExportOptions"
import type { DebugLogExportPreview } from "../bindings/DebugLogExportPreview"
import type { DebugLogExportRange } from "../bindings/DebugLogExportRange"
import type { DebugLogPrivacyOptions } from "../bindings/DebugLogPrivacyOptions"
import { DEFAULT_DEBUG_LOG_EXPORT_OPTIONS } from "../debugLog"
import { formatBytes } from "../format"
import { strings } from "../strings"
import { Button } from "./Button"
import { Checkbox } from "./Field"
import { IconButton } from "./IconButton"
import { SegmentedControl } from "./SegmentedControl"
import { StatusMessage } from "./StatusMessage"

interface DebugLogExportDialogProps {
  open: boolean
  onClose: () => void
}

const text = strings.settings.debugLogExport

const RANGE_OPTIONS = [
  { value: "lastHour", label: text.ranges.lastHour },
  { value: "last24Hours", label: text.ranges.last24Hours },
  { value: "currentLog", label: text.ranges.currentLog },
  { value: "allKeptLogs", label: text.ranges.allKeptLogs },
] as const satisfies readonly { value: DebugLogExportRange; label: string }[]

const PRIVACY_ITEMS = [
  { key: "hidePaths", ...text.privacy.hidePaths },
  { key: "redactUrlsToDomain", ...text.privacy.redactUrlsToDomain },
  { key: "hideTitlesAndCreators", ...text.privacy.hideTitlesAndCreators },
  { key: "hideBrowserProfiles", ...text.privacy.hideBrowserProfiles },
  { key: "redactIpsAndProxies", ...text.privacy.redactIpsAndProxies },
] as const satisfies readonly { key: keyof DebugLogPrivacyOptions; label: string; hint: string }[]

/** Modal for exporting sanitized debug logs with time-range slicing, privacy toggles, live preview, and clipboard/.log/.zip actions. */
export function DebugLogExportDialog({ open, onClose }: DebugLogExportDialogProps) {
  const [options, setOptions] = useState<DebugLogExportOptions>(DEFAULT_DEBUG_LOG_EXPORT_OPTIONS)
  const [previewState, setPreviewState] = useState<{ key: string; data: DebugLogExportPreview } | null>(null)
  const [busyAction, setBusyAction] = useState<"copy" | DebugLogExportFormat | null>(null)
  const [previewError, setPreviewError] = useState<{ key: string; message: string; detail: string } | null>(null)
  const [actionError, setActionError] = useState<{ message: string; detail: string } | null>(null)
  const [statusNotice, setStatusNotice] = useState<string | null>(null)
  const [copiedRecently, setCopiedRecently] = useState(false)

  const titleId = useId()
  const requestIdRef = useRef(0)
  const noticeTimerRef = useRef<number | null>(null)
  const copiedTimerRef = useRef<number | null>(null)
  const optionsKey = JSON.stringify(options)

  useEffect(() => {
    return () => {
      if (noticeTimerRef.current !== null) window.clearTimeout(noticeTimerRef.current)
      if (copiedTimerRef.current !== null) window.clearTimeout(copiedTimerRef.current)
    }
  }, [])

  useEffect(() => {
    if (!open) return
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && busyAction === null) {
        event.preventDefault()
        onClose()
      }
    }
    document.addEventListener("keydown", onKeyDown)
    return () => document.removeEventListener("keydown", onKeyDown)
  }, [open, busyAction, onClose])

  useEffect(() => {
    if (!open) return
    const requestId = ++requestIdRef.current
    const currentKey = optionsKey
    void previewDebugLogExport(options).then(
      (nextPreview) => {
        if (requestIdRef.current !== requestId) return
        setPreviewState({ key: currentKey, data: nextPreview })
        setPreviewError(null)
      },
      (caught: unknown) => {
        if (requestIdRef.current !== requestId) return
        setPreviewError({ key: currentKey, message: text.exportFailed, detail: String(caught) })
      },
    )
  }, [open, options, optionsKey])

  if (!open) return null

  const preview = previewState?.data ?? null
  const loading = previewState?.key !== optionsKey && previewError?.key !== optionsKey
  const error =
    actionError ?? (previewError?.key === optionsKey ? { message: previewError.message, detail: previewError.detail } : null)

  const showNotice = (message: string) => {
    setStatusNotice(message)
    if (noticeTimerRef.current !== null) window.clearTimeout(noticeTimerRef.current)
    noticeTimerRef.current = window.setTimeout(() => {
      setStatusNotice(null)
      noticeTimerRef.current = null
    }, 3500)
  }

  const updatePrivacy = (key: keyof DebugLogPrivacyOptions, checked: boolean) => {
    setActionError(null)
    setOptions((current) => ({
      ...current,
      privacy: {
        ...current.privacy,
        [key]: checked,
      },
    }))
  }

  const handleCopy = async () => {
    if (busyAction !== null) return
    setBusyAction("copy")
    setActionError(null)
    try {
      const fullText = await buildDebugLogExport(options)
      await copyText(fullText)
      setCopiedRecently(true)
      showNotice(text.copiedStatus)
      if (copiedTimerRef.current !== null) window.clearTimeout(copiedTimerRef.current)
      copiedTimerRef.current = window.setTimeout(() => {
        setCopiedRecently(false)
        copiedTimerRef.current = null
      }, 2500)
    } catch (caught: unknown) {
      setActionError({ message: text.copyFailed, detail: String(caught) })
    } finally {
      setBusyAction(null)
    }
  }

  const handleSave = async (format: DebugLogExportFormat) => {
    if (busyAction !== null) return
    setBusyAction(format)
    setActionError(null)
    try {
      const baseName = preview?.suggestedName ?? "tsundoku-debug-log"
      const defaultFileName = format === "zip" ? `${baseName}.zip` : `${baseName}.log`
      const title = format === "zip" ? text.saveZipTitle : text.saveFileTitle
      const filterName = format === "zip" ? text.zipFilterName : text.logFilterName
      const destination = await chooseDebugLogExportDestination(title, defaultFileName, format, filterName)
      if (!destination) return
      await saveDebugLogExport(options, format, destination)
      const fileName = destination.split(/[\\/]/).pop() ?? defaultFileName
      showNotice(text.savedStatus(fileName))
    } catch (caught: unknown) {
      setActionError({ message: text.exportFailed, detail: String(caught) })
    } finally {
      setBusyAction(null)
    }
  }

  const hasContent = preview !== null && preview.previewText.length > 0

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-scrim p-4 backdrop-blur-xs"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && busyAction === null) onClose()
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        className="flex max-h-[88vh] w-4xl max-w-[calc(100vw-2rem)] flex-col gap-3.5 rounded-md border border-line-strong bg-bg p-5 shadow-lg"
      >
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0">
            <h2 id={titleId} className="text-base font-semibold text-fg">
              {text.title}
            </h2>
            <p className="mt-1 flex items-center gap-1.5 text-xs text-fg-secondary">
              <ShieldCheck size={14} className="shrink-0 text-success" aria-hidden="true" />
              <span>{text.subtitle}</span>
            </p>
          </div>
          <IconButton label={strings.dialogs.close} icon={X} disabled={busyAction !== null} onClick={onClose} />
        </div>

        <div className="flex flex-col gap-3 rounded-md border border-line bg-card p-3.5">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-2.5">
              <span className="text-xs font-medium text-fg-secondary">{text.timeRange}</span>
              <SegmentedControl
                label={text.timeRange}
                options={RANGE_OPTIONS}
                value={options.range}
                onChange={(range) => setOptions((current) => ({ ...current, range }))}
              />
            </div>
            <div className="flex flex-col gap-0.5">
              <Checkbox
                label={text.includeSummary}
                checked={options.includeSummary}
                onChange={(includeSummary) => setOptions((current) => ({ ...current, includeSummary }))}
              />
              <span className="pl-6 text-[11px] text-fg-muted">{text.includeSummaryHint}</span>
            </div>
          </div>

          <div className="border-t border-line pt-2.5">
            <p className="mb-2 text-xs font-medium text-fg-secondary">{text.privacyHeading}</p>
            <div className="grid grid-cols-1 gap-x-6 gap-y-2 md:grid-cols-2">
              {PRIVACY_ITEMS.map((item) => (
                <div key={item.key} className="flex flex-col gap-0.5">
                  <Checkbox
                    label={item.label}
                    checked={options.privacy[item.key]}
                    onChange={(checked) => updatePrivacy(item.key, checked)}
                  />
                  <span className="pl-6 text-[11px] text-fg-muted">{item.hint}</span>
                </div>
              ))}
            </div>
          </div>
        </div>

        <div className="flex min-h-48 flex-1 flex-col gap-1.5 overflow-hidden">
          <div className="flex items-center justify-between gap-3">
            <span className="text-xs font-medium text-fg-secondary">{text.previewHeading}</span>
            <span className="text-xs tabular-nums text-fg-muted">
              {loading && preview === null
                ? text.previewLoading
                : preview !== null
                  ? text.previewStats(preview.totalLines, formatBytes(preview.totalBytes))
                  : null}
            </span>
          </div>
          <div className="flex min-h-40 flex-1 overflow-auto rounded-md border border-line bg-surface p-3">
            {hasContent ? (
              <pre className="m-0 min-w-0 flex-1 whitespace-pre font-mono text-xs leading-relaxed text-fg select-text">
                {preview.previewText}
              </pre>
            ) : (
              <p className="text-xs text-fg-muted">{loading ? text.previewLoading : text.previewEmpty}</p>
            )}
          </div>
          {preview?.truncated && (
            <p className="text-[11px] text-fg-muted">
              {text.previewTruncated(preview.previewText.split("\n").length, preview.totalLines)}
            </p>
          )}
        </div>

        {error !== null && <StatusMessage tone="danger" message={error.message} detail={error.detail} />}

        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-line pt-3">
          <div className="min-h-5 text-xs">
            {statusNotice !== null && (
              <span className="inline-flex items-center gap-1.5 text-success">
                <Check size={14} className="shrink-0" aria-hidden="true" />
                <span>{statusNotice}</span>
              </span>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Button
              size="sm"
              variant="secondary"
              disabled={busyAction !== null || !hasContent}
              onClick={() => void handleSave("zip")}
            >
              <Archive size={14} aria-hidden="true" />
              {text.saveAsZip}
            </Button>
            <Button
              size="sm"
              variant="secondary"
              disabled={busyAction !== null || !hasContent}
              onClick={() => void handleSave("log")}
            >
              <Download size={14} aria-hidden="true" />
              {text.saveToFile}
            </Button>
            <Button
              size="sm"
              variant="primary"
              disabled={busyAction !== null || !hasContent}
              onClick={() => void handleCopy()}
            >
              {copiedRecently ? <Check size={14} aria-hidden="true" /> : <Copy size={14} aria-hidden="true" />}
              {copiedRecently ? text.copiedButton : text.copyToClipboard}
            </Button>
          </div>
        </div>
      </div>
    </div>
  )
}
