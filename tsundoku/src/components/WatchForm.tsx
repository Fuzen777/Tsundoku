import { useState, type ReactNode } from "react"
import { addWatchedSource, confirmWithUser } from "../api"
import type { CookieAttribution } from "../bindings/CookieAttribution"
import type { CookieSource } from "../bindings/CookieSource"
import type { FirstItems } from "../bindings/FirstItems"
import type { ItemKey } from "../bindings/ItemKey"
import type { ListedItem } from "../bindings/ListedItem"
import type { Listing } from "../bindings/Listing"
import { normalizeCookieSource } from "../cookieSources"
import { describeWatchedError, type ErrorDescription } from "../errors"
import { isKnown, isLocked, nounOf, takesPreset } from "../listingPicker"
import { hasPixivBannedTag } from "../pixivBannedTags"
import { useBrowserCookieSources, useDownloadOptions, usePresets, useRulePresets } from "../queries"
import { strings } from "../strings"
import { orderedSampleVideos } from "../watchedSources"
import { Button } from "./Button"
import { CookieSourceSelect } from "./CookieSourceSelect"
import { Field, SelectInput, TextInput } from "./Field"
import { StatusMessage } from "./StatusMessage"
import { WatchedFolderField } from "./WatchedFolderField"

const text = strings.watched

/** How many of a source's latest items Latest downloads, to start with: as many as a first read lists. */
const LATEST_TO_START = 50

type FirstChoice = FirstItems["kind"]

export interface WatchedResult {
  id: number
  url: string
  cookieSource: CookieSource | null
  folder: string | null
  presetId: string | null
  queued: readonly ItemKey[]
}

interface WatchFormProps {
  /** The listing, with every item the picker lists. */
  listing: Listing
  /** The items ticked in the picker, among those it shows: what Selected downloads. */
  selected: readonly ListedItem[]
  cookieSource?: CookieSource | null
  resolvedCookies?: CookieAttribution | null
  onCancel: () => void
  /** It's watched now: the card closes, and the app chooses the next tab. */
  onWatched: () => void
  /** Watched while keeping the picker open: returns the newly created source details and queued item keys. */
  onWatchedKeepPicking: (result: WatchedResult) => void
}

/**
 * Watch, under the picker's list: what Tsundoku downloads of it now (nothing, the latest N, the items ticked or
 * everything listed, asked each time), Save In, which beats every rule, and Videos Start As for a channel or a
 * playlist, which both apply to what's downloaded now as to what's picked later.
 */
