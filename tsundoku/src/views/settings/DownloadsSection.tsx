import { useRef, useState } from "react"
import { useQueryClient } from "@tanstack/react-query"
import { pickFolder, queryKeys, setDefaultPreset } from "../../api"
import type { CookieSource } from "../../bindings/CookieSource"
import type { CookiesBrowser } from "../../bindings/CookiesBrowser"
import type { SitePace } from "../../bindings/SitePace"
import type { SitePacing } from "../../bindings/SitePacing"
import { AtOnceSelect } from "../../components/AtOnceSelect"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { CookieSourceSelect } from "../../components/CookieSourceSelect"
import { Checkbox, Field, SelectInput, TextInput } from "../../components/Field"
import { HelpMenu } from "../../components/HelpMenu"
import { IconButton } from "../../components/IconButton"
import { LongPathsSettingsCard } from "../../components/LongPathsControl"
import { DEFAULT_POST_FILE_NAME, PostNameInput } from "../../components/PostNameInput"
import { Section } from "../../components/Section"
import { SpeedLimitField } from "../../components/SpeedLimitInput"
import { StatusMessage } from "../../components/StatusMessage"
import { TagInput } from "../../components/TagInput"
import { normalizeBannedTags } from "../../pixivBannedTags"
import { Trash2 } from "lucide-react"
import {
  COMMON_COOKIE_SITES,
  DEFAULT_CONTAINER_STORE_ID,
  normalizeSiteCookieKey,
} from "../../cookieSources"
import { describePresetError, type ErrorDescription } from "../../errors"
import {
  refreshDestinations,
  useBrowserCookieSources,
  useDefaultDownloadFolder,
  usePresets,
  useSaveDownloadOptions,
  useStorePresets,
} from "../../queries"
import { AT_ONCE_CHOICES, NO_LIMIT } from "../../speedLimits"
import { strings } from "../../strings"
import { useOpenDownloadFolder } from "../../useOpenDownloadFolder"
import { PreferredHosts } from "./PreferredHosts"

const text = strings.settings

/** The longest pause between a post's files, in seconds (`PauseRange::LONGEST` in the core). */
const LONGEST_PAUSE = 600

const BROWSERS: readonly CookiesBrowser[] = [
  "automatic",
  "firefox",
  "zen",
  "libreWolf",
  "floorp",
  "waterfox",
  "chrome",
  "edge",
  "brave",
  "opera",
  "vivaldi",
  "chromium",
  "dia",
]

/** Browsers that keep Firefox's cookie database, which can be read while they run. */
const FIREFOX_FAMILY: readonly CookiesBrowser[] = ["automatic", "firefox", "zen", "libreWolf", "floorp", "waterfox"]

