import { useEffect, useRef, useState, type ClipboardEvent, type FormEvent, type ReactNode } from "react"
import { ClipboardPaste, Download, History, Loader2, Plus } from "lucide-react"
import { clipboardText, fetchPreview, linksInCopy } from "../../api"
import type { FolderRule } from "../../bindings/FolderRule"
import type { LinkPreview } from "../../bindings/LinkPreview"
import type { RuleTrial } from "../../bindings/RuleTrial"
import type { VideoInfo } from "../../bindings/VideoInfo"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { DestinationLine, PickedRuleWarning } from "../../components/DestinationLine"
import { TextInput } from "../../components/Field"
import { MenuButton } from "../../components/MenuButton"
import { StatusMessage } from "../../components/StatusMessage"
import { describePreviewError, type ErrorDescription } from "../../errors"
import { formatCookieSourceLabel } from "../../cookieSources"
import { typeName } from "../../fileTypes"
import { formatBytes, joinDetails } from "../../format"
import { useAppActions } from "../../navigation"
import {
  useBrowserCookieSources,
  useDownloadDestination,
  useFileTypes,
  useFolderRules,
  usePresets,
  useRuleCookiesFrom,
  useRuleInspectRemoteZip,
  useRuleLabel,
  useRulePreset,
  useRuleRightAway,
  useRuleSkipClipboard,
  useRuleTakeBrowser,
  useRuleTrial,
  useRuleUnpacking,
} from "../../queries"
import { strings } from "../../strings"
import { scrollWithin } from "../../scrollWithin"
import { newRule, RULES_SECTION_IDS } from "./ruleLabels"

const text = strings.rules.tester

type Trial =
  | { stage: "idle" }
  | { stage: "reading" }
  | { stage: "failed"; error: ErrorDescription }
  | { stage: "noLink" }
  | { stage: "ready"; link: string; preview: LinkPreview }

/** A link tested, for Recent Tests. */
interface RecentTest {
  link: string
  title: string
}

/** The most links Recent Tests keeps. */
const MOST_RECENT_TESTS = 8

/** The links tested since the app started, the newest first: kept outside the view, so leaving Rules keeps them. */
let recentTests: readonly RecentTest[] = []

function remembered(test: RecentTest): readonly RecentTest[] {
  recentTests = [test, ...recentTests.filter((kept) => kept.link !== test.link)].slice(0, MOST_RECENT_TESTS)
  return recentTests
}

/** The link to test in copied or pasted text: its first web link, else its first magnet link or .torrent file, else
 * the text itself when it's one word; `null` when it holds none. */
async function linkIn(copied: string): Promise<string | null> {
  const trimmed = copied.trim()
  if (!trimmed) return null
  const found = await linksInCopy(trimmed).catch(() => null)
  const link = found?.links[0] ?? found?.magnets[0] ?? found?.torrentFiles[0]
  if (link) return link
  return /\s/.test(trimmed) ? null : trimmed
}

/**
 * Test a Link, at the top of Rules: reads a link as the preview card does, then shows where its download would go and
 * the file name it would get, the preset it would start as, whether copied and sent links of it start once read, and
 * how its archives would be unpacked, each with the rule that decides it; every automatic rule that matches; and what
 * it was read as, the values each condition compares. Apply a Rule…, beside the folder, tries a rule picked by hand, a
 * manual one too, and stays picked for the next link tested. Paste and Test, or pasting into the empty field, tests
 * the copied link at once; Recent Tests tests a link again. Nothing is downloaded until Download…, which hands the link
 * to the preview card, and the answers follow the rules as they're edited.
 */
