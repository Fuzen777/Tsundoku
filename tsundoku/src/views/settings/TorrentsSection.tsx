import { useState, type ChangeEvent, type KeyboardEvent, type ReactNode } from "react"
import { ChevronDown, ChevronRight } from "lucide-react"
import { openDefaultApps, pickFolder } from "../../api"
import type { AfterUnpacking } from "../../bindings/AfterUnpacking"
import type { SeedUntil } from "../../bindings/SeedUntil"
import type { TorrentOptions } from "../../bindings/TorrentOptions"
import type { TorrentAdvancedGroup } from "../../settingsCatalog"
import { AtOnceSelect } from "../../components/AtOnceSelect"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { ChoiceOption } from "../../components/ChoiceOption"
import { Checkbox, Field, SelectInput, TextInput } from "../../components/Field"
import { Section } from "../../components/Section"
import { SegmentedControl } from "../../components/SegmentedControl"
import { SpeedLimitField } from "../../components/SpeedLimitInput"
import { StatusMessage } from "../../components/StatusMessage"
import { useFieldDraft } from "../../fieldDraft"
import {
  useSaveTorrentOptions,
  useTorrentFolderStatus,
  useTorrentHandlersStatus,
  useTorrentNetworkStatus,
} from "../../queries"
import { useIdentity } from "../../identity"
import { strings } from "../../strings"
import {
  hoursField,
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

/** What happens to a pure-archive torrent's archive files once seeding finishes or unpack completes without seeding. */
const AFTER_SEEDING_CHOICES: readonly { value: AfterUnpacking; label: string }[] = (
  ["keep", "recycleBin", "delete"] as const
).map((after) => ({ value: after, label: text.afterUnpackingChoices[after] }))

/** Which of the fields says it was typed wrong. */
type WrongField = "ratio" | "hours" | "port" | "peers"

/** Saves some of Settings → Torrents, answering whether it did. */
type SaveOptions = (changes: Partial<TorrentOptions>) => Promise<boolean>

/**
 * Settings → Torrents → Seeding & Archives: when a completed torrent stops sharing and what happens to pure-archive
 * seeding archives once seeding finishes.
 */
export function TorrentsSeedingSection() {
  const { options, save, error } = useSaveTorrentOptions()
  const [wrong, setWrong] = useState<"ratio" | "hours" | null>(null)
  const seeding = options?.seeding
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
  const limitsDisabled = !seeding || seeding.until !== "ratioOrTime"

  return (
    <Section title={text.torrentsSeeding}>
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
          <div className="pt-2">
            <Field label={text.afterSeedingArchives} hint={text.afterSeedingArchivesHint}>
              <SegmentedControl
                label={text.afterSeedingArchives}
                options={AFTER_SEEDING_CHOICES}
                value={options?.afterSeedingArchives ?? "keep"}
                disabled={!options}
                onChange={(afterSeedingArchives) => void save({ afterSeedingArchives })}
              />
            </Field>
          </div>
        </fieldset>
        {error && <StatusMessage tone="danger" {...error} />}
      </Card>
    </Section>
  )
}

/** Settings → Torrents → Speed & Queue: torrent download/upload speed limits and concurrency. */
export function TorrentsSpeedSection() {
  const { options, save, error } = useSaveTorrentOptions()
  return (
    <Section title={text.torrentsSpeed}>
      <Card className="flex flex-col gap-4 p-4">
        <div className="flex flex-wrap items-start gap-x-8 gap-y-4">
          <SpeedLimitField
            id="settings-download-limit"
            label={text.downloadLimit}
            plainUnit="K"
            saved={speedLimitField(options?.downloadLimit ?? null)}
            disabled={!options}
            inputClassName="w-36"
            onSave={(downloadLimit) => save({ downloadLimit })}
          />
          <SpeedLimitField
            id="settings-upload-limit"
            label={text.uploadLimit}
            plainUnit="K"
            saved={speedLimitField(options?.uploadLimit ?? null)}
            disabled={!options}
            inputClassName="w-36"
            onSave={(uploadLimit) => save({ uploadLimit })}
          />
          <Field label={text.torrentsAtOnce} htmlFor="settings-torrents-at-once">
            <AtOnceSelect
              id="settings-torrents-at-once"
              className="w-36"
              value={options?.downloadsAtOnce ?? 3}
              disabled={!options}
              onChange={(downloadsAtOnce) => void save({ downloadsAtOnce })}
            />
          </Field>
        </div>
        <p className="text-xs text-fg-muted">{text.speedLimitsHint}</p>
        {error && <StatusMessage tone="danger" {...error} />}
      </Card>
    </Section>
  )
}

/** Settings → Torrents → Folders & Open With: the Torrent Folder, Unfinished Torrents, watched .torrent folder, and
 * Windows file handlers. */
export function TorrentsFoldersSection() {
  const { options, save, error } = useSaveTorrentOptions()
  return (
    <Section title={text.torrentsFolders}>
      <Card className="flex flex-col gap-4 p-4">
        <RootGroup options={options} save={save} />
        <UnfinishedGroup options={options} save={save} />
        <FolderGroup options={options} save={save} />
        <OpenWithGroup options={options} save={save} />
        {error && <StatusMessage tone="danger" {...error} />}
      </Card>
    </Section>
  )
}

interface TorrentsAdvancedSectionProps {
  openGroups: ReadonlySet<TorrentAdvancedGroup>
  onToggleGroup: (group: TorrentAdvancedGroup) => void
}

/**
 * Settings → Torrents → Advanced: collapsed-by-default disclosure sub-groups for Health Colors, Connection, and
 * SOCKS5 Proxy so everyday torrent options stay scannable while Search Settings can jump straight into any sub-group.
 */
export function TorrentsAdvancedSection({ openGroups, onToggleGroup }: TorrentsAdvancedSectionProps) {
  const { options, save, error } = useSaveTorrentOptions()
  const [wrong, setWrong] = useState<Extract<WrongField, "port" | "peers"> | null>(null)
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

  const health = options?.health
  const healthSummary = health
    ? `${slowBelowField(health.slowBelow)} ${text.kilobytesPerSecond} · ${text.slowForChoice(health.slowForSeconds)}`
    : ""
  const connectionSummary = options ? text.portSummary(options.port) : ""
  const proxySummary = options?.proxy ? proxyAddress(options.proxy.host, options.proxy.port) : text.proxyOff

  return (
    <Section title={text.torrentsAdvanced}>
      <div className="flex flex-col gap-3">
        <p className="text-xs text-fg-muted">{text.torrentsAdvancedHint}</p>
        <AdvancedDisclosure
          title={text.healthColors}
          summary={healthSummary}
          open={openGroups.has("health")}
          onToggle={() => onToggleGroup("health")}
        >
          <HealthGroup options={options} save={save} bare />
        </AdvancedDisclosure>
        <AdvancedDisclosure
          title={text.connection}
          summary={connectionSummary}
          open={openGroups.has("connection")}
          onToggle={() => onToggleGroup("connection")}
        >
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
        </AdvancedDisclosure>
        <AdvancedDisclosure
          title={text.socks5Proxy}
          summary={proxySummary}
          open={openGroups.has("proxy")}
          onToggle={() => onToggleGroup("proxy")}
        >
          <ProxyGroup options={options} save={save} bare />
        </AdvancedDisclosure>
        {error && <StatusMessage tone="danger" {...error} />}
      </div>
    </Section>
  )
}

function AdvancedDisclosure({
  title,
  summary,
  open,
  onToggle,
  children,
}: {
  title: string
  summary: string
  open: boolean
  onToggle: () => void
  children: ReactNode
}) {
  return (
    <Card className="overflow-hidden">
      <button
        type="button"
        aria-expanded={open}
        onClick={onToggle}
        className="flex w-full items-center gap-2 px-4 py-3 text-left transition-colors hover:bg-input focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent"
      >
        {open ? (
          <ChevronDown size={16} className="shrink-0 text-fg-muted" aria-hidden />
        ) : (
          <ChevronRight size={16} className="shrink-0 text-fg-muted" aria-hidden />
        )}
        <span className="font-medium">{title}</span>
        {summary && <span className="ml-auto truncate text-xs text-fg-muted tabular-nums">{summary}</span>}
      </button>
      {open && <div className="flex flex-col gap-3 border-t border-line p-4">{children}</div>}
    </Card>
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

/** Health Colors: the speed below which a downloading torrent is slow (amber) once it lasts as long as For at Least
 * says, and red once it has no peers for as long (`TorrentHealthSettings`). The speed is saved when its field is left
 * or Enter is pressed; one that isn't a number above 0 says so. */
function HealthGroup({
  options,
  save,
  bare = false,
}: {
  options: TorrentOptions | undefined
  save: SaveOptions
  bare?: boolean
}) {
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
  const body = (
    <>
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
    </>
  )
  return bare ? body : <Group title={text.healthColors}>{body}</Group>
}

/** A part of the section under a heading of its own, past a hairline. */
function Group({ title, first = false, children }: { title: string; first?: boolean; children: ReactNode }) {
  return (
    <div className={first ? "flex flex-col gap-3" : "flex flex-col gap-3 border-t border-line pt-4"}>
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
function ProxyGroup({
  options,
  save,
  bare = false,
}: {
  options: TorrentOptions | undefined
  save: SaveOptions
  bare?: boolean
}) {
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

  const body = (
    <>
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
    </>
  )
  return bare ? body : <Group title={text.proxy}>{body}</Group>
}

/**
 * Torrent Folder (TSUN-083): the torrents' root folder, shown as its path (the download folder's while it follows it),
 * with Choose Folder… and Use Download Folder, saved at once for the torrents started from then on.
 */
function RootGroup({ options, save }: { options: TorrentOptions | undefined; save: SaveOptions }) {
  const root = options?.root ?? { kind: "notChosen" }
  const shown = root.kind === "folder" ? root.path : (options?.downloadFolder ?? "")
  const status =
    root.kind === "notChosen" ? text.torrentRootNotChosen : root.kind === "downloadFolder" ? text.torrentRootFollows : null

  async function chooseFolder() {
    const chosen = await pickFolder(text.torrentRootTitle)
    if (chosen) await save({ root: { kind: "folder", path: chosen } })
  }

  return (
    <Group title={text.torrentRoot} first>
      <Field label={text.unfinishedFolder} hint={status ? `${status} ${text.torrentRootHint}` : text.torrentRootHint}>
        <div className="flex gap-2">
          <TextInput readOnly className="flex-1" value={shown} data-tooltip={shown} />
          <Button tabIndex={-1} disabled={!options} onClick={() => void chooseFolder()}>
            {text.chooseFolder}
          </Button>
          {root.kind !== "downloadFolder" && (
            <Button
              variant="ghost"
              tabIndex={-1}
              disabled={!options}
              onClick={() => void save({ root: { kind: "downloadFolder" } })}
            >
              {text.useDownloadFolder}
            </Button>
          )}
        </div>
      </Field>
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
          <Button tabIndex={-1} disabled={!options || !settings.on} onClick={() => void chooseFolder()}>
            {text.chooseFolder}
          </Button>
          {settings.folder && (
            <Button
              variant="ghost"
              tabIndex={-1}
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
          <Button tabIndex={-1} disabled={!options} onClick={() => void chooseFolder()}>
            {text.chooseFolder}
          </Button>
          {settings.folder && (
            <Button variant="ghost" tabIndex={-1} onClick={() => void save({ folder: { ...settings, folder: null } })}>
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
  const { isDev } = useIdentity()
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
                disabled={!options || isDev}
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
      <p className="text-xs text-fg-muted">{isDev ? text.openWithDevHint : text.openWithHint}</p>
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