/** Settings → Downloads: the download folder, how many at once, the speed limit, the default preset. */
export function DownloadsSection() {
  const queryClient = useQueryClient()
  const { options, save, error } = useSaveDownloadOptions()
  const { data: defaultFolder } = useDefaultDownloadFolder()
  const { data: presets } = usePresets()
  const storePresets = useStorePresets()
  const [presetError, setPresetError] = useState<ErrorDescription | null>(null)
  const openFolder = useOpenDownloadFolder()
  const folder = options?.folder ?? null
  // As the core resolves it: a portable copy's folder beside it is saved without the copy's own folder.
  const shownFolder = presets?.defaultFolder ?? folder ?? defaultFolder ?? ""

  async function saveFolder(chosen: string | null) {
    if (!(await save({ folder: chosen }))) return
    // Presets without a folder of their own, rules and the preview card show the download folder.
    refreshDestinations(queryClient)
    await queryClient.invalidateQueries({ queryKey: queryKeys.presets })
  }

  async function chooseFolder() {
    const chosen = await pickFolder(text.folderTitle)
    if (chosen) await saveFolder(chosen)
  }

  async function chooseDefaultPreset(id: string) {
    setPresetError(null)
    try {
      storePresets(await setDefaultPreset(id))
    } catch (caught) {
      setPresetError(describePresetError(caught))
    }
  }

  return (
    <Section title={text.downloads}>
      <Card className="flex flex-col gap-4 p-4">
        <Field
          label={text.folder}
          hint={folder || !defaultFolder ? text.folderHint : `${text.folderHint} ${text.defaultFolder(defaultFolder)}`}
        >
          <div className="flex gap-2">
            <TextInput readOnly className="flex-1" value={shownFolder} data-tooltip={shownFolder} />
            <Button tabIndex={-1} disabled={!options} onClick={() => void chooseFolder()}>
              {text.chooseFolder}
            </Button>
            <Button tabIndex={-1} onClick={() => void openFolder.open()}>
              {text.openDownloadFolder}
            </Button>
            {folder && (
              <Button variant="ghost" tabIndex={-1} onClick={() => void saveFolder(null)}>
                {text.useDefaultFolder}
              </Button>
            )}
          </div>
        </Field>
        {openFolder.error !== null && (
          <StatusMessage tone="danger" message={text.downloadFolderOpenFailed} detail={openFolder.error} />
        )}
        <div id="settings-clean-up-empty-folders" className="flex scroll-mt-4 flex-col gap-1">
          <Checkbox
            label={text.cleanUpEmptyFolders}
            checked={options?.cleanUpEmptyFolders ?? false}
            disabled={!options}
            onChange={(cleanUpEmptyFolders) => void save({ cleanUpEmptyFolders })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.cleanUpEmptyFoldersHint}</p>
        </div>
        <div className="grid grid-cols-[minmax(0,12rem)_minmax(0,12rem)_minmax(0,1fr)] gap-4">
          <Field label={text.atOnce} hint={text.atOnceHint} htmlFor="settings-at-once">
            <AtOnceSelect
              id="settings-at-once"
              value={options?.atOnce ?? 2}
              disabled={!options}
              onChange={(atOnce) => void save({ atOnce })}
            />
          </Field>
          <Field label={text.perSite} hint={text.perSiteHint} htmlFor="settings-site-at-once">
            <AtOnceSelect
              id="settings-site-at-once"
              value={options?.siteAtOnce ?? NO_LIMIT}
              disabled={!options}
              onChange={(siteAtOnce) => void save({ siteAtOnce })}
            />
          </Field>
          <Field label={text.defaultPreset} hint={text.defaultPresetHint} htmlFor="settings-default-preset">
            <SelectInput
              id="settings-default-preset"
              value={presets?.defaultId ?? ""}
              disabled={!presets}
              onChange={(event) => void chooseDefaultPreset(event.target.value)}
            >
              {presets?.presets.map((preset) => (
                <option key={preset.id} value={preset.id}>
                  {preset.name}
                </option>
              ))}
            </SelectInput>
          </Field>
        </div>
        <SpeedLimitField
          id="settings-rate-limit"
          label={text.rateLimit}
          hint={text.rateLimitHint}
          plainUnit="B"
          saved={options?.rateLimit ?? ""}
          disabled={!options}
          onSave={(rateLimit) => save({ rateLimit })}
        />
        <PreferredHosts
          domains={options?.preferredMirrorHosts ?? []}
          disabled={!options}
          onChange={(preferredMirrorHosts) => void save({ preferredMirrorHosts })}
        />
        {error && <StatusMessage tone="danger" {...error} />}
        {presetError && <StatusMessage tone="danger" {...presetError} />}
      </Card>
    </Section>
  )
}