export function RuleTester({
  initialLink = null,
  initialLinkKey,
  onRevealRule,
  onRevealSection,
  onAddRule,
}: {
  /** Pre-fills the link box and runs the test once per incremented `initialLinkKey`. */
  initialLink?: string | null
  initialLinkKey?: number
  onRevealRule?: (ruleNumber: number) => void
  onRevealSection?: (sectionId: string) => void
  /** Opens a new rule, filled in from the link tested. */
  onAddRule?: (rule: FolderRule) => void
}) {
  const [link, setLink] = useState("")
  const [trial, setTrial] = useState<Trial>({ stage: "idle" })
  const [recent, setRecent] = useState(recentTests)
  // A rule applied by hand to the link tested, as Pending and the preview card can.
  const [ruleId, setRuleId] = useState<string | null>(null)
  // A later test's answer wins over an earlier one still on its way.
  const latestTest = useRef(0)
  const [lastInitialKey, setLastInitialKey] = useState<number | undefined>(undefined)
  const lastFetchedKey = useRef<number | undefined>(undefined)

  if (initialLink && initialLinkKey !== undefined && initialLinkKey !== lastInitialKey) {
    setLastInitialKey(initialLinkKey)
    setLink(initialLink)
    setTrial({ stage: "reading" })
  }

  useEffect(() => {
    if (!initialLink || initialLinkKey === undefined || initialLinkKey === lastFetchedKey.current) return
    lastFetchedKey.current = initialLinkKey
    const tested = initialLink.trim()
    if (!tested) return
    const number = ++latestTest.current
    fetchPreview(tested)
      .then((preview) => {
        if (number !== latestTest.current) return
        setTrial({ stage: "ready", link: tested, preview })
        const title =
          preview.kind === "video"
            ? preview.video.title
            : preview.kind === "listing"
              ? preview.listing.title
              : preview.title
        setRecent(remembered({ link: tested, title }))
      })
      .catch((error: unknown) => {
        if (number === latestTest.current) setTrial({ stage: "failed", error: describePreviewError(error) })
      })
  }, [initialLink, initialLinkKey])

  async function test(tested: string) {
    tested = tested.trim()
    if (!tested) return
    const number = ++latestTest.current
    setTrial({ stage: "reading" })
    try {
      const preview = await fetchPreview(tested)
      if (number !== latestTest.current) return
      setTrial({ stage: "ready", link: tested, preview })
      const title =
        preview.kind === "video"
          ? preview.video.title
          : preview.kind === "listing"
            ? preview.listing.title
            : preview.title
      setRecent(remembered({ link: tested, title }))
    } catch (error) {
      if (number === latestTest.current) setTrial({ stage: "failed", error: describePreviewError(error) })
    }
  }

  async function testCopied(copied: string | null) {
    const found = copied === null ? null : await linkIn(copied)
    if (!found) {
      latestTest.current++
      setTrial({ stage: "noLink" })
      return
    }
    setLink(found)
    void test(found)
  }

  function submit(event: FormEvent) {
    event.preventDefault()
    void test(link)
  }

  // Pasting into the empty field, or over all of it, tests what was pasted at once; anywhere else it only pastes.
  function paste(event: ClipboardEvent<HTMLInputElement>) {
    const field = event.currentTarget
    const replacesAll = field.selectionStart === 0 && field.selectionEnd === field.value.length
    if (!replacesAll) return
    event.preventDefault()
    void testCopied(event.clipboardData.getData("text"))
  }

  return (
    <Card className="flex flex-col gap-3 p-4">
      <form className="flex gap-2" onSubmit={submit}>
        <TextInput
          className="flex-1"
          aria-label={text.title}
          placeholder={text.placeholder}
          value={link}
          onChange={(event) => setLink(event.target.value)}
          onPaste={paste}
        />
        <MenuButton
          label={text.recentTests}
          icon={History}
          disabled={recent.length === 0}
          items={recent.map((tested) => ({
            label: tested.title || tested.link,
            onSelect: () => {
              setLink(tested.link)
              void test(tested.link)
            },
          }))}
        />
        <Button type="button" onClick={() => void clipboardText().then(testCopied)}>
          <ClipboardPaste size={16} aria-hidden />
          {text.pasteAndTest}
        </Button>
        <Button type="submit" disabled={!link.trim()} loading={trial.stage === "reading"}>
          {text.test}
        </Button>
      </form>
      {trial.stage === "reading" && (
        <p className="flex items-center gap-1.5 text-fg-secondary">
          <Loader2 size={14} className="shrink-0 animate-spin" />
          {text.reading}
        </p>
      )}
      {trial.stage === "noLink" && <StatusMessage tone="neutral" message={text.noLinkCopied} />}
      {trial.stage === "failed" && <StatusMessage tone="danger" {...trial.error} />}
      {trial.stage === "ready" &&
        (trial.preview.kind === "listing" ? (
          <StatusMessage tone="neutral" message={text.listing} />
        ) : trial.preview.kind === "foldedMirror" ? (
          <StatusMessage tone="neutral" message={strings.mirrors.addedAsMirror(trial.preview.title)} />
        ) : (
          <TrialOutcome
            link={trial.link}
            video={trial.preview.video}
            ruleId={ruleId}
            onChooseRule={setRuleId}
            onRevealRule={onRevealRule}
            onRevealSection={onRevealSection}
            onAddRule={onAddRule}
          />
        ))}
    </Card>
  )
}

