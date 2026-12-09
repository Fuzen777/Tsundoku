import { useState, type ReactNode } from "react"
import type { SeedUntil } from "../../bindings/SeedUntil"
import type { TorrentOptions } from "../../bindings/TorrentOptions"
import { Card } from "../../components/Card"
import { ChoiceOption } from "../../components/ChoiceOption"
import { Checkbox, Field, TextInput } from "../../components/Field"
import { Section } from "../../components/Section"
import { StatusMessage } from "../../components/StatusMessage"
import { useFieldDraft } from "../../fieldDraft"
import { useSaveTorrentOptions, useTorrentNetworkStatus } from "../../queries"
import { strings } from "../../strings"
import {
  hoursField,
  networkLines,
  parsePortField,
  parseHoursField,
  parseRatioField,
  parseUploadLimitField,
  ratioField,
  uploadLimitField,
} from "../../torrents"

const text = strings.settings

/** The seeding choices, in the order shown. */
const SEED_UNTIL: readonly SeedUntil[] = ["ratioOrTime", "stopped", "notAtAll"]

/** Which of the fields says it was typed wrong. */
type WrongField = "ratio" | "hours" | "uploadLimit" | "port"

/** Saves some of Settings → Torrents, answering whether it did. */
type SaveOptions = (changes: Partial<TorrentOptions>) => Promise<boolean>

/**
 * Settings → Torrents: when a torrent whose files are complete stops seeding (a ratio or a time, whichever comes first;
 * until stopped; or not at all), the speed limits for every torrent together, and the connection: the port with what
 * the engine says of it, Forward the Port, the DHT, Local Peer Discovery and Require Encryption. Each applies at once,
 * to the torrents running now too.
 */
export function TorrentsSection() {
  const { options, save, error } = useSaveTorrentOptions()
  const [wrong, setWrong] = useState<WrongField | null>(null)
  const seeding = options?.seeding
  // A number typed is saved when its field is left or Enter is pressed; one that isn't a number above 0 says so.
  const ratio = useFieldDraft(seeding ? ratioField(seeding.ratioHundredths) : "", async (typed) => {
    const ratioHundredths = parseRatioField(typed)
    setWrong(ratioHundredths === null ? "ratio" : null)
    if (ratioHundredths === null || !seeding) return false
    return save({ seeding: { ...seeding, ratioHundredths } })
  })
  const hours = useFieldDraft(seeding ? hoursField(seeding.minutes) : "", async (typed) => {
    const minutes = parseHoursField(typed)
    setWrong(minutes === null ? "hours" : null)
    if (minutes === null || !seeding) return false
    return save({ seeding: { ...seeding, minutes } })
  })
  const uploadLimit = useFieldDraft(uploadLimitField(options?.uploadLimit ?? null), async (typed) => {
    const limit = parseUploadLimitField(typed)
    setWrong(limit === null ? "uploadLimit" : null)
    if (limit === null) return false
    return save({ uploadLimit: limit === "none" ? null : limit })
  })
  const port = useFieldDraft(options ? String(options.port) : "", async (typed) => {
    const chosen = parsePortField(typed)
    setWrong(chosen === null ? "port" : null)
    if (chosen === null) return false
    return save({ port: chosen })
  })
  const limitsDisabled = !seeding || seeding.until !== "ratioOrTime"

  return (
    <Section title={text.torrents}>
      <Card className="flex flex-col gap-4 p-4">
        <fieldset className="flex flex-col gap-1.5">
          <legend className="mb-1.5 font-medium">{text.seeding}</legend>
          {SEED_UNTIL.map((until) => (
            <div key={until} className="flex flex-col gap-1">
              <ChoiceOption
                name="settings-seed-until"
                checked={seeding?.until === until}
                onSelect={() => seeding && void save({ seeding: { ...seeding, until } })}
                label={text.seedUntilChoices[until].label}
                detail={text.seedUntilChoices[until].detail}
              />
              {until === "ratioOrTime" && (
                <div className="flex flex-wrap items-start gap-4 pb-1 pl-9">
                  <SeedingField
                    id="settings-seed-ratio"
                    label={text.seedRatio}
                    wrong={wrong === "ratio"}
                    disabled={limitsDisabled}
                    saved={ratio.justSaved}
                    inputProps={ratio.inputProps}
                  />
                  <SeedingField
                    id="settings-seed-hours"
                    label={text.seedHours}
                    wrong={wrong === "hours"}
                    disabled={limitsDisabled}
                    saved={hours.justSaved}
                    inputProps={hours.inputProps}
                  />
                </div>
              )}
            </div>
          ))}
          <p className="mt-0.5 text-xs text-fg-muted">{text.seedingHint}</p>
        </fieldset>
        <Group title={text.speedLimits}>
          <Field
            label={text.uploadLimit}
            hint={text.uploadLimitHint}
            error={wrong === "uploadLimit" ? text.notANumberAboveZero : undefined}
            htmlFor="settings-upload-limit"
          >
            <div className="flex items-center gap-3">
              <TextInput
                id="settings-upload-limit"
                inputMode="numeric"
                className="w-32 text-right tabular-nums"
                placeholder={text.uploadLimitPlaceholder}
                disabled={!options}
                {...uploadLimit.inputProps}
              />
              <span className="text-fg-secondary">{text.kilobytesPerSecond}</span>
              {uploadLimit.justSaved && <StatusMessage tone="success" message={text.saved} />}
            </div>
          </Field>
        </Group>
        <Group title={text.connection}>
          <Field
            label={text.torrentPort}
            hint={text.torrentPortHint}
            error={wrong === "port" ? text.notAPort : undefined}
            htmlFor="settings-torrent-port"
          >
            <div className="flex items-center gap-3">
              <TextInput
                id="settings-torrent-port"
                inputMode="numeric"
                className="w-24 text-right tabular-nums"
                disabled={!options}
                aria-invalid={wrong === "port"}
                {...port.inputProps}
              />
              {port.justSaved && <StatusMessage tone="success" message={text.saved} />}
            </div>
          </Field>
          {options && <NetworkStatusLines port={options.port} />}
          <p className="text-xs text-fg-muted">{text.firewallNote}</p>
          <ConnectionSwitches options={options} save={save} />
        </Group>
        {error && <StatusMessage tone="danger" {...error} />}
      </Card>
    </Section>
  )
}

