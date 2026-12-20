import { useState } from "react"
import type { DebugLogMode } from "../../bindings/DebugLogMode"
import { openDebugLog, showDebugLog } from "../../api"
import { Button } from "../../components/Button"
import { DebugLogExportDialog } from "../../components/DebugLogExportDialog"
import { Checkbox } from "../../components/Field"
import { SegmentedControl } from "../../components/SegmentedControl"
import { StatusMessage } from "../../components/StatusMessage"
import { formatCalendarDate } from "../../format"
import { useDebugLog } from "../../queries"
import { strings } from "../../strings"

const text = strings.settings

const MODE_OPTIONS = [
  { value: "off", label: text.debugLogModes.off, hint: text.debugLogModeHints.off },
  { value: "on", label: text.debugLogModes.on, hint: text.debugLogModeHints.on },
  { value: "advanced", label: text.debugLogModes.advanced, hint: text.debugLogModeHints.advanced },
] as const satisfies readonly { value: DebugLogMode; label: string; hint: string }[]

/**
 * Settings → About's Debug Log: Off, On (one log for 7 days) or Advanced (always, a log every 7 days), with the days
 * of the log being written, and Open Log and Show in Folder for the latest one.
 */
export function DebugLogRow() {
  const { status, save, saveVerbose, error } = useDebugLog()
  const [openError, setOpenError] = useState<string | null>(null)
  const [exportOpen, setExportOpen] = useState(false)
  const mode = status?.mode ?? "off"
  const verbose = status?.verbose ?? false

  async function open(action: () => Promise<void>) {
    setOpenError(null)
    try {
      await action()
    } catch (caught) {
      setOpenError(String(caught))
    }
  }

  const days =
    status?.firstDay && status.lastDay ? [formatCalendarDate(status.firstDay), formatCalendarDate(status.lastDay)] : null
  const line =
    days === null
      ? text.debugLogModeHints.off
      : mode === "on"
        ? text.debugLogOnUntil(days[1])
        : text.debugLogAdvanced(days[0], days[1])

  return (
    <>
      <div className="flex flex-wrap items-center gap-3 border-t border-line pt-3">
        <div className="min-w-0 flex-1 basis-64">
          <p className="font-medium">{text.debugLog}</p>
          <p className="text-fg-secondary">{text.debugLogHint}</p>
          <p className="text-xs text-fg-muted">{line}</p>
        </div>
        <SegmentedControl
          label={text.debugLog}
          options={MODE_OPTIONS}
          value={mode}
          disabled={!status}
          onChange={(chosen) => void save(chosen)}
        />
        <Button size="sm" disabled={!status?.hasLog} onClick={() => setExportOpen(true)}>
          {text.exportDebugLog}
        </Button>
        <Button size="sm" disabled={!status?.hasLog} onClick={() => void open(openDebugLog)}>
          {text.openDebugLog}
        </Button>
        <Button size="sm" onClick={() => void open(showDebugLog)}>
          {text.showDebugLog}
        </Button>
      </div>
      {mode !== "off" && (
        <div className="mt-2.5 flex flex-col gap-1 pl-0.5">
          <Checkbox
            label={text.debugLogVerbose}
            checked={verbose}
            disabled={!status}
            onChange={(checked) => void saveVerbose(checked)}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.debugLogVerboseHint}</p>
        </div>
      )}
      {error !== null && <StatusMessage tone="danger" message={text.debugLogSaveFailed} detail={error} />}
      {openError !== null && <StatusMessage tone="danger" message={text.debugLogOpenFailed} detail={openError} />}
      <DebugLogExportDialog open={exportOpen} onClose={() => setExportOpen(false)} />
    </>
  )
}
