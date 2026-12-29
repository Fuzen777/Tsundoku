import { useState } from "react"
import { copyText } from "../../api"
import type { ClipboardShortcut } from "../../bindings/ClipboardShortcut"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { Checkbox, Field, SelectInput } from "../../components/Field"
import { Section } from "../../components/Section"
import { StatusMessage } from "../../components/StatusMessage"
import { SETTINGS_PLACES } from "../../navigation"
import { useClickNLoadStatus, useSaveAddingOptions } from "../../queries"
import { useIdentity } from "../../identity"
import { forDev, SEND_BUTTONS_USERSCRIPT, SEND_PAGE_BOOKMARK } from "../../sendPage"
import { strings } from "../../strings"

const text = strings.settings

/** The shortcuts to pick from, in the order offered. */
const SHORTCUTS = Object.keys(text.shortcutKeys) as ClipboardShortcut[]

/**
 * Settings → Browser & Capture → Adding Links: clipboard capture, Download Right Away, browser bookmark, send-buttons
 * userscript, and Click'n'Load buttons.
 */
export function AddingSection() {
  const { isDev } = useIdentity()
  const { options, save, error } = useSaveAddingOptions()
  const watching = options?.watchClipboard ?? false
  const shortcut = options?.clipboardShortcut ?? null

  return (
    <Section title={text.adding}>
      <Card className="flex flex-col gap-4 p-4">
        <div className="flex flex-col gap-1">
          <Checkbox
            label={text.watchClipboard}
            checked={watching}
            disabled={!options}
            onChange={(checked) => void save({ watchClipboard: checked })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.watchClipboardHint}</p>
        </div>
        <div className="max-w-xs">
          <Field label={text.clipboardShortcut} hint={text.clipboardShortcutHint} htmlFor={SETTINGS_PLACES.clipboardShortcut}>
            <SelectInput
              id={SETTINGS_PLACES.clipboardShortcut}
              value={shortcut ?? ""}
              disabled={!options}
              onChange={(event) =>
                void save({ clipboardShortcut: (event.target.value || null) as ClipboardShortcut | null })
              }
            >
              <option value="">{text.noShortcut}</option>
              {SHORTCUTS.map((choice) => (
                <option key={choice} value={choice}>
                  {text.shortcutKeys[choice]}
                </option>
              ))}
            </SelectInput>
          </Field>
        </div>
        <CopyBlock
          id={SETTINGS_PLACES.sendPage}
          title={text.browserBookmark}
          hint={text.browserBookmarkHint}
          copyLabel={text.copyBookmark}
          copiedMessage={text.bookmarkCopied}
          value={isDev ? forDev(SEND_PAGE_BOOKMARK) : SEND_PAGE_BOOKMARK}
        />
        <CopyBlock
          id={SETTINGS_PLACES.sendButtons}
          title={text.sendButtons}
          hint={text.sendButtonsHint}
          howTo={text.userscriptHowTo}
          copyLabel={text.copyUserscript}
          copiedMessage={text.userscriptCopied}
          value={isDev ? forDev(SEND_BUTTONS_USERSCRIPT) : SEND_BUTTONS_USERSCRIPT}
        />
        <ClickNLoadSwitch
          on={options?.clickNLoad ?? false}
          disabled={!options}
          onChange={(clickNLoad) => void save({ clickNLoad })}
        />
        <div className="flex flex-col gap-1">
          <Checkbox
            label={text.downloadRightAway}
            checked={options?.downloadRightAway ?? false}
            disabled={!options}
            onChange={(checked) => void save({ downloadRightAway: checked })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.downloadRightAwayHint}</p>
        </div>
        {error && <StatusMessage tone="danger" {...error} />}
      </Card>
    </Section>
  )
}

interface ClickNLoadSwitchProps {
  on: boolean
  disabled: boolean
  /** Saves the setting; saving it on again listens again, after the port was taken. */
  onChange: (on: boolean) => void
}

/**
 * Take Links from Click'n'Load Buttons, with the sites it takes them from and, while it's on but can't listen (another
 * app has the port), why and Try Again.
 */
function ClickNLoadSwitch({ on, disabled, onChange }: ClickNLoadSwitchProps) {
  const { data: status } = useClickNLoadStatus()
  const state = status?.state
  return (
    <div className="flex flex-col gap-1">
      <Checkbox label={text.clickNLoad} checked={on} disabled={disabled} onChange={onChange} />
      {status && <p className="pl-6 text-xs text-fg-muted">{text.clickNLoadHint(status.senders)}</p>}
      {on && status && (state?.kind === "portTaken" || state?.kind === "failed") && (
        <div className="mt-1 pl-6">
          <StatusMessage
            tone="danger"
            message={state.kind === "portTaken" ? text.clickNLoadPortTaken(status.port) : text.clickNLoadFailed}
            detail={state.kind === "failed" ? state.detail : undefined}
          >
            <Button size="sm" onClick={() => onChange(true)}>
              {text.tryAgain}
            </Button>
          </StatusMessage>
        </div>
      )}
    </div>
  )
}

interface CopyBlockProps {
  /** Where Settings scrolls to when another view opens it there. */
  id: string
  title: string
  hint: string
  /** How to use what's copied, under the button. */
  howTo?: string
  copyLabel: string
  copiedMessage: string
  value: string
}

/** A way to add links from a browser: what it does, a button that copies what it takes, and how to use it. */
function CopyBlock({ id, title, hint, howTo, copyLabel, copiedMessage, value }: CopyBlockProps) {
  const [copied, setCopied] = useState<boolean | null>(null)

  async function copy() {
    try {
      await copyText(value)
      setCopied(true)
    } catch {
      setCopied(false)
    }
  }

  return (
    <div id={id} className="flex scroll-mt-4 flex-col gap-1.5">
      <p className="font-medium">{title}</p>
      <p className="text-xs text-fg-muted">{hint}</p>
      <div className="flex items-center gap-3">
        <Button size="sm" onClick={() => void copy()}>
          {copyLabel}
        </Button>
        {copied === true && <StatusMessage tone="success" message={copiedMessage} />}
        {copied === false && <StatusMessage tone="danger" message={strings.errors.unexpected} />}
      </div>
      {howTo && <p className="text-xs text-fg-muted">{howTo}</p>}
    </div>
  )
}