interface SeedingFieldProps {
  id: string
  label: string
  /** What was typed isn't a number above 0. */
  wrong: boolean
  disabled: boolean
  saved: boolean
  inputProps: ReturnType<typeof useFieldDraft>["inputProps"]
}

/** The ratio or the time under Until a Ratio or a Time: a short number field, with its label beside it. */
function SeedingField({ id, label, wrong, disabled, saved, inputProps }: SeedingFieldProps) {
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center gap-2 has-disabled:opacity-50">
        <label htmlFor={id} className="text-fg-secondary">
          {label}
        </label>
        <TextInput
          id={id}
          inputMode="decimal"
          className="w-20 text-right tabular-nums"
          disabled={disabled}
          aria-invalid={wrong}
          {...inputProps}
        />
        {saved && <StatusMessage tone="success" message={text.saved} />}
      </div>
      {wrong && (
        <p role="alert" className="text-xs text-danger">
          {text.notANumberAboveZero}
        </p>
      )}
    </div>
  )
}

/** A part of the section under a heading of its own, past a hairline. */
function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-3 border-t border-line pt-4">
      <h3 className="font-medium">{title}</h3>
      {children}
    </div>
  )
}

/** What the engine says of its network under the port, read again every 2 seconds: a line each. */
function NetworkStatusLines({ port }: { port: number }) {
  const { data: status } = useTorrentNetworkStatus()
  if (!status) return null
  return (
    <div className="flex flex-col gap-1.5" aria-live="polite">
      {networkLines(status, port).map((line) => (
        <StatusMessage key={line.message} tone={line.tone} message={line.message} detail={line.detail} />
      ))}
    </div>
  )
}

/** The connection's switches, each saved as soon as it's ticked, with what it does under it. */
function ConnectionSwitches({ options, save }: { options: TorrentOptions | undefined; save: SaveOptions }) {
  const switches = [
    { key: "portForwarding", label: text.portForwarding, hint: text.portForwardingHint },
    { key: "dht", label: text.dht, hint: text.dhtHint },
    { key: "localDiscovery", label: text.localDiscovery, hint: text.localDiscoveryHint },
    { key: "requireEncryption", label: text.requireEncryption, hint: text.requireEncryptionHint },
  ] as const
  return (
    <>
      {switches.map(({ key, label, hint }) => (
        <div key={key} className="flex flex-col gap-1">
          <Checkbox
            label={label}
            checked={options?.[key] ?? false}
            disabled={!options}
            onChange={(checked) => void save({ [key]: checked })}
          />
          <p className="pl-6 text-xs text-fg-muted">{hint}</p>
        </div>
      ))}
    </>
  )
}