export function WatchForm({
  listing,
  selected,
  cookieSource = null,
  resolvedCookies = null,
  onCancel,
  onWatched,
  onWatchedKeepPicking,
}: WatchFormProps) {
  const { data: presets } = usePresets()
  const { data: downloadOptions } = useDownloadOptions()
  const { data: cookieSources = [] } = useBrowserCookieSources()
  const rulePresets = useRulePresets(selected.map((item) => item.video))
  const [first, setFirst] = useState<FirstChoice>("fromNow")
  const [latest, setLatest] = useState(String(LATEST_TO_START))
  const [customName, setCustomName] = useState("")
  const [folder, setFolder] = useState("")
  const [presetId, setPresetId] = useState("")
  const [selectedCookieSource, setSelectedCookieSource] = useState<CookieSource | null>(cookieSource)
  const [saving, setSaving] = useState<"watch" | "keep" | null>(null)
  const isSaving = saving !== null
  const [error, setError] = useState<ErrorDescription | null>(null)
  const kind = nounOf(listing)
  const noun = text.firstNouns[kind]
  const bannedTags = downloadOptions?.pixivBannedTags ?? []
  const unknownCount = listing.items.filter(
    (item) => !isKnown(item) && !isLocked(item) && !hasPixivBannedTag(item.video, bannedTags),
  ).length
  const latestCount = Math.max(0, Number.parseInt(latest, 10) || 0)
  const takesPresets = listing.kind !== "account"
  const nothingToDownload = (first === "picked" && selected.length === 0) || (first === "all" && unknownCount === 0)

  /** The name of the preset a ticked video starts with, as the core picks it: Videos Start As, else a rule's, else
   * the default. */
  function startsWith(item: ListedItem, index: number): string | null {
    if (!presets || !takesPreset(item)) return null
    const existing = (id: string | null | undefined) => presets.presets.find((preset) => preset.id === id)
    const preset = existing(presetId) ?? existing(rulePresets[index]?.presetId) ?? existing(presets.defaultId)
    return preset?.name ?? null
  }

  /** What's downloaded now, once the person agreed to replace what a ticked item's download replaces; null if not. */
  async function firstItems(): Promise<FirstItems | null> {
    switch (first) {
      case "picked": {
        // As Download Selected asks before a file made with the same preset is replaced.
        const replacing = selected.filter(
          (item, index) => item.lastDownload !== null && item.lastDownload.preset === startsWith(item, index),
        ).length
        if (
          replacing > 0 &&
          !(await confirmWithUser({
            title: strings.pending.overwriteTitle,
            message: strings.pending.overwriteMessage(replacing),
            confirmLabel: strings.pending.overwriteConfirm,
            cancelLabel: strings.dialogs.cancel,
          }))
        ) {
          return null
        }
        return { kind: "picked", items: selected.map(({ video }) => ({ site: video.site, videoId: video.videoId })) }
      }
      case "latest":
        return { kind: "latest", count: latestCount }
      case "fromNow":
      case "all":
        return { kind: first }
    }
  }

  async function watch(keepPicking: boolean) {
    const downloaded = await firstItems()
    if (!downloaded) return
    const trimmedFolder = folder.trim() || null
    const chosenPreset = presetId || null
    setSaving(keepPicking ? "keep" : "watch")
    setError(null)
    try {
      const added = await addWatchedSource({
        url: listing.url,
        kind: listing.kind,
        name: listing.title,
        customName: customName.trim() || null,
        siteName: listing.siteName,
        thumbnailUrl: listing.thumbnailUrl,
        items: listing.items.map(({ video, approximateDate }) => ({
          video,
          approximateDate,
        })),
        first: downloaded,
        folder: trimmedFolder,
        presetId: chosenPreset,
        cookieSource: normalizeCookieSource(selectedCookieSource),
        resolvedCookies: resolvedCookies ?? null,
      })
      if (keepPicking) {
        onWatchedKeepPicking({
          id: added.id,
          url: listing.url,
          cookieSource: normalizeCookieSource(selectedCookieSource),
          folder: trimmedFolder,
          presetId: chosenPreset,
          queued: added.queued,
        })
      } else {
        onWatched()
      }
    } catch (caught) {
      setError(describeWatchedError(caught))
      setSaving(null)
    }
  }

  const choice = (value: FirstChoice, label: ReactNode, disabled = false) => (
    <label className={`flex items-center gap-2 ${disabled ? "text-fg-muted" : ""}`}>
      <input
        type="radio"
        name="watch-first-items"
        className="size-4 accent-accent"
        checked={first === value}
        disabled={isSaving || disabled}
        onChange={() => setFirst(value)}
      />
      {label}
    </label>
  )

  return (
    <div className="flex flex-col gap-3 border-t border-line pt-3">
      <p className="font-medium">{text.watchTitle}</p>
      <fieldset className="flex flex-col gap-1.5">
        <legend className="mb-1.5 text-xs font-medium text-fg-secondary">{text.firstItems}</legend>
        {choice("fromNow", text.fromNow)}
        {choice(
          "latest",
          <span className="flex items-center gap-2">
            {text.latest}
            <TextInput
              aria-label={text.latest}
              inputMode="numeric"
              className="w-16 text-right tabular-nums"
              value={latest}
              disabled={isSaving}
              onFocus={() => setFirst("latest")}
              onChange={(event) => setLatest(event.target.value)}
            />
            {text.latestItems(noun)}
          </span>,
        )}
        {first === "latest" && latestCount > listing.items.length && (
          <p className="ml-6 text-xs text-fg-secondary">
            {text.latestPastListed(listing.items.length, strings.picker.nouns[kind][1])}
          </p>
        )}
        {choice("picked", text.picked(selected.length, noun), selected.length === 0)}
        {choice("all", text.all(unknownCount), unknownCount === 0)}
        <p className="mt-0.5 text-xs text-fg-secondary">{text.firstItemsHint}</p>
      </fieldset>
      <Field label={text.name} hint={text.nameHint} htmlFor="watch-name">
        <TextInput
          id="watch-name"
          placeholder={listing.title}
          value={customName}
          disabled={isSaving}
          onChange={(event) => setCustomName(event.target.value)}
        />
      </Field>
      <WatchedFolderField
        id="watch-folder"
        siteName={listing.siteName}
        sourceId={null}
        sampleVideos={orderedSampleVideos(listing.items)}
        value={folder}
        presetId={takesPresets ? chosenPresetOrNull(presetId) : null}
        disabled={isSaving}
        onChange={setFolder}
      />
      {takesPresets && (
        <Field label={text.videosStartAs} htmlFor="watch-preset">
          <SelectInput
            id="watch-preset"
            value={presetId}
            disabled={isSaving || !presets}
            onChange={(event) => setPresetId(event.target.value)}
          >
            <option value="">{text.rulesPreset}</option>
            {presets?.presets.map((preset) => (
              <option key={preset.id} value={preset.id}>
                {preset.name}
              </option>
            ))}
          </SelectInput>
        </Field>
      )}
      {(cookieSources.length > 0 || selectedCookieSource !== null) && (
        <Field label={strings.cookieSources.label} htmlFor="watch-cookie-source">
          <CookieSourceSelect
            id="watch-cookie-source"
            value={selectedCookieSource}
            cookieSources={cookieSources}
            disabled={isSaving}
            onChange={setSelectedCookieSource}
          />
        </Field>
      )}
      {error && <StatusMessage tone="danger" {...error} />}
      <div className="flex justify-end gap-2">
        <Button variant="ghost" disabled={isSaving} onClick={onCancel}>
          {text.cancel}
        </Button>
        <Button
          variant="secondary"
          loading={saving === "keep"}
          disabled={nothingToDownload || saving === "watch"}
          onClick={() => void watch(true)}
        >
          {text.watchAndKeepPicking}
        </Button>
        <Button
          variant="primary"
          loading={saving === "watch"}
          disabled={nothingToDownload || saving === "keep"}
          onClick={() => void watch(false)}
        >
          {text.watch}
        </Button>
      </div>
    </div>
  )
}

function chosenPresetOrNull(value: string): string | null {
  return value || null
}
