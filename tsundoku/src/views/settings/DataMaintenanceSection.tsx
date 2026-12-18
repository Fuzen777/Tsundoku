import { useState } from "react"
import { useQueryClient } from "@tanstack/react-query"
import { clearRemovedLinks, openDataFolder, queryKeys } from "../../api"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { Section } from "../../components/Section"
import { StatusMessage } from "../../components/StatusMessage"
import { useAppInfo, useRemovedLinksCount } from "../../queries"
import { strings } from "../../strings"
import { BackupRow } from "./BackupRow"
import { DebugLogRow } from "./DebugLogRow"

const text = strings.settings

/** Settings → Advanced → Data & Maintenance: Data Folder location, Debug Log mode & files, Removed Links cleanup, and Back Up and Restore. */
export function DataMaintenanceSection() {
  const queryClient = useQueryClient()
  const { data: appInfo } = useAppInfo()
  const { data: removedCount = 0 } = useRemovedLinksCount()
  const [openFolderError, setOpenFolderError] = useState<string | null>(null)
  const [clearingRemoved, setClearingRemoved] = useState(false)
  const [clearedCount, setClearedCount] = useState<number | null>(null)
  const [clearRemovedError, setClearRemovedError] = useState<string | null>(null)

  async function showDataFolder() {
    setOpenFolderError(null)
    try {
      await openDataFolder()
    } catch (caught) {
      setOpenFolderError(String(caught))
    }
  }

  async function clearRemoved() {
    setClearingRemoved(true)
    setClearRemovedError(null)
    setClearedCount(null)
    try {
      const cleared = await clearRemovedLinks()
      setClearedCount(cleared)
      queryClient.setQueryData(queryKeys.removedLinksCount, 0)
      await queryClient.invalidateQueries({ queryKey: queryKeys.pending })
    } catch (caught) {
      setClearRemovedError(String(caught))
    } finally {
      setClearingRemoved(false)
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
        <div id="settings-removed-links" className="flex scroll-mt-4 flex-col gap-2 border-t border-line pt-3">
          <div className="flex items-center gap-3">
            <div className="min-w-0 flex-1">
              <p className="font-medium">{text.removedLinks}</p>
              <p className="text-fg-secondary">{text.removedLinksHint(removedCount)}</p>
            </div>
            <Button
              size="sm"
              loading={clearingRemoved}
              disabled={removedCount === 0}
              onClick={() => void clearRemoved()}
            >
              {text.clearRemovedLinks}
            </Button>
          </div>
          {clearedCount !== null && (
            <StatusMessage tone="success" message={text.removedLinksCleared(clearedCount)} />
          )}
          {clearRemovedError !== null && (
            <StatusMessage tone="danger" message={text.removedLinksClearFailed} detail={clearRemovedError} />
          )}
        </div>
        <div id="settings-backup" className="scroll-mt-4">
          <BackupRow />
        </div>
      </Card>
    </Section>
  )
}
