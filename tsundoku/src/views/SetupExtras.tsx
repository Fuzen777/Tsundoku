import { ToggleSwitch } from "@fuzen/ui/react"
import { useState, type ReactNode } from "react"
import { ClipboardPlus, Magnet } from "lucide-react"
import { pickFolder, showBrowserExtension } from "../api"
import { Button } from "../components/Button"
import { Card } from "../components/Card"
import { StatusMessage } from "../components/StatusMessage"
import { IconHeading } from "../components/ToolHeading"
import { TorrentAssociations } from "../components/TorrentAssociations"
import { useBrowserStatus, useSaveAddingOptions, useSaveTorrentOptions } from "../queries"
import { strings } from "../strings"
import { SetupScreen } from "./SetupScreen"

const text = strings.setup.extras

/**
 * The setup's third step: what Tsundoku can also do, all of it off and in Settings too. Each choice is saved at once, so
 * Skip only shows while nothing was turned on.
 */
export function ExtrasScreen({ onNext }: { onNext: () => void }) {
  const adding = useSaveAddingOptions()
  const torrents = useSaveTorrentOptions()
  const { data: browser } = useBrowserStatus()
  const [showError, setShowError] = useState<string | null>(null)
  const root = torrents.options?.root
  const handlers = torrents.options?.handlers
  const nothingChosen =
    !adding.options?.watchClipboard &&
    (root === undefined || root.kind === "notChosen") &&
    !handlers?.magnet &&
    !handlers?.torrentFiles

  async function showFile() {
    setShowError(null)
    try {
      await showBrowserExtension()
    } catch (caught) {
      setShowError(String(caught))
    }
  }

  async function chooseTorrentFolder() {
    const chosen = await pickFolder(strings.settings.torrentRootTitle)
    if (chosen) await torrents.save({ root: { kind: "folder", path: chosen } })
  }

  return (
    <SetupScreen
      title={text.title}
      body={text.body}
      footer={
        <>
          {nothingChosen && (
            <Button variant="ghost" onClick={onNext}>
              {text.skip}
            </Button>
          )}
          <Button variant="primary" onClick={onNext}>
            {strings.setup.continue}
          </Button>
        </>
      }
    >
      <Card className="flex flex-col gap-4 p-4">
        <IconHeading icon={ClipboardPlus} title={text.addingLinks} description={text.addingLinksHint} />
        <ExtraRow title={strings.settings.watchClipboard} detail={text.watchClipboardHint}>
          <ToggleSwitch
            ariaLabel={strings.settings.watchClipboard}
            checked={adding.options?.watchClipboard ?? false}
            disabled={!adding.options}
            onChange={(watchClipboard) => void adding.save({ watchClipboard })}
          />
        </ExtraRow>
        {adding.error && <StatusMessage tone="danger" {...adding.error} />}
        <ExtraRow title={strings.settings.browser.extension} detail={text.extensionHint}>
          <Button size="sm" disabled={!browser?.extension.file} onClick={() => void showFile()}>
            {strings.settings.browser.showFile}
          </Button>
        </ExtraRow>
        {showError !== null && (
          <StatusMessage tone="danger" message={strings.settings.browser.showFailed} detail={showError} />
        )}
      </Card>
      <Card className="flex flex-col gap-4 p-4">
        <IconHeading icon={Magnet} title={text.torrents} description={text.torrentsHint} />
        <ExtraRow
          title={strings.settings.torrentRoot}
          detail={
            root?.kind === "folder"
              ? root.path
              : root?.kind === "downloadFolder"
                ? strings.settings.torrentRootFollows
                : text.torrentFolderHint
          }
        >
          <Button size="sm" disabled={!torrents.options} onClick={() => void chooseTorrentFolder()}>
            {strings.settings.chooseFolder}
          </Button>
        </ExtraRow>
        <div className="flex flex-col gap-3 border-t border-line pt-4">
          <p className="font-medium">{strings.settings.openWith}</p>
          <TorrentAssociations options={torrents.options} save={torrents.save} />
        </div>
        {torrents.error && <StatusMessage tone="danger" {...torrents.error} />}
      </Card>
    </SetupScreen>
  )
}

/** One extra: what it is and does, with its control on the right. */
function ExtraRow({ title, detail, children }: { title: string; detail: string; children: ReactNode }) {
  return (
    <div className="flex items-center gap-3 border-t border-line pt-4">
      <div className="min-w-0 flex-1">
        <p className="font-medium">{title}</p>
        <p className="text-xs wrap-anywhere text-fg-secondary">{detail}</p>
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  )
}
