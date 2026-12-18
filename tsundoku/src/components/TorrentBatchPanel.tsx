import { useRef, useState } from "react"
import {
  CircleStop,
  Download,
  Folder,
  FolderPen,
  FolderTree,
  Pause,
  Play,
  RefreshCw,
  Trash2,
  Undo2,
  X,
  type LucideIcon,
} from "lucide-react"
import {
  pickFolder,
  resumeSeedingTorrents,
  resumeTorrents,
  setTorrentFolders,
  setTorrentRules,
  startTorrents,
  stopSeedingTorrents,
  stopTorrents,
  tryTorrentsAgain,
} from "../api"
import type { Torrent } from "../bindings/Torrent"
import { describeDownloadError, type ErrorDescription } from "../errors"
import { useFolderRules, useRuleLabel } from "../queries"
import { ruleChoices } from "../ruleChoices"
import { strings } from "../strings"
import { summarizeTorrentBatch } from "../torrentBatch"
import { confirmTargetForIds, useTwoStepConfirm } from "../twoStepConfirm"
import { Button } from "./Button"
import { Card } from "./Card"
import { IconButton } from "./IconButton"
import { MenuButton } from "./MenuButton"
import { StatusMessage } from "./StatusMessage"
import { Tooltip } from "./Tooltip"

interface TorrentBatchPanelProps {
  selected: readonly Torrent[]
  busy: boolean
  startBlocked?: boolean
  onRemoveKeepingFiles: (ids: number[]) => Promise<void>
  onRemoveWithFiles: (torrents: readonly Torrent[]) => Promise<void>
  onClearSelection: () => void
}

/**
 * Bottom panel (`DetailsDock`) when two or more torrents are ticked and no single torrent's details are open:
 * applies rules, folders, lifecycle transitions, and removals across eligible selected torrents.
 */
