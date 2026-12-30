import { WizardStepper } from "@fuzen/ui/react"
import { useLayoutEffect, useRef, useState, type ReactNode } from "react"
import { useQueryClient } from "@tanstack/react-query"
import { ClipboardPaste, FolderDown, HardDrive, Settings, Wrench, type LucideIcon } from "lucide-react"
import { TitleBar } from "@fuzen/ui/tauri/react"
import { cancelToolOperation, chooseToolCopy, installTool, pickFolder, queryKeys, saveFirstRunChoices } from "../api"
import type { DownloadFolderChoice } from "../bindings/DownloadFolderChoice"
import type { FirstRunOptions } from "../bindings/FirstRunOptions"
import type { FoundCopy } from "../bindings/FoundCopy"
import type { ToolCaches } from "../bindings/ToolCaches"
import type { ToolId } from "../bindings/ToolId"
import type { ToolStatus } from "../bindings/ToolStatus"
import { AppTitle } from "../components/AppTitle"
import { Button } from "../components/Button"
import { Card } from "../components/Card"
import { ChoiceOption } from "../components/ChoiceOption"
import { LongPathsFirstRunCard } from "../components/LongPathsControl"
import { StatusMessage } from "../components/StatusMessage"
import { IconHeading, ToolHeading } from "../components/ToolHeading"
import { ToolStageProgress } from "../components/ToolStageProgress"
import { formatBytes } from "../format"
import { useDetectedTools, useFinishSetup, useFirstRunOptions, useToolDownloads } from "../queries"
import { strings } from "../strings"
import { describeDownloadError, describeToolError, isCancelled, type ErrorDescription } from "../errors"
import { optionalTools, setupToolOrder } from "../toolInfo"
import { useToolStage } from "../toolProgress"
import { ExtrasScreen } from "./SetupExtras"
import { SetupScreen } from "./SetupScreen"

/** For a tool found on this PC: use that copy, or download Tsundoku's own anyway. */
type Choice = "existing" | "download"

type Outcome = { state: "ready"; status: ToolStatus } | { state: "failed"; error: unknown }

/** The setup's steps, in order. */
const STEPS = ["folders", "tools", "extras", "ready"] as const

type Step = (typeof STEPS)[number]

/**
 * The first-run setup, until yt-dlp and ffmpeg are set up, in four steps with their progress. On a new install it first
 * asks where the tools, their caches and downloads go (`ChoicesScreen`), then sets up the tools (`ToolsScreen`), offers
 * the extras (`ExtrasScreen`) and ends (`ReadyScreen`). A restart after the tools opens the app: the extras are in
 * Settings too.
 */
export function SetupView() {
  const queryClient = useQueryClient()
  const { data: options } = useFirstRunOptions()
  const finishSetup = useFinishSetup()
  /** The step past the tools, which nothing saved says. */
  const [later, setLater] = useState<"extras" | "ready" | null>(null)
  const step: Step = later ?? (options && !options.needed ? "tools" : "folders")
  const page = useRef<HTMLElement>(null)
  // Each step starts at its top.
  useLayoutEffect(() => {
    page.current?.scrollTo(0, 0)
  }, [step])

  const showChoices = () =>
    options && queryClient.setQueryData<FirstRunOptions>(queryKeys.firstRunOptions, { ...options, needed: true })

  return (
    <div className="flex h-full flex-col">
      <TitleBar left={<AppTitle />} />
      <main ref={page} className="min-h-0 flex-1 overflow-auto border-t border-line bg-surface">
        <div className="mx-auto max-w-2xl px-6 py-8">
          <WizardStepper
            aria-label={strings.setup.stepsLabel}
            pace="onboarding"
            steps={STEPS.map((id) => ({ id, label: strings.setup.steps[id] }))}
            activeIndex={STEPS.indexOf(step)}
          >
            {step === "extras" ? (
              <ExtrasScreen onNext={() => setLater("ready")} />
            ) : step === "ready" ? (
              <ReadyScreen onBack={() => setLater("extras")} onFinish={finishSetup} />
            ) : !options ? (
              <SetupScreen title={strings.setup.choicesTitle} body={strings.setup.choicesBody} />
            ) : step === "folders" ? (
              <ChoicesScreen options={options} />
            ) : (
              <ToolsScreen onBack={showChoices} onNext={() => setLater("extras")} />
            )}
          </WizardStepper>
        </div>
      </main>
    </div>
  )
}