/** Settings → Posts of Images: how the files of a post are named, with a live example under the field. */
export function PostsSection() {
  const { options, save, error } = useSaveDownloadOptions()
  // The name is saved when the field is left or Enter is pressed, not at every key.
  const [name, setName] = useState<string | null>(null)
  const [saved, setSaved] = useState(false)
  const [savingBanned, setSavingBanned] = useState<string[] | null>(null)
  const latestBannedSave = useRef(0)
  const [bannedSaved, setBannedSaved] = useState(false)
  const shownName = name ?? options?.postFileName ?? ""
  const listedBanned = options?.pixivBannedTags ?? []
  const bannedTags = savingBanned ?? listedBanned

  async function saveBannedTags(next: string[]) {
    if (!options) return
    const normalized = normalizeBannedTags(next)
    const number = ++latestBannedSave.current
    setSavingBanned(normalized)
    setBannedSaved(false)
    const worked = await save({ pixivBannedTags: normalized })
    if (number !== latestBannedSave.current) return
    setSavingBanned(null)
    setBannedSaved(worked)
  }

  async function saveName(changed: string | null) {
    if (changed === null) return
    if (await save({ postFileName: changed })) {
      setName(null)
      setSaved(true)
    }
  }

  function edit(changed: string) {
    setSaved(false)
    setName(changed)
  }

  return (
    <Section title={text.posts}>
      <Card className="flex flex-col gap-3 p-4">
        <Field
          label={text.postFileName}
          hint={text.postFileNameHint}
          error={error?.message}
          htmlFor="settings-post-file-name"
        >
          <PostNameInput
            id="settings-post-file-name"
            value={shownName}
            onChange={edit}
            emptyName={DEFAULT_POST_FILE_NAME}
            disabled={!options}
            onBlur={() => void saveName(name)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void saveName(name)
            }}
            besideField={
              shownName.trim() !== DEFAULT_POST_FILE_NAME && (
                <Button
                  variant="ghost"
                  tabIndex={-1}
                  disabled={!options}
                  // Keeps the field from saving what's in it first, as leaving it would.
                  onMouseDown={(event) => event.preventDefault()}
                  onClick={() => void saveName(DEFAULT_POST_FILE_NAME)}
                >
                  {text.useDefaultName}
                </Button>
              )
            }
            besideExample={saved && <StatusMessage tone="success" message={text.saved} />}
          />
        </Field>
        <div id="settings-pixiv-banned-tags" className="flex scroll-mt-4 flex-col gap-2 border-t border-line pt-3">
          <Field
            label={text.pixivBannedTags}
            hint={text.pixivBannedTagsHint}
            htmlFor="settings-pixiv-banned-tags-input"
          >
            <TagInput
              id="settings-pixiv-banned-tags-input"
              values={bannedTags}
              placeholder={text.pixivBannedTagsPlaceholder}
              removeLabel={text.removePixivBannedTag}
              splitOnComma
              disabled={!options}
              onChange={(next) => void saveBannedTags(next)}
            />
          </Field>
          {bannedSaved && <StatusMessage tone="success" message={text.pixivBannedTagsSaved(listedBanned.length)} />}
        </div>
        <LongPathsSettingsCard />
      </Card>
    </Section>
  )
}

/** The sites Settings → Pacing paces, in the order shown. */
const PACED_SITES: readonly (keyof SitePacing)[] = ["instagram", "x", "pixiv", "tumblr", "fanbox"]

/** As the core has it before Settings is read (`SitePacing::default`). */
const DEFAULT_PACING: SitePacing = {
  instagram: { atOnce: 1, pause: { min: 3, max: 5 } },
  x: { atOnce: 1, pause: { min: 0, max: 2 } },
  pixiv: { atOnce: 3, pause: { min: 1, max: 2 } },
  tumblr: { atOnce: 1, pause: { min: 0, max: 2 } },
  fanbox: { atOnce: 1, pause: { min: 1, max: 2 } },
}

/** Settings → Pacing: a line for each site that blocks accounts reading too fast, "X from [0] to [2] seconds, [1] at
 * once", then Instagram's hourly limit. What each does is in its (?), How Pacing Works. */
export function PacingSection() {
  const { options, save, error } = useSaveDownloadOptions()
  const pacing = options?.pacing ?? DEFAULT_PACING
  const help = text.pacingHelp

  // The hourly limit is saved when the field is left or Enter is pressed, not at every key; empty for none.
  const [hourlyLimit, setHourlyLimit] = useState<string | null>(null)
  const savedLimit = options?.hourlyFileLimit ?? null
  const shownLimit = hourlyLimit ?? (savedLimit === null ? "" : String(savedLimit))

  async function saveHourlyLimit() {
    if (hourlyLimit === null) return
    const number = Number.parseInt(hourlyLimit, 10)
    const changed = Number.isNaN(number) || number <= 0 ? null : number
    if (await save({ hourlyFileLimit: changed })) setHourlyLimit(null)
  }

  return (
    <Section
      title={text.pacing}
      actions={
        <HelpMenu
          label={help.label}
          topics={[
            { title: help.pause, paragraphs: help.pauseParagraphs(LONGEST_PAUSE) },
            { title: help.atOnce, paragraphs: help.atOnceParagraphs },
            { title: text.hourlyLimit, paragraphs: help.hourlyLimitParagraphs },
          ]}
        />
      }
    >
      <Card className="flex flex-col gap-3 p-4">
        <p className="text-fg-secondary">{text.pacingIntro}</p>
        <div className="grid w-fit grid-cols-[repeat(8,auto)] items-center gap-x-2 gap-y-2 text-fg-secondary">
          {PACED_SITES.map((site) => (
            <PaceLine
              key={site}
              id={`settings-pace-${site}`}
              site={text.pacedSites[site]}
              saved={pacing[site]}
              disabled={!options}
              onSave={(pace) => save({ pacing: { ...pacing, [site]: pace } })}
            />
          ))}
        </div>
        <div className="flex items-center gap-2 border-t border-line pt-3 text-fg-secondary">
          <label htmlFor="settings-hourly-limit">{text.hourlyLimitLine.before}</label>
          <TextInput
            id="settings-hourly-limit"
            inputMode="numeric"
            className="w-24 text-right tabular-nums"
            placeholder={text.hourlyLimitPlaceholder}
            value={shownLimit}
            disabled={!options}
            onChange={(event) => setHourlyLimit(event.target.value)}
            onBlur={() => void saveHourlyLimit()}
            onKeyDown={(event) => {
              if (event.key === "Enter") void saveHourlyLimit()
            }}
          />
          <span>{text.hourlyLimitLine.after}</span>
        </div>
        {error && <StatusMessage tone="danger" {...error} />}
      </Card>
    </Section>
  )
}

