import { useState } from "react"
import { FolderSearch, KeyRound, Loader2, SlidersHorizontal, X } from "lucide-react"
import { addPostToQueue, addToQueue, confirmWithUser, fetchVideoFormats, inspectRemoteZip } from "../api"
import type { CookieSource } from "../bindings/CookieSource"
import type { QualitySelection } from "../bindings/QualitySelection"
import type { RemoteZipFallback } from "../bindings/RemoteZipFallback"
import type { VideoFormats } from "../bindings/VideoFormats"
import type { VideoInfo } from "../bindings/VideoInfo"
import type { VideoPreview } from "../bindings/VideoPreview"
import {
  describeDownloadError,
  describePreviewError,
  fixFor,
  mayHoldPageFiles,
  needsPassword,
  type ErrorDescription,
} from "../errors"
import { formatCalendarDate, formatContents, formatDuration, joinDetails } from "../format"
import { defaultPick, listsPostFiles, postLeftOutMessage, withPicked } from "../postFiles"
import { packageMap } from "../packages"
import {
  useBrowserCookieSources,
  useDownloadDestination,
  useLeftOutFiles,
  useLeftOutSharedFiles,
  usePackages,
  usePresets,
  useRulePreset,
} from "../queries"
import {
  clampClipDraft,
  defaultClipDraft,
  normalizeClipRange,
  totalDurationSeconds,
  type ClipDraft,
} from "../clipTrimmer"
import { isAskPreset, isVideoEligibleForQuality } from "../qualityPicker"
import { canInspectRemoteZip, isReadOnlyRemoteArchive, remoteZipFallbackMessage } from "../remoteZip"
import { defaultSharedPick, sharedLeftOutMessage, withSharedPicked } from "../sharedFiles"
import { strings } from "../strings"
import { useListingProgressDisplay } from "../listingProgress"
import type { PreviewState } from "../usePreview"
import { AlreadyDownloaded } from "./AlreadyDownloaded"
import { Button } from "./Button"
import { ClipTrimmer } from "./ClipTrimmer"
import { Card } from "./Card"
import { CookieSourceSelect } from "./CookieSourceSelect"
import { DestinationLine, PickedRuleWarning } from "./DestinationLine"
import { FailureFixes, InstallTool } from "./FailureFixes"
import { PageFilesPicker } from "./PageFilesPicker"
import { SelectInput } from "./Field"
import { IconButton } from "./IconButton"
import { ListingPicker } from "./ListingPicker"
import { MirrorsPill } from "./MirrorsPill"
import { PackageDialog } from "./PackageDialog"
import { PasswordForm } from "./PasswordForm"
import { PostFilesPicker } from "./PostFilesPicker"
import { PresetRuleLink } from "./PresetRuleLink"
import { ProgressBar } from "./ProgressBar"
import { QualityPickerModal } from "./QualityPickerModal"
import { SharedFilesList } from "./SharedFilesList"
import { StatusMessage } from "./StatusMessage"
import { classes } from "./styles"
import { Thumbnail } from "./Thumbnail"

interface PreviewCardProps {
  state: Exclude<PreviewState, { stage: "idle" }>
  /** The pending link the card shows, when it was opened from Pending's Pick What to Download. */
  pendingId: number | null
  /** The original link waiting in Pending (used by Refresh). */
  pendingLink: string
  /** A channel's, playlist's or account's picker opens in full page (Settings → Adding Links' Pick in Full Page). */
  startFullPage: boolean
  /** Out of sight: a picker while Pending isn't the open view, kept as it is for when Pending opens again. */
  hidden: boolean
  /** Cancel, Dismiss or Close. */
  onClose: () => void
  /** The video, or the items picked from a listing, joined the queue. */
  onAdded: () => void
  /** Every listed item was skipped from the picker, removing the link from Pending. */
  onSkipped: () => void
  /** The listing is watched now. */
  onWatched: () => void
  onFullPageChange?: (open: boolean) => void
  /** Fetch the link again, after a fix such as setting up gallery-dl or changing cookie source. */
  onRetry: (link: string, password: string | null, cookieSource: CookieSource | null) => void
  /** Read a link that needs a password again with the one typed. */
  onUnlock: (password: string) => void
  /** Replaces the shown video preview's `VideoInfo` in place (for example after inspecting a remote `.zip`). */
  onUpdateVideo?: (video: VideoInfo) => void
}

