import { useState } from "react"
import { openDataFolder } from "../../api"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { Section } from "../../components/Section"
import { StatusMessage } from "../../components/StatusMessage"
import { useAppInfo } from "../../queries"
import { strings } from "../../strings"
import { BackupRow } from "./BackupRow"
import { DebugLogRow } from "./DebugLogRow"

const text = strings.settings

/** Settings → Advanced → Data & Maintenance: Data Folder location, Debug Log mode & files, and Back Up and Restore. */
export function DataMaintenanceSection() {
  const { data: appInfo } = useAppInfo()
  const [openFolderError, setOpenFolderError] = useState<string | null>(null)

  async function showDataFolder() {
    setOpenFolderError(null)
    try {
      await openDataFolder()
    } catch (caught) {
      setOpenFolderError(String(caught))
    }
  }

  return (
    <Section title={text.dataMaintenance}>
      <Card className="flex flex-col gap-3 px-4 py-3">
        <div id="settings-data-folder" className="flex scroll-mt-4 items-center gap-3">
          <div className="min-w-0 flex-1">
            <p className="font-medium">{text.dataFolder}</p>
            <p className="text-fg-secondary">{text.dataFolderHint}</p>
            {appInfo && (
              <p className="truncate text-xs text-fg-muted select-text" data-tooltip={appInfo.dataFolder}>
                {appInfo.dataFolder}
              </p>
            )}
          </div>
          <Button size="sm" onClick={() => void showDataFolder()}>
            {text.openDataFolder}
          </Button>
        </div>
        {openFolderError !== null && (
          <StatusMessage tone="danger" message={text.dataFolderOpenFailed} detail={openFolderError} />
        )}
        <div id="settings-debug-log" className="scroll-mt-4">
          <DebugLogRow />
        </div>
        <div id="settings-backup" className="scroll-mt-4">
          <BackupRow />
        </div>
      </Card>
    </Section>
  )
}