/**
 * One site's line, as the cells of `PacingSection`'s grid: "X from [0] to [2] seconds, [1] at once". The pause is
 * saved when a field is left or Enter is pressed, one end left empty taking the other's value (both empty: no pause),
 * and the other end following the one typed in when they cross; how many at once as soon as it's picked.
 */
function PaceLine({
  id,
  site,
  saved,
  disabled,
  onSave,
}: {
  id: string
  site: string
  saved: SitePace
  disabled: boolean
  onSave: (pace: SitePace) => Promise<boolean>
}) {
  // `edited` is the end typed in last, which the other follows when they cross: "from 5" with "to 2" makes 5 to 5.
  const [draft, setDraft] = useState<{ min: string; max: string; edited: "min" | "max" } | null>(null)
  const shown = draft ?? { min: String(saved.pause.min), max: String(saved.pause.max) }
  const line = text.pacingLine

  async function commit() {
    if (draft === null) return
    const read = (value: string) => {
      const number = Number.parseInt(value, 10)
      return Number.isNaN(number) ? null : Math.max(0, number)
    }
    const min = read(draft.min) ?? read(draft.max) ?? 0
    const max = read(draft.max) ?? min
    const pause = min <= max ? { min, max } : draft.edited === "min" ? { min, max: min } : { min: max, max }
    if (await onSave({ ...saved, pause })) setDraft(null)
  }

  const input = (end: "min" | "max", label: string) => (
    <TextInput
      id={`${id}-${end}`}
      aria-label={label}
      inputMode="numeric"
      className="w-16 text-right tabular-nums"
      placeholder="0"
      value={shown[end]}
      disabled={disabled}
      onChange={(event) => setDraft({ ...shown, [end]: event.target.value, edited: end })}
      onBlur={() => void commit()}
      onKeyDown={(event) => {
        if (event.key === "Enter") void commit()
      }}
    />
  )

  return (
    <>
      <label htmlFor={`${id}-min`} className="pr-1 font-medium text-fg">
        {site}
      </label>
      <span>{line.from}</span>
      {input("min", text.pauseFrom(site))}
      <span>{line.to}</span>
      {input("max", text.pauseTo(site))}
      <span>{line.seconds}</span>
      <SelectInput
        id={`${id}-at-once`}
        aria-label={text.siteAtOnce(site)}
        className="w-20"
        value={saved.atOnce}
        disabled={disabled}
        onChange={(event) => void onSave({ ...saved, atOnce: Number(event.target.value) })}
      >
        {AT_ONCE_CHOICES.map((count) => (
          <option key={count} value={count}>
            {count}
          </option>
        ))}
      </SelectInput>
      <span>{line.atOnce}</span>
    </>
  )
}