/** Above the view: what a link is, whether it was downloaded before, and Download; or, for a channel, playlist or
 * account, its items to pick from (`ListingPicker`, above Pending only), the card taking at most 60% of the window's
 * height; or, for a link that needs a password, a field for it. */
export function PreviewCard({
  state,
  pendingId,
  pendingLink,
  startFullPage,
  hidden,
  onClose,
  onAdded,
  onSkipped,
  onWatched,
  onFullPageChange,
  onRetry,
  onUnlock,
  onUpdateVideo,
}: PreviewCardProps) {
  const { data: cookieSources = [] } = useBrowserCookieSources()
  const [lookingForFiles, setLookingForFiles] = useState(false)
  if (state.stage === "ready" && state.preview.kind === "foldedMirror") return null
  const picking = state.stage === "ready" && state.preview.kind === "listing"
  return (
    // A picker's items scroll in their own column, so the card stays within 60% of the window; with notices above it
    // too (an update's What's New), it gives up room before the view does, its items first, then scrolling whole.
    <Card className={classes("relative flex flex-col gap-3 p-4", picking ? "max-h-[60vh] min-h-0 overflow-y-auto" : "max-h-[65vh] min-h-0 overflow-y-auto")}>
      {lookingForFiles && state.stage === "failed" && (
        <PageFilesPicker
          link={state.link}
          pendingId={pendingId}
          onClose={() => setLookingForFiles(false)}
          onAdded={onClose}
        />
      )}
      {state.stage === "loading" && <LoadingPreview state={state} onClose={onClose} />}
      {state.stage === "failed" &&
        (needsPassword(state.error) ? (
          <div className="flex items-start gap-3">
            <KeyRound size={16} className="mt-0.5 shrink-0 text-fg-secondary" />
            <div className="flex min-w-0 flex-1 flex-col gap-2">
              <div>
                <p className={state.error.wrong ? "text-danger" : undefined}>
                  {describePreviewError(state.error).message}
                </p>
                <p className="truncate text-xs text-fg-muted">{state.link}</p>
              </div>
              <PasswordForm key={state.tries} busy={state.unlocking} onUnlock={onUnlock} />
            </div>
            <IconButton label={strings.preview.dismiss} icon={X} onClick={onClose} />
          </div>
        ) : (
          <div className="flex items-start gap-3">
            <div className="flex min-w-0 flex-1 flex-col gap-2">
              <StatusMessage tone="danger" {...describePreviewError(state.error)}>
                {(fixFor(state.error) || mayHoldPageFiles(state.error)) && (
                  <FailureFixes
                    error={state.error}
                    link={state.link}
                    onRetry={() => onRetry(state.link, null, state.cookieSource)}
                    onLookForFiles={() => setLookingForFiles(true)}
                  />
                )}
              </StatusMessage>
              {(cookieSources.length > 0 || state.cookieSource !== null) && (
                <div className="flex items-center gap-2">
                  <CookieSourceSelect
                    className="w-56"
                    value={state.cookieSource}
                    cookieSources={cookieSources}
                    onChange={(next) => onRetry(state.link, null, next)}
                  />
                </div>
              )}
            </div>
            <IconButton label={strings.preview.dismiss} icon={X} onClick={onClose} />
          </div>
        ))}
      {state.stage === "ready" &&
        (state.preview.kind === "foldedMirror" ? null : state.preview.kind === "listing" ? (
          <ListingPicker
            // A picker of its own for each Pending link / listing, one taking another's place at once while Refresh
            // updates the mounted picker in place.
            key={pendingId !== null ? `pending-${pendingId}-${state.preview.listing.url}` : state.preview.listing.url}
            listing={state.preview.listing}
            skipped={state.preview.skipped}
            savedTicks={state.savedTicks ?? null}
            pendingId={pendingId}
            pendingLink={pendingLink}
            cookieSource={state.cookieSource}
            startFullPage={startFullPage}
            hidden={hidden}
            onClose={onClose}
            onAdded={onAdded}
            onSkipped={onSkipped}
            onWatched={onWatched}
            onFullPageChange={onFullPageChange}
            onChangeCookieSource={(next) => {
              if (state.preview.kind === "listing") onRetry(pendingLink || state.preview.listing.url, null, next)
            }}
          />
        ) : (
          <VideoDetails
            preview={state.preview}
            password={state.password}
            cookieSource={state.cookieSource}
            onClose={onClose}
            onAdded={onAdded}
            onRetry={onRetry}
            onUpdateVideo={onUpdateVideo}
          />
        ))}
    </Card>
  )
}