/** The last step: Tsundoku is ready, and where to change what was picked. */
function ReadyScreen({ onBack, onFinish }: { onBack: () => void; onFinish: () => void }) {
  const text = strings.setup.ready
  return (
    <SetupScreen
      title={text.title}
      body={text.body}
      footer={
        <>
          <Button variant="ghost" onClick={onBack}>
            {strings.setup.back}
          </Button>
          <Button variant="primary" onClick={onFinish}>
            {text.start}
          </Button>
        </>
      }
    >
      <Card className="flex flex-col gap-4 p-4">
        <IconHeading icon={ClipboardPaste} title={text.addTitle} description={text.addBody} />
        <IconHeading icon={Settings} title={text.settingsTitle} description={text.settingsBody} />
      </Card>
    </SetupScreen>
  )
}

/**
 * Where the tools go (Tsundoku's data folder unless another is picked), where they keep their caches, and where
 * downloads go. The last two start unpicked, so nothing lands anywhere the user didn't choose.
 */
function ChoicesScreen({ options }: { options: FirstRunOptions }) {
  const queryClient = useQueryClient()
  const text = strings.setup
  // What was saved before, when the tools screen's Back (or a restart before the tools were set up) led back here.
  const { chosen, installedToolsFolder } = options
  // A portable copy uses an installed Tsundoku's tools when they're there, unless something else was picked.
  const firstToolsFolder = chosen ? chosen.toolsFolder : options.installedToolsFound ? installedToolsFolder : null
  /** A folder for the tools (AppData's or a picked one), or null for the data folder. */
  const [toolsFolder, setToolsFolder] = useState<string | null>(firstToolsFolder)
  const inAppData = installedToolsFolder !== null && toolsFolder === installedToolsFolder
  const pickedToolsFolder = toolsFolder !== null && !inAppData ? toolsFolder : null
  const [caches, setCaches] = useState<ToolCaches | null>(chosen?.caches ?? null)
  const [downloadFolder, setDownloadFolder] = useState<DownloadFolderChoice | null>(chosen?.downloadFolder ?? null)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<ErrorDescription | null>(null)
  const chosenDownloadFolder = downloadFolder?.kind === "chosen" ? downloadFolder.path : null

  async function chooseToolsFolder() {
    const chosen = await pickFolder(text.toolsFolderTitle)
    if (chosen) setToolsFolder(chosen)
  }

  async function chooseDownloadFolder() {
    const chosen = await pickFolder(text.downloadFolderTitle)
    if (chosen) setDownloadFolder({ kind: "chosen", path: chosen })
  }

  async function save() {
    if (caches === null || downloadFolder === null) return
    setSaving(true)
    setError(null)
    try {
      const saved = { toolsFolder, caches, downloadFolder }
      await saveFirstRunChoices(saved)
      // The tools are looked for again, in the folder picked for them.
      queryClient.removeQueries({ queryKey: queryKeys.detectedTools })
      queryClient.setQueryData<FirstRunOptions>(queryKeys.firstRunOptions, { ...options, needed: false, chosen: saved })
    } catch (caught) {
      setError(describeDownloadError(caught))
      setSaving(false)
    }
  }

  return (
    <SetupScreen
      title={text.choicesTitle}
      body={text.choicesBody}
      footer={
        <Button
          variant="primary"
          loading={saving}
          disabled={caches === null || downloadFolder === null}
          onClick={() => void save()}
        >
          {text.continue}
        </Button>
      }
    >
      <ChoiceCard icon={Wrench} title={text.toolsFolder} description={text.toolsFolderHint}>
        <ChoiceOption
          name="setup-tools-folder"
          checked={toolsFolder === null}
          onSelect={() => setToolsFolder(null)}
          label={text.toolsInDataFolder}
          detail={options.toolsFolder}
        />
        {installedToolsFolder !== null && (
          <ChoiceOption
            name="setup-tools-folder"
            checked={inAppData}
            onSelect={() => setToolsFolder(installedToolsFolder)}
            label={text.toolsInAppData}
            detail={text.toolsInAppDataDetail(installedToolsFolder, options.installedToolsFound)}
          />
        )}
        <ChoiceOption
          name="setup-tools-folder"
          checked={pickedToolsFolder !== null}
          onSelect={() => void chooseToolsFolder()}
          label={text.chooseFolder}
          detail={pickedToolsFolder ?? text.noFolderChosen}
        />
      </ChoiceCard>
      <ChoiceCard icon={HardDrive} title={text.caches} description={text.cachesHint}>
        <ChoiceOption
          name="setup-caches"
          checked={caches === "dataFolder"}
          onSelect={() => setCaches("dataFolder")}
          label={text.cachesInDataFolder}
          detail={options.cacheFolder}
        />
        <ChoiceOption
          name="setup-caches"
          checked={caches === "usualFolders"}
          onSelect={() => setCaches("usualFolders")}
          label={text.cachesInUsualFolders}
          detail={text.cachesUsualDetail}
        />
      </ChoiceCard>
      <ChoiceCard icon={FolderDown} title={text.downloadFolder} description={text.downloadFolderHint}>
        {options.besideAppFolder !== null && (
          <ChoiceOption
            name="setup-download-folder"
            checked={downloadFolder?.kind === "besideApp"}
            onSelect={() => setDownloadFolder({ kind: "besideApp" })}
            label={text.besideApp}
            detail={text.besideAppDetail(options.besideAppFolder)}
          />
        )}
        <ChoiceOption
          name="setup-download-folder"
          checked={downloadFolder?.kind === "default"}
          onSelect={() => setDownloadFolder({ kind: "default" })}
          label={text.inDownloads}
          detail={options.defaultDownloadFolder}
        />
        <ChoiceOption
          name="setup-download-folder"
          checked={chosenDownloadFolder !== null}
          onSelect={() => void chooseDownloadFolder()}
          label={text.chooseFolder}
          detail={chosenDownloadFolder ?? text.noFolderChosen}
        />
      </ChoiceCard>
      <LongPathsFirstRunCard />
      {error && <StatusMessage tone="danger" {...error} />}
    </SetupScreen>
  )
}

