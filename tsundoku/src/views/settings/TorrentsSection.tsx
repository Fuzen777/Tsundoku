import { useState, type ChangeEvent, type KeyboardEvent, type ReactNode } from "react"
import { openDefaultApps, pickFolder } from "../../api"
import type { SeedUntil } from "../../bindings/SeedUntil"
import type { TorrentOptions } from "../../bindings/TorrentOptions"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { ChoiceOption } from "../../components/ChoiceOption"
import { Checkbox, Field, SelectInput, TextInput } from "../../components/Field"
import { Section } from "../../components/Section"
import { StatusMessage } from "../../components/StatusMessage"
import { useFieldDraft } from "../../fieldDraft"
import {
  useSaveTorrentOptions,
  useTorrentFolderStatus,
  useTorrentHandlersStatus,
  useTorrentNetworkStatus,
} from "../../queries"
import { strings } from "../../strings"
import {
  hoursField,
  MOST_TORRENTS_AT_ONCE,
  networkLines,
  offersDefaultApps,
  openedByLine,
  parseHoursField,
  parsePeersField,
  parsePortField,
  parseProxyHostField,
  parseProxyPortField,
  parseRatioField,
  parseSlowBelowField,
  parseSpeedLimitField,
  peersField,
  proxyAddress,
  ratioField,
  shownTorrentFolder,
  SLOW_FOR_CHOICES,
  slowBelowField,
  speedLimitField,
  torrentFolderMissing,
} from "../../torrents"

const text = strings.settings

/** The seeding choices, in the order shown. */
const SEED_UNTIL: readonly SeedUntil[] = ["ratioOrTime", "stopped", "notAtAll"]

/** Which of the fields says it was typed wrong. */
type WrongField = "ratio" | "hours" | "downloadLimit" | "uploadLimit" | "port" | "peers"

/** Torrents Downloading at Once's choices. */
const AT_ONCE_CHOICES = Array.from({ length: MOST_TORRENTS_AT_ONCE }, (_, index) => index + 1)

/** Saves some of Settings → Torrents, answering whether it did. */
type SaveOptions = (changes: Partial<TorrentOptions>) => Promise<boolean>