function LoadingPreview({
  state,
  onClose,
}: {
  state: Extract<PreviewState, { stage: "loading" }>
  onClose: () => void
}) {
  const fallback = state.listing ? strings.preview.listing[state.listing] : strings.preview.fetching
  const display = useListingProgressDisplay(state.progress, state.listing, fallback)
  const showsBar = state.listing !== null || state.progress !== null
  return (
    <>
      <div className="flex items-center gap-3">
        <Loader2 size={16} className="shrink-0 animate-spin text-fg-secondary" />
        <div className="min-w-0 flex-1">
          <p className="tabular-nums">{display.text}</p>
          <p className="truncate text-xs text-fg-muted">{state.link}</p>
        </div>
        <IconButton label={strings.preview.cancel} icon={X} onClick={onClose} />
      </div>
      {showsBar && <ProgressBar value={display.fraction} label={display.text} />}
    </>
  )
}

interface VideoDetailsProps {
  preview: VideoPreview
  /** The password typed that opened the link, which its download takes too. */
  password: string | null
  cookieSource: CookieSource | null
  onClose: () => void
  onAdded: () => void
  /** Read the link again, once Deno is set up or the cookie source changes. */
  onRetry: (link: string, password: string | null, cookieSource: CookieSource | null) => void
  onUpdateVideo?: (video: VideoInfo) => void
}

function VideoDetails({
  preview,
  password,
  cookieSource,
  onClose,
  onAdded,
  onRetry,
  onUpdateVideo,
}: VideoDetailsProps) {
  const { video, lastDownload, missingJsRuntime } = preview
  return (
    <>
      <div className="flex gap-4">
        <Thumbnail key={video.thumbnailUrl} url={video.thumbnailUrl} className="w-44" />
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <p className="line-clamp-2 font-semibold select-text" data-tooltip={video.title}>
            {video.title}
          </p>
          <p className="truncate text-fg-secondary">{joinDetails([video.uploader, video.siteName])}</p>
          <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
            <p className="text-xs text-fg-secondary tabular-nums">
              {joinDetails([
                video.durationSeconds !== null && formatDuration(video.durationSeconds),
                video.uploadDate && formatCalendarDate(video.uploadDate),
                formatContents(video) ??
                  (video.bestHeight === null ? strings.preview.audioOnly : strings.preview.quality(video.bestHeight)),
              ])}
            </p>
            <MirrorsPill
              mirrors={preview.mirrors}
              activeUrl={video.url}
              activeHostName={video.siteName}
              onSwitch={(url) => onRetry(url, password, cookieSource)}
            />
          </div>
        </div>
        <IconButton label={strings.preview.close} icon={X} onClick={onClose} />
      </div>
      {lastDownload && <AlreadyDownloaded download={lastDownload} />}
      {missingJsRuntime && (
        <StatusMessage tone="warning" message={strings.preview.missingDeno}>
          <InstallTool
            tool="deno"
            label={strings.preview.setUpDeno}
            onDone={() => onRetry(video.url, password, cookieSource)}
          />
        </StatusMessage>
      )}
      {preview.inQueue ? (
        <p className="text-right text-fg-secondary">{strings.preview.inQueue}</p>
      ) : video.post || video.files ? (
        <PostDownloadControls
          preview={preview}
          password={password}
          cookieSource={cookieSource}
          onChangeCookieSource={(next) => onRetry(video.url, password, next)}
          onAdded={onAdded}
          onUpdateVideo={onUpdateVideo}
        />
      ) : (
        <DownloadControls
          preview={preview}
          password={password}
          cookieSource={cookieSource}
          onChangeCookieSource={(next) => onRetry(video.url, password, next)}
          onAdded={onAdded}
          onUpdateVideo={onUpdateVideo}
        />
      )}
    </>
  )
}