export function TorrentBatchPanel({
  selected,
  busy,
  startBlocked = false,
  onRemoveKeepingFiles,
  onRemoveWithFiles,
  onClearSelection,
}: TorrentBatchPanelProps) {
  const { data: rules } = useFolderRules()
  const ruleLabel = useRuleLabel()
  const [actionBusy, setActionBusy] = useState(false)
  const [actionError, setActionError] = useState<ErrorDescription | null>(null)
  const removeButtonRef = useRef<HTMLButtonElement>(null)
  const summary = summarizeTorrentBatch(selected, rules)
  const disabled = busy || actionBusy

  const removeConfirm = useTwoStepConfirm({
    targetKey: confirmTargetForIds(summary.allIds),
    enabled: summary.allIds.length > 0 && !disabled,
    containerRef: removeButtonRef,
  })

  async function runBulk(action: () => Promise<unknown>) {
    setActionBusy(true)
    setActionError(null)
    try {
      await action()
    } catch (caught) {
      setActionError(describeDownloadError(caught))
    } finally {
      setActionBusy(false)
    }
  }

  const eligibleIds = summary.eligiblePlacement.map((torrent) => torrent.id)
  const applyRule = (ruleId: string | null) => {
    if (eligibleIds.length === 0) return
    void runBulk(() => setTorrentRules(eligibleIds, ruleId))
  }
  const applyFolder = (folder: string | null) => {
    if (eligibleIds.length === 0) return
    void runBulk(() => setTorrentFolders(eligibleIds, folder))
  }
  const chooseFolder = async () => {
    const folder = await pickFolder(
      strings.torrents.batch.chooseFolderTitle(eligibleIds.length),
      summary.sharedFolder ?? undefined,
    )
    if (folder) applyFolder(folder)
  }

  const sharedRuleNumber =
    summary.sharedRuleId && rules ? rules.findIndex((rule) => rule.id === summary.sharedRuleId) + 1 : 0
  const ruleNote =
    sharedRuleNumber > 0
      ? strings.preview.destinationSources.pickedRule(ruleLabel(sharedRuleNumber))
      : summary.withPickedRuleCount > 0
        ? strings.torrents.batch.mixedRules(summary.withPickedRuleCount, summary.eligiblePlacement.length)
        : null
  const folderNote = summary.sharedFolder
    ? summary.sharedFolder
    : summary.withCustomFolderCount > 0
      ? strings.torrents.batch.mixedFolders(summary.withCustomFolderCount, summary.eligiblePlacement.length)
      : null

  const text = strings.torrents
  const lifecycleButtons: {
    key: string
    label: string
    icon: LucideIcon
    ids: number[]
    run: (ids: number[]) => Promise<number>
  }[] = [
    { key: "start", label: text.start, icon: Download, ids: summary.startable.map((t) => t.id), run: startTorrents },
    { key: "pause", label: text.pause, icon: Pause, ids: summary.pausable.map((t) => t.id), run: stopTorrents },
    { key: "resume", label: text.resume, icon: Play, ids: summary.resumable.map((t) => t.id), run: resumeTorrents },
    {
      key: "stopSeeding",
      label: text.stopSeeding,
      icon: CircleStop,
      ids: summary.seedingStoppable.map((t) => t.id),
      run: stopSeedingTorrents,
    },
    {
      key: "resumeSeeding",
      label: text.resumeSeeding,
      icon: Play,
      ids: summary.seedingResumable.map((t) => t.id),
      run: resumeSeedingTorrents,
    },
    {
      key: "tryAgain",
      label: text.tryAgain,
      icon: RefreshCw,
      ids: summary.retryable.map((t) => t.id),
      run: tryTorrentsAgain,
    },
  ]

  const confirmRemoveLabel = text.confirmRemove(summary.allIds.length)
  const removeLabel = summary.started.length > 0 ? text.removeKeepingFiles : text.remove

  return (
    <Card className="flex flex-col gap-2 p-3">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <div className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
            <p className="font-medium tabular-nums">{text.batch.selected(summary.total)}</p>
            {summary.eligiblePlacement.length === 0 ? (
              <span className="text-xs text-fg-muted">{text.batch.noneEligible}</span>
            ) : (
              summary.eligiblePlacement.length < summary.total && (
                <span className="text-xs text-fg-muted tabular-nums">
                  {text.batch.appliesTo(summary.eligiblePlacement.length, summary.total)}
                </span>
              )
            )}
          </div>
          {summary.eligiblePlacement.length > 0 && (ruleNote || folderNote) && (
            <div className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5 text-xs text-fg-secondary">
              {ruleNote && <span className="shrink-0">{ruleNote}</span>}
              {ruleNote && folderNote && <span className="text-fg-muted">·</span>}
              {folderNote && (
                <span
                  className="inline-flex min-w-0 items-center gap-1"
                  data-tooltip={summary.sharedFolder ? strings.preview.savesIn(summary.sharedFolder) : undefined}
                >
                  <Folder size={12} className="shrink-0 text-fg-muted" aria-hidden />
                  <span className="truncate">{folderNote}</span>
                </span>
              )}
            </div>
          )}
        </div>
        <div className="flex shrink-0 flex-wrap items-center justify-end gap-2">
          {lifecycleButtons.map(({ key, label, icon: Icon, ids, run }) => {
            if (ids.length === 0) return null
            const isBlocked = key === "start" && startBlocked
            const button = (
              <Button variant="secondary" disabled={disabled || isBlocked} onClick={() => void runBulk(() => run(ids))}>
                <Icon size={16} aria-hidden />
                {ids.length < summary.total ? text.batch.partialAction(label, ids.length) : label}
              </Button>
            )
            return isBlocked ? (
              <Tooltip key={key} label={text.startNeedsRoot}>
                {button}
              </Tooltip>
            ) : (
              <span key={key}>{button}</span>
            )
          })}
          {summary.eligiblePlacement.length > 0 && (
            <>
              {rules && rules.length > 0 && (
                <div className="flex items-center gap-0.5">
                  <MenuButton
                    label={strings.preview.applyRule}
                    icon={FolderTree}
                    variant="secondary"
                    showLabel
                    items={ruleChoices(rules, ruleLabel, applyRule, { prioritizeTorrents: true })}
                    disabled={disabled}
                  />
                  {summary.hasPickedRule && (
                    <IconButton
                      label={strings.preview.matchingRules}
                      icon={Undo2}
                      disabled={disabled}
                      onClick={() => applyRule(null)}
                    />
                  )}
                </div>
              )}
              <div className="flex items-center gap-0.5">
                <Button variant="secondary" disabled={disabled} onClick={() => void chooseFolder()}>
                  <FolderPen size={16} aria-hidden />
                  {strings.preview.chooseFolder}
                </Button>
                {summary.hasCustomFolder && (
                  <IconButton
                    label={strings.preview.usualFolder}
                    icon={Undo2}
                    disabled={disabled}
                    onClick={() => applyFolder(null)}
                  />
                )}
              </div>
            </>
          )}
          <Button
            ref={removeButtonRef}
            variant={removeConfirm.armed ? "dangerTint" : "ghost"}
            disabled={disabled}
            data-tooltip={removeConfirm.armed ? confirmRemoveLabel : removeLabel}
            onClick={() => removeConfirm.trigger(() => void runBulk(() => onRemoveKeepingFiles(summary.allIds)))}
          >
            <Trash2 size={16} aria-hidden />
            {removeConfirm.armed ? confirmRemoveLabel : removeLabel}
          </Button>
          {summary.started.length > 0 && (
            <Button
              variant="ghost"
              disabled={disabled}
              onClick={() => void runBulk(() => onRemoveWithFiles(selected))}
            >
              <Trash2 size={16} aria-hidden />
              {text.removeWithFiles}
            </Button>
          )}
          <Button variant="ghost" disabled={disabled} onClick={onClearSelection}>
            <X size={16} aria-hidden />
            {text.batch.clearSelection}
          </Button>
        </div>
      </div>
      {actionError && <StatusMessage tone="danger" {...actionError} />}
    </Card>
  )
}
