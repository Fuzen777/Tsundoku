import { useState } from "react"
import { CircleArrowUp } from "lucide-react"
import { showBrowserExtension } from "../api"
import { outdatedBrowser } from "../browserRows"
import { useAppActions } from "../navigation"
import { useBrowserStatus } from "../queries"
import { strings } from "../strings"
import { Button } from "./Button"
import { Card } from "./Card"
import { StatusMessage } from "./StatusMessage"

const text = strings.extensionUpdate

/**
 * Above the view when a browser's extension is older than the `.xpi` shipped by this version of
 * Tsundoku: offers Show Extension File, Browser Settings, or Later (which dismisses for this shipped version until
 * next launch).
 */
export function ExtensionUpdateBanner() {
  const { data: status } = useBrowserStatus()
  const { navigate } = useAppActions()
  const [dismissedVersion, setDismissedVersion] = useState<string | null>(null)
  const [showError, setShowError] = useState<string | null>(null)

  const shipped = status?.extension.version ?? ""
  const outdated = outdatedBrowser(status)
  if (!status || !outdated || !shipped || dismissedVersion === shipped) return null
  const installed = outdated.last?.extension ?? ""

  async function showFile() {
    setShowError(null)
    try {
      await showBrowserExtension()
    } catch (caught) {
      setShowError(String(caught))
    }
  }

  return (
    <Card className="flex flex-col gap-3 p-4">
      <div className="flex flex-wrap items-center gap-3">
        <CircleArrowUp size={18} className="shrink-0 text-warning" />
        <div className="min-w-0 flex-1">
          <p className="font-medium">{text.available(shipped)}</p>
          <p className="text-xs text-fg-secondary">{text.detail(installed, shipped)}</p>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          <Button size="sm" variant="ghost" onClick={() => setDismissedVersion(shipped)}>
            {text.later}
          </Button>
          <Button size="sm" variant="secondary" onClick={() => navigate("settings", "settings-browser")}>
            {text.browserSettings}
          </Button>
          <Button size="sm" variant="primary" disabled={!status.extension.file} onClick={() => void showFile()}>
            {text.showFile}
          </Button>
        </div>
      </div>
      {showError !== null && <StatusMessage tone="danger" message={strings.settings.browser.showFailed} detail={showError} />}
    </Card>
  )
}