interface DownloadControlsProps {
  preview: VideoPreview
  /** The password typed that opened the link: the download keeps it. */
  password: string | null
  cookieSource: CookieSource | null
  onChangeCookieSource: (next: CookieSource | null) => void
  onAdded: () => void
  onUpdateVideo?: (video: VideoInfo) => void
}

/** The preset picker and Download. The preset a rule picks comes first, with the rule beside it, else the default one.
 * Downloading again with the preset used before asks first, since the new file replaces the old one. Apply a Rule…,
 * beside the folder, picks a rule for this download, a manual one too. */
function DownloadControls({
  preview,
  password,
  cookieSource,
  onChangeCookieSource,
  onAdded,
}: DownloadControlsProps) {
  const { data: presets } = usePresets()
  const { data: packages } = usePackages()
  const { data: cookieSources = [] } = useBrowserCookieSources()
  // A rule picked for this download, which decides what it sets before the matching rules.
  const [chosenRuleId, setChosenRuleId] = useState<string | null>(null)
  const { data: rulePreset, isPending: pickingPreset } = useRulePreset(preview.video, chosenRuleId)
  const [chosenId, setChosenId] = useState<string | null>(null)
  const [pickingQuality, setPickingQuality] = useState(false)
  const [adding, setAdding] = useState(false)
  const [error, setError] = useState<ErrorDescription | null>(null)
  const presetId = chosenId ?? rulePreset?.presetId ?? presets?.defaultId ?? null
  const selectedPreset = presets?.presets.find((candidate) => candidate.id === presetId) ?? null
  const asksQuality = isAskPreset(selectedPreset)
  const canChooseQuality = isVideoEligibleForQuality(preview.video)
  const pickedByRule = rulePreset && rulePreset.presetId === presetId ? rulePreset.rule : null
  const ready = presetId !== null && !pickingPreset
  const { data: destination } = useDownloadDestination(preview.video, presetId, ready, chosenRuleId)
  // A folder or package picked for this download instead of the one the rules give.
  const [chosenFolder, setChosenFolder] = useState<string | null>(null)
  const [chosenPackageId, setChosenPackageId] = useState<number | null>(null)
  const [creatingPackage, setCreatingPackage] = useState(false)
  const selectedPackage = chosenPackageId !== null ? (packageMap(packages).get(chosenPackageId) ?? null) : null
  const trimDuration = totalDurationSeconds(preview.video)
  const [clipState, setClipState] = useState<{ url: string; draft: ClipDraft }>(() => ({
    url: preview.video.url,
    draft: defaultClipDraft(trimDuration ?? 2),
  }))
  const clipDraft =
    trimDuration !== null && clipState.url === preview.video.url
      ? clampClipDraft(clipState.draft, trimDuration)
      : defaultClipDraft(trimDuration ?? 2)
  const [clipFormatsState, setClipFormatsState] = useState<{ url: string; formats: VideoFormats } | null>(null)
  const [loadingClipFormats, setLoadingClipFormats] = useState(false)
  const clipFormats = clipFormatsState?.url === preview.video.url ? clipFormatsState.formats : null

  function loadPreviewClipFormats() {
    if (trimDuration === null || clipFormatsState?.url === preview.video.url || loadingClipFormats) return
    const targetUrl = preview.video.url
    setLoadingClipFormats(true)
    void fetchVideoFormats({
      video: preview.video,
      password,
      cookieSource,
      ruleId: chosenRuleId,
      refresh: false,
    })
      .then((formats) => setClipFormatsState({ url: targetUrl, formats }))
      .catch(() => null)
      .finally(() => setLoadingClipFormats(false))
  }

  async function queueWith(chosenPresetId: string, chosenName: string, quality: QualitySelection | null) {
    const activeClip = quality
      ? (quality.clipRange ?? null)
      : trimDuration !== null
        ? normalizeClipRange(clipDraft, trimDuration)
        : null
    const exactCut = Boolean(activeClip && (quality ? quality.exactCut : clipDraft.exactCut))
    const sameAsBefore = activeClip === null && preview.lastDownload?.preset === chosenName
    if (
      sameAsBefore &&
      !(await confirmWithUser({
        title: strings.preview.overwriteTitle,
        message: strings.preview.overwriteMessage(chosenName),
        confirmLabel: strings.preview.overwriteConfirm,
        cancelLabel: strings.dialogs.cancel,
      }))
    ) {
      return
    }
    setAdding(true)
    setError(null)
    try {
      await addToQueue(
        preview.video,
        chosenPresetId,
        sameAsBefore,
        chosenFolder,
        chosenRuleId,
        password,
        chosenFolder ? null : chosenPackageId,
        cookieSource,
        quality,
        preview.mirrors,
        activeClip,
        exactCut,
      )
      setPickingQuality(false)
      onAdded()
    } catch (caught) {
      setError(describeDownloadError(caught))
      setAdding(false)
      throw caught
    }
  }

  async function download() {
    if (!selectedPreset) return
    if (asksQuality) {
      setPickingQuality(true)
      return
    }
    try {
      await queueWith(selectedPreset.id, selectedPreset.name, null)
    } catch {
      // `queueWith` already populates inline `error`.
    }
  }

  return (
    <div className="flex flex-col items-end gap-2">
      {error && <StatusMessage tone="danger" {...error} />}
      <div className="flex w-full flex-wrap items-center gap-2">
        <DestinationLine
          destination={destination}
          chosenFolder={chosenFolder}
          onChoose={(folder) => {
            setChosenFolder(folder)
            if (folder !== null) setChosenPackageId(null)
          }}
          packageInfo={selectedPackage}
          packages={packages}
          onChoosePackage={(pkgId) => {
            setChosenPackageId(pkgId)
            if (pkgId !== null) setChosenFolder(null)
          }}
          onNewPackage={() => setCreatingPackage(true)}
          chosenRuleId={chosenRuleId}
          onChooseRule={setChosenRuleId}
          disabled={adding}
          className="flex-1"
        />
        {(cookieSources.length > 0 || cookieSource !== null) && (
          <CookieSourceSelect
            className="w-48"
            value={cookieSource}
            cookieSources={cookieSources}
            disabled={adding}
            onChange={onChangeCookieSource}
          />
        )}
        <PresetRuleLink rule={pickedByRule} />
        <SelectInput
          aria-label={strings.preview.preset}
          data-tooltip={strings.preview.preset}
          value={presetId ?? ""}
          disabled={!presets || adding || pickingPreset}
          onChange={(event) => setChosenId(event.target.value)}
        >
          {presets?.presets.map((preset) => (
            <option key={preset.id} value={preset.id}>
              {preset.name}
            </option>
          ))}
        </SelectInput>
        {!asksQuality && canChooseQuality && (
          <Button
            variant="secondary"
            disabled={!ready || adding}
            onClick={() => setPickingQuality(true)}
          >
            <SlidersHorizontal size={14} aria-hidden />
            {strings.qualityPicker.chooseQuality}
          </Button>
        )}
        <Button variant="primary" loading={adding} disabled={!ready} onClick={() => void download()}>
          {asksQuality
            ? strings.qualityPicker.chooseQuality
            : preview.lastDownload
              ? strings.preview.downloadAgain
              : strings.preview.download}
        </Button>
      </div>
      <PickedRuleWarning destination={destination} className="self-stretch" />
      {trimDuration !== null && (
        <ClipTrimmer
          duration={trimDuration}
          value={clipDraft}
          clipPreview={clipFormats?.clipPreview ?? null}
          thumbnailUrl={preview.video.thumbnailUrl}
          loadingPreview={loadingClipFormats}
          disabled={adding}
          onExpandedChange={(open) => {
            if (open) loadPreviewClipFormats()
          }}
          onChange={(draft) => setClipState({ url: preview.video.url, draft })}
          className="self-stretch"
        />
      )}
      {creatingPackage && (
        <PackageDialog
          mode="create"
          initialBaseFolder={chosenFolder ?? destination?.folder ?? presets?.defaultFolder ?? ""}
          onCreated={(created) => {
            setChosenPackageId(created.id)
            setChosenFolder(null)
          }}
          onClose={() => setCreatingPackage(false)}
        />
      )}
      {pickingQuality && (
        <QualityPickerModal
          video={preview.video}
          basePreset={selectedPreset}
          password={password}
          cookieSource={cookieSource}
          ruleId={chosenRuleId}
          isOverwrite={preview.lastDownload !== null}
          initialClip={trimDuration !== null ? clipDraft : null}
          onConfirm={(selection) => queueWith(presetId ?? presets?.defaultId ?? "best-video", selection.summary, selection)}
          onConfirmFallback={() =>
            queueWith(
              "best-video",
              presets?.presets.find((candidate) => candidate.id === "best-video")?.name ?? "Best Video",
              null,
            )
          }
          onClose={() => setPickingQuality(false)}
        />
      )}
    </div>
  )
}