interface TrialOutcomeProps {
  link: string
  video: VideoInfo
  /** The rule applied to it by hand, if any. */
  ruleId: string | null
  onChooseRule: (ruleId: string | null) => void
  onRevealRule?: (ruleNumber: number) => void
  onRevealSection?: (sectionId: string) => void
  onAddRule?: (rule: FolderRule) => void
}

/** What the rules decide for a read video: its folder and file name, its preset, Download Right Away and unpacking,
 * each with its rule, the one applied by hand first (Download Right Away is decided before one can be); the rules that
 * match; and what it was read as. */
function TrialOutcome({
  link,
  video,
  ruleId,
  onChooseRule,
  onRevealRule,
  onRevealSection,
  onAddRule,
}: TrialOutcomeProps) {
  const { navigate, showLink } = useAppActions()
  const { data: presets } = usePresets()
  const { data: rules } = useFolderRules()
  const { data: cookieSources = [] } = useBrowserCookieSources()
  const hasPreset = !video.post && !video.files
  const { data: rulePreset, isPending: pickingPreset } = useRulePreset(video, ruleId)
  const presetId = hasPreset ? (rulePreset?.presetId ?? presets?.defaultId ?? null) : null
  const ready = !hasPreset || (presetId !== null && !pickingPreset)
  const { data: destination } = useDownloadDestination(video, presetId, ready, ruleId)
  const { data: skippedClipboard } = useRuleSkipClipboard(link, true)
  const { data: rightAway } = useRuleRightAway(video, presetId, ready)
  const { data: takeBrowser } = useRuleTakeBrowser(video, presetId, ready)
  const { data: ruleCookies } = useRuleCookiesFrom(video, presetId, ready, ruleId)
  const { data: unpacking } = useRuleUnpacking(video, presetId, ready, ruleId)
  const { data: remoteZipRule } = useRuleInspectRemoteZip(video, presetId, ready, ruleId)
  const { data: trial } = useRuleTrial(video, presetId, ready, ruleId)
  const ruleLabel = useRuleLabel()
  const presetName = presets?.presets.find((preset) => preset.id === presetId)?.name
  const matchedRuleHasOverrides =
    destination?.source.kind === "rule" && (rules?.[destination.source.number - 1]?.folderOverrides?.length ?? 0) > 0
  const branchNote =
    destination?.source.kind === "rule"
      ? destination.folderOverride !== undefined
        ? text.conditionalBranch(destination.folderOverride)
        : matchedRuleHasOverrides
          ? text.baseSaveIn
          : null
      : null
  const revealRule = (rule: number) => {
    const row = document.getElementById(`rule-${rule}`)
    if (row) scrollWithin(row, "center", "smooth")
    else onRevealRule?.(rule)
  }
  const ruleLink = (rule: number) => (
    <SourceButton onClick={() => revealRule(rule)}>
      {strings.preview.destinationFrom(text.byRule(ruleLabel(rule)))}
    </SourceButton>
  )
  const sectionLink = (sectionId: string, label: string) => (
    <SourceButton
      onClick={() => {
        const section = document.getElementById(sectionId)
        if (section) scrollWithin(section, "center", "smooth")
        else onRevealSection?.(sectionId)
      }}
    >
      {strings.preview.destinationFrom(label)}
    </SourceButton>
  )

  // What each rule decides for it, by the rule's number, for Matching Rules.
  const decided = new Map<number, string[]>()
  const decides = (rule: number | null | undefined, aspect: string) => {
    if (!rule) return
    decided.set(rule, [...(decided.get(rule) ?? []), aspect])
  }
  decides(destination?.source.kind === "rule" ? destination.source.number : null, text.aspects.folder)
  decides(trial?.name?.from.kind === "rule" ? trial.name.from.number : null, text.aspects.name)
  decides(rulePreset?.rule, text.aspects.preset)
  decides(skippedClipboard ? null : rightAway?.rule, text.aspects.rightAway)
  decides(takeBrowser?.rule, text.aspects.browser)
  decides(ruleCookies?.rule, text.aspects.cookies)
  decides(unpacking?.rule, text.aspects.archives)
  decides(remoteZipRule?.rule, text.aspects.remoteZip)
  const pickedNumber = (rules?.findIndex((rule) => rule.id === ruleId) ?? -1) + 1

  function addRule() {
    const rule = newRule()
    const site = trial?.site ?? video.siteName
    const uploader = video.uploader?.trim()
    rule.conditions = [
      {
        field: "site",
        operator: "is",
        value: site,
        caseSensitive: false,
        join: "all",
      },
      ...(uploader
        ? [
            {
              field: "uploader" as const,
              operator: "is" as const,
              value: uploader,
              caseSensitive: false,
              join: "all" as const,
            },
          ]
        : []),
    ]
    onAddRule?.(rule)
  }

  return (
    <div className="flex flex-col gap-3 border-t border-line pt-3">
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <p className="truncate font-medium" data-tooltip={video.title}>
            {video.title}
          </p>
          <p className="truncate text-xs text-fg-secondary">{joinDetails([video.uploader, video.siteName])}</p>
        </div>
        <div className="flex shrink-0 gap-2">
          {onAddRule && (
            <Button size="sm" onClick={addRule}>
              <Plus size={14} aria-hidden />
              {text.addRule}
            </Button>
          )}
          <Button size="sm" onClick={() => showLink(link)}>
            <Download size={14} aria-hidden />
            {text.download}
          </Button>
        </div>
      </div>
      <dl className="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-4 gap-y-1.5 text-xs">
        <Row label={text.savesIn}>
          <div className="flex flex-wrap items-center gap-1.5">
            <DestinationLine
              destination={destination}
              chosenRuleId={ruleId}
              onChooseRule={onChooseRule}
              className="min-h-4"
            />
            {branchNote && <span className="shrink-0 text-fg-muted">· {branchNote}</span>}
          </div>
        </Row>
        <Row label={text.savesAs}>
          <SavesAs
            trial={trial}
            folder={destination?.folder}
            ruleLink={ruleLink}
            onOpenPosts={() => navigate("settings", "settings-posts")}
            onOpenPresets={() => navigate("presets")}
          />
        </Row>
        <Row label={text.startsAs}>
          {hasPreset ? (
            <span className="flex min-w-0 items-center gap-1.5 text-fg-secondary">
              <span className="truncate">{presetName ?? ""}</span>
              {rulePreset ? (
                ruleLink(rulePreset.rule)
              ) : (
                <SourceButton onClick={() => navigate("presets")}>
                  {strings.preview.destinationFrom(text.defaultPreset)}
                </SourceButton>
              )}
            </span>
          ) : (
            <span className="text-fg-secondary">{text.noPreset}</span>
          )}
        </Row>
        <Row label={text.copiedLinks}>
          {skippedClipboard ? (
            <span className="flex items-center gap-1.5 text-fg-secondary">
              {text.skippedClipboard}
              {sectionLink(RULES_SECTION_IDS.skipClipboard, text.skipClipboardRule)}
            </span>
          ) : rightAway ? (
            <span className="flex items-center gap-1.5 text-fg-secondary">
              {rightAway.downloadRightAway ? text.rightAway : text.waitInPending}
              {ruleLink(rightAway.rule)}
            </span>
          ) : (
            <span className="text-fg-secondary">{text.asSettingsSay}</span>
          )}
        </Row>
        <Row label={text.browserDownloads}>
          {takeBrowser ? (
            <span className="flex items-center gap-1.5 text-fg-secondary">
              {takeBrowser.takeBrowser === "take"
                ? text.takeInBrowser
                : takeBrowser.takeBrowser === "adopt"
                  ? text.adoptInBrowser
                  : text.leaveInBrowser}
              {takeBrowser.rule === 0
                ? sectionLink(RULES_SECTION_IDS.leaveBrowser, text.leaveBrowserRule)
                : ruleLink(takeBrowser.rule)}
            </span>
          ) : (
            <span className="text-fg-secondary">{text.asBrowserSettingsSay}</span>
          )}
        </Row>
        <Row label={text.cookies}>
          {ruleCookies ? (
            <span className="flex items-center gap-1.5 text-fg-secondary">
              {formatCookieSourceLabel(ruleCookies.cookiesFrom, cookieSources) ?? strings.cookieSources.automatic}
              {ruleLink(ruleCookies.rule)}
            </span>
          ) : (
            <span className="text-fg-secondary">{text.asCookieSettingsSay}</span>
          )}
        </Row>
        <Row label={text.archives}>
          {unpacking ? (
            <span className="flex items-center gap-1.5 text-fg-secondary">
              {unpacking.unpacking === "off"
                ? text.leftPacked
                : text.unpackedTo(strings.settings.unpackPlaces[unpacking.unpacking])}
              {ruleLink(unpacking.rule)}
            </span>
          ) : (
            <span className="text-fg-secondary">{text.asArchiveSettingsSay}</span>
          )}
        </Row>
        <Row label={text.remoteZip}>
          {remoteZipRule ? (
            <span className="flex items-center gap-1.5 text-fg-secondary">
              {remoteZipRule.inspect ? text.inspectsRemoteZip : text.downloadsWholeRemoteZip}
              {ruleLink(remoteZipRule.rule)}
            </span>
          ) : (
            <span className="text-fg-secondary">{text.asArchiveSettingsSay}</span>
          )}
        </Row>
        <Row label={text.matchingRules}>
          <MatchingRules
            matching={trial?.matching}
            picked={pickedNumber > 0 ? pickedNumber : null}
            decided={decided}
            ruleLabel={ruleLabel}
            onReveal={revealRule}
          />
        </Row>
      </dl>
      <PickedRuleWarning destination={destination} />
      {trial && <ReadAs trial={trial} presetName={presetName} />}
    </div>
  )
}