interface ChoiceCardProps {
  icon: LucideIcon
  title: string
  description: string
  /** Its options (`ChoiceOption`). */
  children: ReactNode
}

function ChoiceCard({ icon, title, description, children }: ChoiceCardProps) {
  return (
    <Card className="relative flex flex-col gap-3 p-4">
      <IconHeading icon={icon} title={title} description={description} />
      {/* min-w-0: a fieldset is at least as wide as its content by default, so a long path would overflow the card. */}
      <fieldset className="flex min-w-0 flex-col gap-1">
        <legend className="sr-only">{title}</legend>
        {children}
      </fieldset>
    </Card>
  )
}

/**
 * The tools: each one found on this PC can be used as it is or downloaded fresh; missing ones are downloaded. Deno can
 * be left out if its download fails. Back returns to the choices until a tool is set up.
 */
function ToolsScreen({ onBack, onNext }: { onBack: () => void; onNext: () => void }) {
  const detected = useDetectedTools()
  const downloads = useToolDownloads()
  const [choices, setChoices] = useState<Partial<Record<ToolId, Choice>>>({})
  const [outcomes, setOutcomes] = useState<Partial<Record<ToolId, Outcome>>>({})
  const [working, setWorking] = useState(false)

  const foundCopy = (id: ToolId) => detected.data?.find((tool) => tool.id === id)?.found ?? null
  const choiceFor = (id: ToolId): Choice => choices[id] ?? (foundCopy(id) ? "existing" : "download")
  const downloadSize = (id: ToolId) => {
    const size = downloads.data?.find((download) => download.id === id)?.size
    return size === undefined || size === null ? null : formatBytes(size)
  }

  const remaining = setupToolOrder.filter((id) => outcomes[id]?.state !== "ready")
  const hasFailures = remaining.some((id) => outcomes[id]?.state === "failed")
  // Videos download without Deno or gallery-dl, so failing to set them up needn't hold the app back.
  const onlyOptionalFailed = hasFailures && remaining.every((id) => optionalTools.includes(id))
  const anyReady = remaining.length < setupToolOrder.length
  const primaryLabel = hasFailures
    ? strings.setup.tryAgain
    : remaining.some((id) => choiceFor(id) === "download")
      ? strings.setup.downloadAndContinue
      : strings.setup.continue

  /** Sets up every tool not ready yet, all at once. Each card shows its outcome as soon as its tool is done. */
  async function setUp() {
    setWorking(true)
    const settled = await Promise.all(
      remaining.map(async (id): Promise<[ToolId, Outcome | undefined]> => {
        const copy = foundCopy(id)
        let outcome: Outcome | undefined
        try {
          const status = await (choiceFor(id) === "existing" && copy ? chooseToolCopy(id, copy.path) : installTool(id))
          outcome = { state: "ready", status }
        } catch (error) {
          // A cancelled tool goes back to its choices, with no error.
          outcome = isCancelled(error) ? undefined : { state: "failed", error }
        }
        setOutcomes((current) => ({ ...current, [id]: outcome }))
        return [id, outcome]
      }),
    )
    setWorking(false)
    const latest = new Map(settled)
    const outcomeOf = (id: ToolId) => (latest.has(id) ? latest.get(id) : outcomes[id])
    if (setupToolOrder.every((id) => outcomeOf(id)?.state === "ready")) onNext()
  }

  function cancel() {
    for (const id of remaining) void cancelToolOperation(id)
  }

  return (
    <SetupScreen
      title={strings.setup.title}
      body={strings.setup.body}
      footer={
        <>
          {working ? (
            <Button onClick={cancel}>{strings.setup.cancel}</Button>
          ) : (
            <>
              {!anyReady && (
                <Button variant="ghost" onClick={onBack}>
                  {strings.setup.back}
                </Button>
              )}
              {onlyOptionalFailed && (
                <Button variant="ghost" onClick={onNext}>
                  {remaining.length === 1
                    ? strings.setup.continueWithout(strings.tools.names[remaining[0]])
                    : strings.setup.continueWithoutThem}
                </Button>
              )}
            </>
          )}
          <Button variant="primary" loading={working} disabled={detected.isPending} onClick={() => void setUp()}>
            {primaryLabel}
          </Button>
        </>
      }
    >
      {detected.isPending ? (
        <p className="text-fg-muted">{strings.setup.lookingForTools}</p>
      ) : (
        setupToolOrder.map((id) => (
          <SetupToolCard
            key={id}
            id={id}
            found={foundCopy(id)}
            size={downloadSize(id)}
            choice={choiceFor(id)}
            onChoose={(choice) => setChoices((current) => ({ ...current, [id]: choice }))}
            outcome={outcomes[id]}
            working={working}
          />
        ))
      )}
    </SetupScreen>
  )
}