/** Settings → Cookies: where cookies are read from, for links that need a signed-in account. */
export function CookiesSection() {
  const { options, save, error } = useSaveDownloadOptions()
  const { data: cookieSources = [] } = useBrowserCookieSources()
  const browser = options?.cookiesBrowser ?? null
  const siteCookieSources = options?.siteCookieSources ?? {}
  const entries = Object.entries(siteCookieSources).sort(([a], [b]) => a.localeCompare(b))
  const defaultNewSource =
    cookieSources.find((candidate) => candidate.source.container !== DEFAULT_CONTAINER_STORE_ID)?.source ??
    cookieSources[0]?.source ??
    null

  const [siteInput, setSiteInput] = useState("")
  const [chosenNewSource, setChosenNewSource] = useState<CookieSource | null>(null)
  const [siteError, setSiteError] = useState<string | null>(null)
  const newCookieSource = chosenNewSource ?? defaultNewSource

  async function addSiteRule() {
    const key = normalizeSiteCookieKey(siteInput)
    if (!key) {
      setSiteError(strings.cookieSources.invalidSite)
      return
    }
    if (key in siteCookieSources) {
      setSiteError(strings.cookieSources.alreadyAdded)
      return
    }
    if (!newCookieSource) return
    setSiteError(null)
    const ok = await save({ siteCookieSources: { ...siteCookieSources, [key]: newCookieSource } })
    if (ok) setSiteInput("")
  }

  function updateSiteRule(site: string, source: CookieSource | null) {
    if (!source) return
    void save({ siteCookieSources: { ...siteCookieSources, [site]: source } })
  }

  function removeSiteRule(site: string) {
    const next = { ...siteCookieSources }
    delete next[site]
    void save({ siteCookieSources: next })
  }

  return (
    <Section title={text.cookies}>
      <Card className="flex flex-col gap-3 p-4">
        <div className="flex flex-col gap-1.5">
          <div className="flex items-center gap-2">
            <label htmlFor="settings-cookies-browser" className="font-medium">
              {text.cookiesBrowser}
            </label>
            <SelectInput
              id="settings-cookies-browser"
              className="w-48"
              value={browser ?? ""}
              disabled={!options}
              onChange={(event) => void save({ cookiesBrowser: (event.target.value || null) as CookiesBrowser | null })}
            >
              <option value="">{text.cookiesNone}</option>
              {BROWSERS.map((option) => (
                <option key={option} value={option}>
                  {text.browsers[option]}
                </option>
              ))}
            </SelectInput>
          </div>
          <p className="text-xs text-fg-muted">{text.cookiesHint}</p>
        </div>
        {(cookieSources.length > 0 || entries.length > 0) && (
          <div className="flex flex-col gap-2 border-t border-line pt-3">
            <p className="font-medium">{strings.cookieSources.perSiteHeading}</p>
            <p className="text-xs text-fg-muted">{strings.cookieSources.perSiteHint}</p>
            {entries.length > 0 && (
              <div className="flex flex-col gap-1.5">
                {entries.map(([site, source]) => (
                  <div key={site} className="flex items-center gap-2">
                    <span className="min-w-36 truncate font-mono text-xs text-fg">{site}</span>
                    <CookieSourceSelect
                      aria-label={`${strings.cookieSources.label}: ${site}`}
                      className="w-64"
                      value={source ?? null}
                      cookieSources={cookieSources}
                      includeDefaultOption={false}
                      disabled={!options}
                      onChange={(next) => updateSiteRule(site, next)}
                    />
                    <IconButton
                      label={strings.cookieSources.removeSite}
                      icon={Trash2}
                      disabled={!options}
                      onClick={() => removeSiteRule(site)}
                    />
                  </div>
                ))}
              </div>
            )}
            <div className="flex flex-wrap items-center gap-2">
              <TextInput
                aria-label={strings.cookieSources.sitePlaceholder}
                list="cookie-source-common-sites"
                placeholder={strings.cookieSources.sitePlaceholder}
                className="w-60 font-mono"
                value={siteInput}
                disabled={!options}
                onChange={(event) => {
                  setSiteInput(event.target.value)
                  if (siteError) setSiteError(null)
                }}
                onKeyDown={(event) => {
                  if (event.key === "Enter") {
                    event.preventDefault()
                    void addSiteRule()
                  }
                }}
              />
              <datalist id="cookie-source-common-sites">
                {COMMON_COOKIE_SITES.map((site) => (
                  <option key={site} value={site} />
                ))}
              </datalist>
              <CookieSourceSelect
                aria-label={strings.cookieSources.label}
                className="w-60"
                value={newCookieSource}
                cookieSources={cookieSources}
                includeDefaultOption={false}
                disabled={!options || cookieSources.length === 0}
                onChange={(next) => setChosenNewSource(next)}
              />
              <Button
                variant="secondary"
                disabled={!options || cookieSources.length === 0 || !siteInput.trim() || !newCookieSource}
                onClick={() => void addSiteRule()}
              >
                {strings.cookieSources.addSite}
              </Button>
            </div>
            {siteError && (
              <p role="alert" className="text-xs text-danger">
                {siteError}
              </p>
            )}
          </div>
        )}
        {browser !== null && !FIREFOX_FAMILY.includes(browser) && (
          <StatusMessage tone="warning" message={text.chromiumWarning(text.browsers[browser])} />
        )}
        {error && <StatusMessage tone="danger" {...error} />}
      </Card>
    </Section>
  )
}