/** A quiet button after a value, naming what decides it and opening where that's set. */
function SourceButton({ onClick, children }: { onClick: () => void; children: ReactNode }) {
  return (
    <button
      type="button"
      className="shrink-0 rounded-sm text-fg-muted transition-colors hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
      onClick={onClick}
    >
      {children}
    </button>
  )
}

/** Saves As: the file name it would get, with its full path on hover, and what names it. */
function SavesAs({
  trial,
  folder,
  ruleLink,
  onOpenPosts,
  onOpenPresets,
}: {
  trial: RuleTrial | undefined
  folder: string | undefined
  ruleLink: (rule: number) => ReactNode
  onOpenPosts: () => void
  onOpenPresets: () => void
}) {
  if (!trial) return <div className="min-h-4" />
  const { name } = trial
  if (!name) return <span className="text-fg-secondary">{text.ownNames}</span>
  const path = folder ? `${folder.replace(/[\\/]+$/, "")}\\${name.fileName}` : name.fileName
  const estimated = name.from.kind === "preset"
  const from = name.from
  return (
    <span className="flex min-w-0 items-center gap-1.5 text-fg-secondary">
      <span className="truncate select-text" data-tooltip={estimated ? text.nameEstimate(path) : path}>
        {name.fileName}
      </span>
      {from.kind === "rule" ? (
        ruleLink(from.number)
      ) : from.kind === "postsSetting" ? (
        <SourceButton onClick={onOpenPosts}>{strings.preview.destinationFrom(text.nameFrom.postsSetting)}</SourceButton>
      ) : from.kind === "preset" ? (
        <SourceButton onClick={onOpenPresets}>{strings.preview.destinationFrom(text.nameFrom.preset)}</SourceButton>
      ) : (
        <span className="shrink-0 text-fg-muted">{strings.preview.destinationFrom(text.nameFrom.ownName)}</span>
      )}
    </span>
  )
}

