import { useState } from "react"
import { StatusMessage as KitStatusMessage } from "@fuzen/ui/react"
import { openBrowser } from "../api"
import { browserRow } from "../browserRows"
import { useAppActions } from "../navigation"
import { useBrowserStatus } from "../queries"
import { strings } from "../strings"
import { StatusMessage } from "./StatusMessage"

const text = strings.waitingForBrowser

/** How long Open stays busy: a browser takes a moment to show, and what waited goes on by itself. */
const OPENING_MS = 3000

/**
 * Why a download, a link or a check in Feeds waits for a browser, whose sign-in only it can give, with a button that
 * opens it. One that never had Tsundoku's extension is set up instead, as opening it wouldn't help.
 */
export function WaitingForBrowser({ browser, waits }: { browser: string | null; waits: keyof typeof text.open }) {
  const { data: status } = useBrowserStatus()
  const { navigate } = useAppActions()
  const [opening, setOpening] = useState(false)
  const [failed, setFailed] = useState<string | null>(null)

  if (browser === null) return <KitStatusMessage tone="warning" message={text.anyBrowser} />

  async function open(name: string) {
    setFailed(null)
    setOpening(true)
    try {
      await openBrowser(name)
      window.setTimeout(() => setOpening(false), OPENING_MS)
    } catch (caught) {
      setOpening(false)
      setFailed(String(caught))
    }
  }

  const needsSetUp = browserRow(status, browser)?.last === null
  return (
    <div className="flex flex-col gap-2">
      <KitStatusMessage
        tone="warning"
        message={needsSetUp ? text.setUp[waits](browser) : text.open[waits](browser)}
        primaryAction={
          needsSetUp
            ? { label: text.setUpAction(browser), onClick: () => navigate("settings", "settings-browser") }
            : { label: text.openAction(browser), loading: opening, onClick: () => void open(browser) }
        }
      />
      {failed !== null && <StatusMessage tone="danger" message={text.openFailed(browser)} detail={failed} />}
    </div>
  )
}