/** Download for a post of images or a file host's link: every file as the site gives it, so there's no preset to
 * pick, unless some are unticked in the post's strip or the shared folder's list. Downloading again only fetches the
 * files that aren't in the folder any more. */
function PostDownloadControls({
  preview,
  password,
  cookieSource,
  onChangeCookieSource,
  onAdded,
  onUpdateVideo,
}: DownloadControlsProps) {
  const { video, lastDownload } = preview
  const { data: presets } = usePresets()
  const { data: packages } = usePackages()
  const { data: cookieSources = [] } = useBrowserCookieSources()
  const files = video.postFiles ?? []
  const sharedFiles = video.sharedFiles ?? []
  // A post of one file has nothing to pick; a file host's link lists its files only when it holds several.
  const picksFiles = files.length > 1
  const picksSharedFiles = sharedFiles.length > 0
  const readOnlyArchive = isReadOnlyRemoteArchive(video)
  const leftOutQuery = useLeftOutFiles(video, picksFiles && lastDownload !== null)
  const leftOut = leftOutQuery.data ?? null
  const leftOutSharedQuery = useLeftOutSharedFiles(video, picksSharedFiles && lastDownload !== null)
  const leftOutShared = leftOutSharedQuery.data ?? null
  const [chosen, setChosen] = useState<ReadonlySet<number> | null>(null)
  const picked = chosen ?? (picksSharedFiles ? defaultSharedPick(sharedFiles, leftOutShared) : defaultPick(files, leftOut))
  const [adding, setAdding] = useState(false)
  const [inspecting, setInspecting] = useState(false)
  const [inspectFallback, setInspectFallback] = useState<{ url: string; reason: RemoteZipFallback } | null>(null)
  const [error, setError] = useState<ErrorDescription | null>(null)
  const [chosenRuleId, setChosenRuleId] = useState<string | null>(null)
  const { data: destination } = useDownloadDestination(video, null, true, chosenRuleId)
  const [chosenFolder, setChosenFolder] = useState<string | null>(null)
  const [chosenPackageId, setChosenPackageId] = useState<number | null>(null)
  const [creatingPackage, setCreatingPackage] = useState(false)
  const selectedPackage = chosenPackageId !== null ? (packageMap(packages).get(chosenPackageId) ?? null) : null
  const activeFallback = inspectFallback?.url === video.url ? inspectFallback.reason : null
  const showInspectRemoteZip =
    canInspectRemoteZip(video) &&
    onUpdateVideo !== undefined &&
    (activeFallback === null || activeFallback === "network")
  // Until the history says which files were left out, the ticks may still change.
  const askingHistory =
    lastDownload !== null && ((picksFiles && leftOutQuery.isPending) || (picksSharedFiles && leftOutSharedQuery.isPending))

  async function inspectZip() {
    if (!onUpdateVideo) return
    setInspecting(true)
    setInspectFallback(null)
    setError(null)
    try {
      const outcome = await inspectRemoteZip(video, cookieSource)
      if (outcome.kind === "inspected") {
        setChosen(null)
        onUpdateVideo(outcome.video)
      } else {
        setInspectFallback({ url: video.url, reason: outcome.reason })
      }
    } catch (caught) {
      setError(describeDownloadError(caught))
    } finally {
      setInspecting(false)
    }
  }

  async function download() {
    setAdding(true)
    setError(null)
    try {
      const picks =
        picksSharedFiles && !readOnlyArchive
          ? withSharedPicked(video, picked)
          : picksFiles
            ? withPicked(video, picked)
            : video
      await addPostToQueue(
        picks,
        chosenFolder,
        chosenRuleId,
        password,
        chosenFolder ? null : chosenPackageId,
        cookieSource,
        preview.mirrors,
      )
      onAdded()
    } catch (caught) {
      setError(describeDownloadError(caught))
      setAdding(false)
    }
  }

  return (
    <div className="flex flex-col gap-3">
      {picksFiles && (
        <>
          {leftOut && <StatusMessage tone="neutral" message={postLeftOutMessage(leftOut, picked)} />}
          <PostFilesPicker
            asList={listsPostFiles(video)}
            files={files}
            picked={picked}
            leftOut={leftOut}
            downloadedBefore={lastDownload !== null}
            disabled={adding}
            onChange={setChosen}
          />
        </>
      )}
      {picksSharedFiles && (
        <>
          {readOnlyArchive ? (
            <StatusMessage tone="neutral" message={strings.remoteZip.solidReadOnlyNote} />
          ) : (
            leftOutShared && <StatusMessage tone="neutral" message={sharedLeftOutMessage(leftOutShared, picked)} />
          )}
          <SharedFilesList
            files={sharedFiles}
            picked={picked}
            leftOut={leftOutShared}
            downloadedBefore={lastDownload !== null}
            selectable={!readOnlyArchive}
            disabled={adding}
            onChange={setChosen}
          />
        </>
      )}
      <div className="flex flex-col items-end gap-2">
        {error && <StatusMessage tone="danger" {...error} />}
        <div className="flex w-full flex-wrap items-center gap-2">
          <DestinationLine
            destination={destination}
            chosenFolder={chosenFolder}
            onChoose={(folder) => {
              setChosenFolder(folder)
              if (folder !== null) setChosenPackageId(null)
            }}
            packageInfo={selectedPackage}
            packages={packages}
            onChoosePackage={(pkgId) => {
              setChosenPackageId(pkgId)
              if (pkgId !== null) setChosenFolder(null)
            }}
            onNewPackage={() => setCreatingPackage(true)}
            chosenRuleId={chosenRuleId}
            onChooseRule={setChosenRuleId}
            disabled={adding}
            className="flex-1"
          />
          {(cookieSources.length > 0 || cookieSource !== null) && (
            <CookieSourceSelect
              className="w-48"
              value={cookieSource}
              cookieSources={cookieSources}
              disabled={adding}
              onChange={onChangeCookieSource}
            />
          )}
          {showInspectRemoteZip && (
            <Button
              variant="secondary"
              loading={inspecting}
              disabled={adding}
              onClick={() => void inspectZip()}
            >
              <FolderSearch size={14} aria-hidden />
              {inspecting ? strings.remoteZip.inspecting : strings.remoteZip.inspectContents}
            </Button>
          )}
          <Button
            variant="primary"
            loading={adding}
            disabled={((picksFiles || (picksSharedFiles && !readOnlyArchive)) && picked.size === 0) || askingHistory || inspecting}
            onClick={() => void download()}
          >
            {lastDownload ? strings.preview.downloadAgain : strings.preview.download}
          </Button>
        </div>
        {activeFallback && (
          <div className="self-stretch">
            <StatusMessage tone="neutral" message={remoteZipFallbackMessage(activeFallback)} />
          </div>
        )}
        <PickedRuleWarning destination={destination} className="self-stretch" />
        {creatingPackage && (
          <PackageDialog
            mode="create"
            initialBaseFolder={chosenFolder ?? destination?.folder ?? presets?.defaultFolder ?? ""}
            onCreated={(created) => {
              setChosenPackageId(created.id)
              setChosenFolder(null)
            }}
            onClose={() => setCreatingPackage(false)}
          />
        )}
      </div>
    </div>
  )
}