/** Matching Rules: the rule applied by hand first, then every automatic rule that matches, each with what it decides;
 * one that decides nothing is dimmed, a rule below deciding all it sets. Each scrolls to its rule. */
function MatchingRules({
  matching,
  picked,
  decided,
  ruleLabel,
  onReveal,
}: {
  matching: readonly number[] | undefined
  picked: number | null
  decided: ReadonlyMap<number, readonly string[]>
  ruleLabel: (rule: number) => string
  onReveal: (rule: number) => void
}) {
  if (!matching) return <div className="min-h-4" />
  const shown = picked !== null ? [picked, ...matching.filter((rule) => rule !== picked)] : matching
  if (shown.length === 0) return <span className="text-fg-secondary">{text.noMatchingRules}</span>
  return (
    <span className="flex flex-wrap items-center gap-1.5">
      {shown.map((rule) => {
        const aspects = decided.get(rule) ?? []
        const overridden = aspects.length === 0 && rule !== picked
        return (
          <button
            key={rule}
            type="button"
            data-tooltip={overridden ? text.overridden : undefined}
            className={`flex items-center gap-1 rounded-sm border border-line bg-input px-1.5 py-0.5 transition-colors hover:border-line-strong hover:text-fg focus-visible:outline-2 focus-visible:outline-accent ${overridden ? "text-fg-muted" : "text-fg-secondary"}`}
            onClick={() => onReveal(rule)}
          >
            <span className="max-w-64 truncate">{ruleLabel(rule)}</span>
            {rule === picked && <span className="text-fg-muted">{strings.preview.destinationFrom(text.applied)}</span>}
            {aspects.length > 0 && <span className="text-fg-muted">{text.decides(aspects)}</span>}
          </button>
        )
      })}
    </span>
  )
}