/**
 * Settings → Torrents: when a torrent whose files are complete stops seeding (a ratio or a time, whichever comes first;
 * until stopped; or not at all), the speed limits for every torrent together and how many download at once, when a
 * downloading torrent's color turns amber or red (Health Colors), and the
 * connection: the port with what the engine says of it, Forward the Port, the DHT, Local Peer Discovery, Require
 * Encryption and the most peers per torrent; a SOCKS5 proxy; where torrents download until finished; .torrent files
 * saved in a folder, added by themselves; and
 * Windows opening magnet links and .torrent files with Tsundoku. Each applies at once, to the torrents running now too.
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
  const downloadLimit = useFieldDraft(speedLimitField(options?.downloadLimit ?? null), async (typed) => {
    const limit = parseSpeedLimitField(typed)
    setWrong(limit === null ? "downloadLimit" : null)
    if (limit === null) return false
    return save({ downloadLimit: limit === "none" ? null : limit })
  })
  const uploadLimit = useFieldDraft(speedLimitField(options?.uploadLimit ?? null), async (typed) => {
    const limit = parseSpeedLimitField(typed)
    setWrong(limit === null ? "uploadLimit" : null)
    if (limit === null) return false
    return save({ uploadLimit: limit === "none" ? null : limit })
  })
  const peers = useFieldDraft(peersField(options?.peersPerTorrent ?? null), async (typed) => {
    const most = parsePeersField(typed)
    setWrong(most === null ? "peers" : null)
    if (most === null) return false
    return save({ peersPerTorrent: most === "engine" ? null : most })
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
          <div className="flex flex-wrap items-start gap-x-8 gap-y-4">
            <SpeedLimitField
              id="settings-download-limit"
              label={text.downloadLimit}
              wrong={wrong === "downloadLimit"}
              disabled={!options}
              draft={downloadLimit}
            />
            <SpeedLimitField
              id="settings-upload-limit"
              label={text.uploadLimit}
              wrong={wrong === "uploadLimit"}
              disabled={!options}
              draft={uploadLimit}
            />
            <Field label={text.torrentsAtOnce} htmlFor="settings-torrents-at-once">
              <SelectInput
                id="settings-torrents-at-once"
                className="w-24"
                value={options?.downloadsAtOnce ?? 3}
                disabled={!options}
                onChange={(event) => void save({ downloadsAtOnce: Number(event.target.value) })}
              >
                {AT_ONCE_CHOICES.map((count) => (
                  <option key={count} value={count}>
                    {count}
                  </option>
                ))}
              </SelectInput>
            </Field>
          </div>
          <p className="text-xs text-fg-muted">{text.speedLimitsHint}</p>
        </Group>
        <HealthGroup options={options} save={save} />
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
          {options && (
            <NetworkStatusLines
              port={options.port}
              proxy={options.proxy ? proxyAddress(options.proxy.host, options.proxy.port) : null}
            />
          )}
          <p className="text-xs text-fg-muted">{text.firewallNote}</p>
          <ConnectionSwitches options={options} save={save} />
          {options?.proxy && <p className="text-xs text-fg-muted">{text.proxyOverrides}</p>}
          <Field
            label={text.peersPerTorrent}
            hint={text.peersPerTorrentHint}
            error={wrong === "peers" ? text.notAPeerCount : undefined}
            htmlFor="settings-peers-per-torrent"
          >
            <div className="flex items-center gap-3">
              <TextInput
                id="settings-peers-per-torrent"
                inputMode="numeric"
                className="w-40 text-right tabular-nums"
                placeholder={text.peersPerTorrentPlaceholder}
                disabled={!options}
                aria-invalid={wrong === "peers"}
                {...peers.inputProps}
              />
              {peers.justSaved && <StatusMessage tone="success" message={text.saved} />}
            </div>
          </Field>
        </Group>
        <ProxyGroup options={options} save={save} />
        <UnfinishedGroup options={options} save={save} />
        <FolderGroup options={options} save={save} />
        <OpenWithGroup options={options} save={save} />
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

interface SpeedLimitFieldProps {
  id: string
  label: string
  /** What was typed isn't a number above 0. */
  wrong: boolean
  disabled: boolean
  draft: ReturnType<typeof useFieldDraft>
}

/** A speed limit in KB/s, empty for none, saved when it's left or Enter is pressed. */
function SpeedLimitField({ id, label, wrong, disabled, draft }: SpeedLimitFieldProps) {
  return (
    <Field label={label} error={wrong ? text.notANumberAboveZero : undefined} htmlFor={id}>
      <div className="flex items-center gap-3">
        <TextInput
          id={id}
          inputMode="numeric"
          className="w-32 text-right tabular-nums"
          placeholder={text.speedLimitPlaceholder}
          disabled={disabled}
          aria-invalid={wrong}
          {...draft.inputProps}
        />
        <span className="text-fg-secondary">{text.kilobytesPerSecond}</span>
        {draft.justSaved && <StatusMessage tone="success" message={text.saved} />}
      </div>
    </Field>
  )
}

/** Health Colors: the speed below which a downloading torrent is slow (amber) once it lasts as long as For at Least
 * says, and red once it has no peers for as long (`TorrentHealthSettings`). The speed is saved when its field is left
 * or Enter is pressed; one that isn't a number above 0 says so. */
