import { useState } from "react"
import { Folder, FolderPen, FolderTree, RefreshCw, Undo2, X } from "lucide-react"
import { cancelPendingPrefetch, pickFolder, prefetchPendingLinks, setPendingFolders, setPendingPresets, setPendingRules } from "../api"
import type { PendingLink } from "../bindings/PendingLink"
import type { PresetsOverview } from "../bindings/PresetsOverview"
import { describeDownloadError, type ErrorDescription } from "../errors"
import {
  BATCH_DEFAULT_PRESET,
  BATCH_MIXED_PRESET,
  summarizePendingBatch,
} from "../pendingBatch"
import { useFolderRules, useRuleLabel } from "../queries"
import { ruleChoices } from "../ruleChoices"
import { strings } from "../strings"
import { Button } from "./Button"
import { Card } from "./Card"
import { SelectInput } from "./Field"
import { IconButton } from "./IconButton"
import { MenuButton } from "./MenuButton"
import { StatusMessage } from "./StatusMessage"

interface PendingBatchPanelProps {
  selected: readonly PendingLink[]
  presets: PresetsOverview | undefined
  busy: boolean
  onClearSelection: () => void
}

/**
 * The details panel along the bottom of Pending (`DetailsDock`) when two or more links are ticked and no single
 * item is opened: applies rules, folders, and video presets atomically across all eligible selected links.
 */
export function PendingBatchPanel({ selected, presets, busy, onClearSelection }: PendingBatchPanelProps) {
  const { data: rules } = useFolderRules()
  const ruleLabel = useRuleLabel()
  const [actionBusy, setActionBusy] = useState(false)
  const [actionError, setActionError] = useState<ErrorDescription | null>(null)
  const summary = summarizePendingBatch(selected, rules, presets)
  const disabled = busy || actionBusy

  async function runBulk(action: () => Promise<void>) {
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

  const eligibleIds = summary.eligible.map((link) => link.id)
  const videoIds = summary.videos.map((link) => link.id)
  const hasProfileActions =
    summary.unfetchedProfiles.length > 0 || summary.fetchedProfiles.length > 0 || summary.activePrefetches.length > 0

  const applyRule = (ruleId: string | null) => {
    if (eligibleIds.length === 0) return
    void runBulk(() => setPendingRules(eligibleIds, ruleId))
  }

  const applyFolder = (folder: string | null) => {
    if (eligibleIds.length === 0) return
    void runBulk(() => setPendingFolders(eligibleIds, folder))
  }

  const chooseFolder = async () => {
    const folder = await pickFolder(strings.pending.batch.chooseFolderTitle(eligibleIds.length))
    if (folder) applyFolder(folder)
  }

  const sharedRuleNumber =
    summary.sharedRuleId && rules ? rules.findIndex((rule) => rule.id === summary.sharedRuleId) + 1 : 0
  const ruleNote =
    sharedRuleNumber > 0
      ? strings.preview.destinationSources.pickedRule(ruleLabel(sharedRuleNumber))
      : summary.withPickedRuleCount > 0
        ? strings.pending.batch.mixedRules(summary.withPickedRuleCount, summary.eligible.length)
        : null
  const folderNote = summary.sharedFolder
    ? summary.sharedFolder
    : summary.withCustomFolderCount > 0
      ? strings.pending.batch.mixedFolders(summary.withCustomFolderCount, summary.eligible.length)
      : null

  return (
    <Card className="flex flex-col gap-2 p-3">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <div className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
            <p className="font-medium tabular-nums">{strings.pending.batch.selected(summary.total)}</p>
            {summary.eligible.length === 0 && !hasProfileActions ? (
              <span className="text-xs text-fg-muted">{strings.pending.batch.noneEligible}</span>
            ) : (
              summary.eligible.length > 0 &&
              summary.eligible.length < summary.total && (
                <span className="text-xs text-fg-muted tabular-nums">
                  {strings.pending.batch.appliesTo(summary.eligible.length, summary.total)}
                </span>
              )
            )}
          </div>
          {summary.eligible.length > 0 && (ruleNote || folderNote) && (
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
          {summary.eligible.length > 0 && (
            <>
              {rules && rules.length > 0 && (
                <div className="flex items-center gap-0.5">
                  <MenuButton
                    label={strings.preview.applyRule}
                    icon={FolderTree}
                    variant="secondary"
                    showLabel
                    items={ruleChoices(rules, ruleLabel, applyRule)}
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
              {summary.videos.length > 0 && (
                <label
                  className="flex items-center gap-2 text-xs text-fg-secondary"
                  data-tooltip={strings.pending.batch.presetHint}
                >
                  {summary.videos.length < summary.total
                    ? strings.pending.batch.presetForVideos(summary.videos.length)
                    : strings.pending.preset}
                  <SelectInput
                    aria-label={strings.pending.preset}
                    value={summary.presetValue}
                    disabled={disabled || !presets}
                    onChange={(event) => {
                      const chosen = event.target.value
                      if (chosen === BATCH_MIXED_PRESET) return
                      void runBulk(() =>
                        setPendingPresets(videoIds, chosen === BATCH_DEFAULT_PRESET ? null : chosen),
                      )
                    }}
                  >
                    {summary.presetValue === BATCH_MIXED_PRESET && (
                      <option value={BATCH_MIXED_PRESET} disabled>
                        {strings.pending.batch.mixedPreset}
                      </option>
                    )}
                    <option value={BATCH_DEFAULT_PRESET}>{strings.pending.defaultPreset}</option>
                    {presets?.presets.map((preset) => (
                      <option key={preset.id} value={preset.id}>
                        {preset.name}
                      </option>
                    ))}
                  </SelectInput>
                </label>
              )}
            </>
          )}
          {summary.unfetchedProfiles.length > 0 && (
            <Button
              variant="secondary"
              disabled={disabled}
              onClick={() =>
                void runBulk(() =>
                  prefetchPendingLinks(
                    summary.unfetchedProfiles.map((link) => link.id),
                    false,
                  ).then(() => undefined),
                )
              }
            >
              <RefreshCw size={16} aria-hidden />
              {summary.unfetchedProfiles.length === summary.total
                ? strings.pending.batch.prefetch
                : strings.pending.batches.prefetch(summary.unfetchedProfiles.length)}
            </Button>
          )}
          {summary.fetchedProfiles.length > 0 && (
            <Button
              variant="secondary"
              disabled={disabled}
              onClick={() =>
                void runBulk(() =>
                  prefetchPendingLinks(
                    summary.fetchedProfiles.map((link) => link.id),
                    true,
                  ).then(() => undefined),
                )
              }
            >
              <RefreshCw size={16} aria-hidden />
              {summary.fetchedProfiles.length === summary.total
                ? strings.pending.batch.refetch
                : strings.pending.batches.refetch(summary.fetchedProfiles.length)}
            </Button>
          )}
          {summary.activePrefetches.length > 0 && (
            <Button
              variant="secondary"
              disabled={disabled}
              onClick={() =>
                void runBulk(() => cancelPendingPrefetch(summary.activePrefetches.map((link) => link.id)))
              }
            >
              <X size={16} aria-hidden />
              {strings.pending.batch.cancelPrefetch}
            </Button>
          )}
          <Button variant="ghost" disabled={disabled} onClick={onClearSelection}>
            <X size={16} aria-hidden />
            {strings.pending.batch.clearSelection}
          </Button>
        </div>
      </div>
      {actionError && <StatusMessage tone="danger" {...actionError} />}
    </Card>
  )
}