interface SetupToolCardProps {
  id: ToolId
  found: FoundCopy | null
  /** The download's size, formatted, when GitHub could be asked. */
  size: string | null
  choice: Choice
  onChoose: (choice: Choice) => void
  outcome?: Outcome
  working: boolean
}

function SetupToolCard({ id, found, size, choice, onChoose, outcome, working }: SetupToolCardProps) {
  const stage = useToolStage(id)
  return (
    <Card className="relative flex flex-col gap-3 p-4">
      <ToolHeading id={id} />
      {outcome?.state === "ready" ? (
        <StatusMessage tone="success" message={strings.setup.toolReady(outcome.status.version)} />
      ) : stage ? (
        <ToolStageProgress stage={stage} />
      ) : found ? (
        // min-w-0: a fieldset is at least as wide as its content by default, so a long path would overflow the card.
        <fieldset disabled={working} className="flex min-w-0 flex-col gap-1">
          <legend className="sr-only">{strings.tools.names[id]}</legend>
          <ChoiceOption
            name={`setup-${id}`}
            checked={choice === "existing"}
            onSelect={() => onChoose("existing")}
            label={strings.setup.useThisCopy}
            detail={strings.setup.foundDetail(found.version, found.path)}
          />
          <ChoiceOption
            name={`setup-${id}`}
            checked={choice === "download"}
            onSelect={() => onChoose("download")}
            label={strings.setup.downloadFresh}
            detail={strings.setup.downloadDetail(size, strings.tools.hosts[id])}
          />
        </fieldset>
      ) : (
        <p className="text-fg-secondary">{strings.setup.notFound(size)}</p>
      )}
      {outcome?.state === "failed" && <StatusMessage tone="danger" {...describeToolError(outcome.error, id)} />}
    </Card>
  )
}