/** Read As: the values each condition compares, so a rule can be written without guessing. */
function ReadAs({ trial, presetName }: { trial: RuleTrial; presetName: string | undefined }) {
  const fileTypes = useFileTypes()
  const shownValue = (field: string, value: string) =>
    field === "kind"
      ? typeName(fileTypes, value, value)
      : field === "source"
        ? (strings.rules.sources[value as keyof typeof strings.rules.sources] ?? value)
        : field === "preset"
          ? (presetName ?? value)
          : value
  return (
    <div className="flex flex-col gap-2 border-t border-line pt-3">
      <div>
        <h3 className="text-sm font-semibold">{text.readAs}</h3>
        <p className="text-xs text-fg-muted">{text.readAsHint}</p>
      </div>
      <dl className="grid grid-cols-[auto_minmax(0,1fr)] items-baseline gap-x-4 gap-y-1.5 text-xs">
        {trial.values.map(({ field, values }) => (
          <Row key={field} label={strings.rules.fields[field]}>
            <ValueChips values={values.map((value) => shownValue(field, value))} />
          </Row>
        ))}
        {trial.size !== null && (
          <Row label={strings.rules.fields.size}>
            <ValueChips values={[formatBytes(trial.size)]} />
          </Row>
        )}
      </dl>
    </div>
  )
}

/** A field's values side by side, each selectable for copying into a condition. */
function ValueChips({ values }: { values: readonly string[] }) {
  return (
    <span className="flex min-w-0 flex-wrap gap-1">
      {values.map((value) => (
        <span
          key={value}
          className="max-w-full truncate rounded-sm border border-line bg-input px-1.5 py-0.5 text-fg-secondary select-text"
          data-tooltip={value}
        >
          {value}
        </span>
      ))}
    </span>
  )
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <>
      <dt className="font-medium text-fg-secondary">{label}</dt>
      <dd className="min-w-0">{children}</dd>
    </>
  )
}