function HealthGroup({ options, save }: { options: TorrentOptions | undefined; save: SaveOptions }) {
  const [wrong, setWrong] = useState(false)
  const health = options?.health
  const slowBelow = useFieldDraft(health ? slowBelowField(health.slowBelow) : "", async (typed) => {
    const bytes = parseSlowBelowField(typed)
    setWrong(bytes === null)
    if (bytes === null || !health) return false
    return save({ health: { ...health, slowBelow: bytes } })
  })
  // A time settings.json holds that isn't among the choices shows as one, so the select never shows another.
  const choices =
    health && !SLOW_FOR_CHOICES.includes(health.slowForSeconds)
      ? [...SLOW_FOR_CHOICES, health.slowForSeconds].sort((first, second) => first - second)
      : SLOW_FOR_CHOICES
  return (
    <Group title={text.healthColors}>
      <div className="flex flex-wrap items-start gap-x-8 gap-y-4">
        <Field label={text.slowBelow} error={wrong ? text.notANumberAboveZero : undefined} htmlFor="settings-slow-below">
          <div className="flex items-center gap-3">
            <TextInput
              id="settings-slow-below"
              inputMode="numeric"
              className="w-32 text-right tabular-nums"
              disabled={!options}
              aria-invalid={wrong}
              {...slowBelow.inputProps}
            />
            <span className="text-fg-secondary">{text.kilobytesPerSecond}</span>
            {slowBelow.justSaved && <StatusMessage tone="success" message={text.saved} />}
          </div>
        </Field>
        <Field label={text.slowFor} htmlFor="settings-slow-for">
          <SelectInput
            id="settings-slow-for"
            className="w-40"
            value={health?.slowForSeconds ?? 60}
            disabled={!options}
            onChange={(event) =>
              health && void save({ health: { ...health, slowForSeconds: Number(event.target.value) } })
            }
          >
            {choices.map((seconds) => (
              <option key={seconds} value={seconds}>
                {text.slowForChoice(seconds)}
              </option>
            ))}
          </SelectInput>
        </Field>
      </div>
      <p className="text-xs text-fg-muted">{text.healthColorsHint}</p>
    </Group>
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

/** What the engine says of its network under the port, or through the proxy, read again every 2 seconds: a line
 * each. */
function NetworkStatusLines({ port, proxy }: { port: number; proxy: string | null }) {
  const { data: status } = useTorrentNetworkStatus()
  if (!status) return null
  return (
    <div className="flex flex-col gap-1.5" aria-live="polite">
      {networkLines(status, port, proxy).map((line) => (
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

/**
 * The proxy: its host (empty for none) and port, saved together once both are there, then a user name and a password,
 * each saved when left or on Enter. The password is never read back: the field shows that one is kept, with Forget
 * Password.
 */
function ProxyGroup({ options, save }: { options: TorrentOptions | undefined; save: SaveOptions }) {
  const proxy = options?.proxy ?? null
  const [wrong, setWrong] = useState<"host" | "port" | null>(null)
  // The host and port as typed, until both are saved together; null shows them as saved.
  const [address, setAddress] = useState<{ host: string; port: string } | null>(null)
  const [addressSaved, setAddressSaved] = useState(false)
  const shown = address ?? { host: proxy?.host ?? "", port: proxy ? String(proxy.port) : "" }

  async function commitAddress() {
    if (address === null) return
    if (await saveAddress(address.host, address.port)) {
      setAddress(null)
      setAddressSaved(true)
    }
  }

  function addressProps(part: "host" | "port") {
    return {
      value: shown[part],
      onChange: (event: ChangeEvent<HTMLInputElement>) => {
        setAddressSaved(false)
        setAddress({ ...shown, [part]: event.target.value })
      },
      onBlur: () => void commitAddress(),
      onKeyDown: (event: KeyboardEvent<HTMLInputElement>) => {
        if (event.key === "Enter") void commitAddress()
      },
    }
  }

  async function saveAddress(hostText: string, portText: string) {
    const host = parseProxyHostField(hostText)
    if (host === null) {
      setWrong("host")
      return false
    }
    if (host === "none") {
      setWrong(null)
      return proxy === null || save({ proxy: null })
    }
    const port = parseProxyPortField(portText)
    if (port === null) {
      // Without a port yet, the host waits for one.
      setWrong(portText.trim() === "" ? null : "port")
      return false
    }
    setWrong(null)
    if (proxy && proxy.host === host && proxy.port === port) return true
    return save({ proxy: { host, port, user: proxy?.user ?? "", hasPassword: false, password: null } })
  }

  const user = useFieldDraft(proxy?.user ?? "", async (typed) => {
    if (!proxy) return false
    if (typed.trim() === proxy.user) return true
    return save({ proxy: { ...proxy, user: typed.trim(), password: null } })
  })
  const password = useFieldDraft("", async (typed) => {
    // Empty keeps the one kept.
    if (!proxy || typed === "") return true
    return save({ proxy: { ...proxy, password: typed } })
  })

  return (
    <Group title={text.proxy}>
      <div className="flex flex-wrap items-start gap-x-6 gap-y-4">
        <Field
          label={text.proxyHost}
          error={wrong === "host" ? text.notAProxyHost : undefined}
          htmlFor="settings-proxy-host"
        >
          <TextInput
            id="settings-proxy-host"
            className="w-64"
            placeholder={text.proxyHostPlaceholder}
            disabled={!options}
            aria-invalid={wrong === "host"}
            {...addressProps("host")}
          />
        </Field>
        <Field
          label={text.proxyPort}
          error={wrong === "port" ? text.notAProxyPort : undefined}
          htmlFor="settings-proxy-port"
        >
          <div className="flex items-center gap-3">
            <TextInput
              id="settings-proxy-port"
              inputMode="numeric"
              className="w-24 text-right tabular-nums"
              placeholder="1080"
              disabled={!options}
              aria-invalid={wrong === "port"}
              {...addressProps("port")}
            />
            {addressSaved && <StatusMessage tone="success" message={text.saved} />}
          </div>
        </Field>
      </div>
      <div className="flex flex-wrap items-start gap-x-6 gap-y-4">
        <Field label={text.proxyUser} htmlFor="settings-proxy-user">
          <div className="flex items-center gap-3">
            <TextInput
              id="settings-proxy-user"
              className="w-64"
              placeholder={text.proxyUserPlaceholder}
              disabled={!proxy}
              {...user.inputProps}
            />
            {user.justSaved && <StatusMessage tone="success" message={text.saved} />}
          </div>
        </Field>
        <Field label={text.proxyPassword} hint={text.proxyPasswordHint} htmlFor="settings-proxy-password">
          <div className="flex items-center gap-3">
            <TextInput
              id="settings-proxy-password"
              type="password"
              className="w-64"
              placeholder={proxy?.hasPassword ? text.proxyPasswordKept : ""}
              disabled={!proxy || proxy.user === ""}
              {...password.inputProps}
            />
            {proxy?.hasPassword && (
              <Button variant="ghost" size="sm" onClick={() => void save({ proxy: { ...proxy, password: "" } })}>
                {text.forgetProxyPassword}
              </Button>
            )}
            {password.justSaved && <StatusMessage tone="success" message={text.saved} />}
          </div>
        </Field>
      </div>
      <p className="text-xs text-fg-muted">{text.proxyHint}</p>
    </Group>
  )
}

/**
 * Unfinished Torrents: the switch, and the folder they download into until finished (Unfinished Torrents on each
 * torrent's own drive unless one is chosen, with Choose Folder… and Use Default). Each is saved at once, for the torrents
 * started from then on.
 */
function UnfinishedGroup({ options, save }: { options: TorrentOptions | undefined; save: SaveOptions }) {
  const settings = options?.unfinished ?? { on: true, folder: null }
  const shown = settings.folder ?? options?.defaultUnfinishedFolder ?? ""

  async function chooseFolder() {
    const chosen = await pickFolder(text.unfinishedTitle)
    if (chosen) await save({ unfinished: { ...settings, folder: chosen } })
  }

  return (
    <Group title={text.unfinished}>
      <div className="flex flex-col gap-1">
        <Checkbox
          label={text.unfinishedOn}
          checked={settings.on}
          disabled={!options}
          onChange={(on) => void save({ unfinished: { ...settings, on } })}
        />
        <p className="pl-6 text-xs text-fg-muted">{text.unfinishedOnHint}</p>
      </div>
      <Field label={text.unfinishedFolder} hint={text.unfinishedFolderHint}>
        <div className="flex gap-2">
          <TextInput readOnly className="flex-1" value={shown} data-tooltip={shown} disabled={!settings.on} />
          <Button disabled={!options || !settings.on} onClick={() => void chooseFolder()}>
            {text.chooseFolder}
          </Button>
          {settings.folder && (
            <Button
              variant="ghost"
              disabled={!settings.on}
              onClick={() => void save({ unfinished: { ...settings, folder: null } })}
            >
              {text.useDefaultFolder}
            </Button>
          )}
        </div>
      </Field>
    </Group>
  )
}

/**
 * Add from a Folder: the switch, the folder (the Downloads folder unless another is chosen, with Choose Folder… and Use
 * Default), whether it can be found while the switch is on, and Move Each File to the Recycle Bin Once Added. Each is
 * saved at once; turning it on or choosing another folder leaves the files already there alone.
 */
function FolderGroup({ options, save }: { options: TorrentOptions | undefined; save: SaveOptions }) {
  const { data: status } = useTorrentFolderStatus()
  const settings = options?.folder ?? { on: false, folder: null, recycle: false }
  const shown = shownTorrentFolder(settings, status)

  async function chooseFolder() {
    const chosen = await pickFolder(text.fromFolderTitle)
    if (chosen) await save({ folder: { ...settings, folder: chosen } })
  }

  return (
    <Group title={text.fromFolder}>
      <div className="flex flex-col gap-1">
        <Checkbox
          label={text.fromFolderOn}
          checked={settings.on}
          disabled={!options}
          onChange={(on) => void save({ folder: { ...settings, on } })}
        />
        <p className="pl-6 text-xs text-fg-muted">{text.fromFolderOnHint}</p>
      </div>
      <Field label={text.fromFolderFolder} hint={text.fromFolderFolderHint}>
        <div className="flex gap-2">
          <TextInput readOnly className="flex-1" value={shown} data-tooltip={shown} />
          <Button disabled={!options} onClick={() => void chooseFolder()}>
            {text.chooseFolder}
          </Button>
          {settings.folder && (
            <Button variant="ghost" onClick={() => void save({ folder: { ...settings, folder: null } })}>
              {text.useDefaultFolder}
            </Button>
          )}
        </div>
      </Field>
      {settings.on && torrentFolderMissing(status) && (
        <div aria-live="polite">
          <StatusMessage tone="warning" message={text.fromFolderMissing} />
        </div>
      )}
      <div className="flex flex-col gap-1">
        <Checkbox
          label={text.fromFolderRecycle}
          checked={settings.recycle}
          disabled={!options}
          onChange={(recycle) => void save({ folder: { ...settings, recycle } })}
        />
        <p className="pl-6 text-xs text-fg-muted">{text.fromFolderRecycleHint}</p>
      </div>
    </Group>
  )
}

/**
 * Open with Tsundoku: a switch each for magnet links and .torrent files, saved at once, each with who Windows opens
 * them with now, read every 2 seconds; while a switch is on and another app opens them, Windows' Default Apps
 * settings, where the user's choice is made.
 */
function OpenWithGroup({ options, save }: { options: TorrentOptions | undefined; save: SaveOptions }) {
  const { data: status } = useTorrentHandlersStatus()
  const [openFailed, setOpenFailed] = useState<string | null>(null)
  const handlers = options?.handlers ?? { magnet: false, torrentFiles: false }
  const switches = [
    { key: "magnet", label: text.openMagnets, hint: text.openMagnetsHint },
    { key: "torrentFiles", label: text.openTorrentFiles, hint: text.openTorrentFilesHint },
  ] as const

  async function chooseInWindows() {
    setOpenFailed(null)
    try {
      await openDefaultApps()
    } catch (caught) {
      setOpenFailed(String(caught))
    }
  }

  return (
    <Group title={text.openWith}>
      {switches.map(({ key, label, hint }) => {
        const line = status ? openedByLine(key, status[key], handlers[key]) : null
        return (
          <div key={key} className="flex flex-col gap-1.5">
            <div className="flex flex-col gap-1">
              <Checkbox
                label={label}
                checked={handlers[key]}
                disabled={!options}
                onChange={(on) => void save({ handlers: { ...handlers, [key]: on } })}
              />
              <p className="pl-6 text-xs text-fg-muted">{hint}</p>
            </div>
            {line && (
              <div className="pl-6" aria-live="polite">
                <StatusMessage tone={line.tone} message={line.message} detail={line.detail} />
              </div>
            )}
          </div>
        )
      })}
      <p className="text-xs text-fg-muted">{text.openWithHint}</p>
      {status && offersDefaultApps(status, handlers) && (
        <div>
          <Button size="sm" onClick={() => void chooseInWindows()}>
            {text.chooseInWindows}
          </Button>
        </div>
      )}
      {openFailed !== null && <StatusMessage tone="danger" message={text.defaultAppsFailed} detail={openFailed} />}
    </Group>
  )
}
