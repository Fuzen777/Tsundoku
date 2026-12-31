import { useEffect, useState } from "react"
import { Badge } from "@fuzen/ui/react"
import { Check, ChevronRight, Copy, ExternalLink } from "lucide-react"
import type { BrowserRow } from "../../bindings/BrowserRow"
import type { ShippedExtension } from "../../bindings/ShippedExtension"
import { copyText, openBrowser, showBrowserExtension } from "../../api"
import { describeBrowserRow } from "../../browserRows"
import { Button } from "../../components/Button"
import { Collapsible } from "../../components/Collapsible"
import { StatusMessage } from "../../components/StatusMessage"
import { classes } from "../../components/styles"
import { strings } from "../../strings"

const text = strings.settings.browser.rows

/** How long the button says the address was copied. */
const COPIED_FOR_MS = 4000

/**
 * The browsers on this PC, one row each: whether Tsundoku's extension is in it and connected, and how to install it,
 * unfolded by its Set Up button or its arrow. One at a time, so there's only one main button.
 */
export function BrowserRows({ rows, shipped }: { rows: readonly BrowserRow[]; shipped: ShippedExtension }) {
  const [open, setOpen] = useState<string | null>(null)
  if (rows.length === 0) return <p className="border-t border-line pt-3 text-xs text-fg-muted">{text.noBrowser}</p>
  return (
    <ul className="flex flex-col">
      {rows.map((row) => (
        <Row
          key={row.name}
          row={row}
          shipped={shipped}
          open={open === row.name}
          onToggle={() => setOpen(open === row.name ? null : row.name)}
        />
      ))}
    </ul>
  )
}

function Row({
  row,
  shipped,
  open,
  onToggle,
}: {
  row: BrowserRow
  shipped: ShippedExtension
  open: boolean
  onToggle: () => void
}) {
  return (
    <li className="flex flex-col gap-2 border-t border-line py-2.5 last:pb-0">
      <div className="flex items-center gap-3">
        <button
          type="button"
          aria-expanded={open}
          onClick={onToggle}
          className="flex min-w-0 flex-1 items-center gap-2.5 rounded text-left focus-visible:outline-2 focus-visible:outline-accent"
        >
          <ChevronRight
            size={14}
            aria-hidden
            className={classes(
              "shrink-0 text-fg-muted transition-transform duration-200 motion-reduce:transition-none",
              open && "rotate-90",
            )}
          />
          <span
            aria-hidden
            className={classes("size-2 shrink-0 rounded-full", row.connected ? "bg-success" : "bg-fg-muted")}
          />
          <span className="flex min-w-0 flex-col">
            <span className="truncate font-medium">{row.name || strings.settings.browser.aBrowser}</span>
            <span className="truncate text-xs text-fg-muted">{describeBrowserRow(row)}</span>
          </span>
        </button>
        {row.connected ? (
          <Badge tone="success">{text.connected}</Badge>
        ) : (
          row.last === null && (
            <Button size="sm" onClick={onToggle}>
              {open ? text.hideSteps : text.setUp}
            </Button>
          )
        )}
      </div>
      {row.last?.mode === "off" && <StatusMessage tone="neutral" message={text.off(row.name)} />}
      {row.outdated && (
        <StatusMessage tone="warning" message={text.older(row.last?.extension ?? "", shipped.version)} />
      )}
      <Collapsible open={open} gap={2}>
        <Steps row={row} shipped={shipped} />
      </Collapsible>
    </li>
  )
}

/** How to install the extension in one browser, with buttons to its page for that and to what to pick there. */
function Steps({ row, shipped }: { row: BrowserRow; shipped: ShippedExtension }) {
  const { address, opens } = row.extensionsPage
  const [copied, setCopied] = useState(false)
  const [everCopied, setEverCopied] = useState(false)
  const [failed, setFailed] = useState<{ message: string; detail: string } | null>(null)
  const picked = row.chromium ? shipped.folder : shipped.file

  useEffect(() => {
    if (!copied) return
    const timer = window.setTimeout(() => setCopied(false), COPIED_FOR_MS)
    return () => window.clearTimeout(timer)
  }, [copied])

  async function goToPage() {
    setFailed(null)
    try {
      if (!opens) {
        await copyText(address)
        setCopied(true)
        setEverCopied(true)
      }
      await openBrowser(row.name, true)
    } catch (caught) {
      setFailed({ message: strings.waitingForBrowser.openFailed(row.name), detail: String(caught) })
    }
  }

  async function show() {
    setFailed(null)
    try {
      await showBrowserExtension(row.chromium)
    } catch (caught) {
      setFailed({ message: strings.settings.browser.showFailed, detail: String(caught) })
    }
  }

  const steps = row.chromium ? text.chromiumSteps(row.name, address) : text.firefoxSteps(row.name)
  return (
    <div className="flex flex-col gap-2 rounded-lg border border-line bg-bg px-3.5 py-3">
      <ol className="list-decimal pl-5 text-fg-secondary">
        {steps.map((step) => (
          <li key={step.join("")}>
            {step.map((part, at) =>
              // Every other part is what to type or look for as it is.
              at % 2 === 1 ? (
                <code key={part} className="font-mono text-xs text-fg select-text">
                  {part}
                </code>
              ) : (
                part
              ),
            )}
          </li>
        ))}
      </ol>
      <div className="flex flex-wrap items-center justify-end gap-2">
        <p className="min-w-40 flex-1 truncate font-mono text-xs text-fg-muted select-text" data-tooltip={picked}>
          {picked}
        </p>
        <Button size="sm" onClick={() => void goToPage()}>
          {opens ? <ExternalLink size={14} /> : copied ? <Check size={14} /> : <Copy size={14} />}
          {opens ? text.openPage[row.chromium ? "chromium" : "firefox"] : copied ? text.copied : text.copyAndOpen(row.name)}
        </Button>
        <Button size="sm" variant="primary" disabled={!picked} onClick={() => void show()}>
          {row.chromium ? text.showFolder : text.showFile}
        </Button>
      </div>
      {everCopied && <StatusMessage tone="success" message={text.pasteIt(row.name)} />}
      <p className="text-xs text-fg-muted">{row.chromium ? text.onceOnly(row.name) : text.eachVersion}</p>
      {failed && <StatusMessage tone="danger" {...failed} />}
    </div>
  )
}
