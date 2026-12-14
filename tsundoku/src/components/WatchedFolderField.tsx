import { useRef, useState } from "react"
import { ArrowRight, Folder } from "lucide-react"
import { pickFolder } from "../api"
import type { DestinationSource } from "../bindings/DestinationSource"
import type { VideoInfo } from "../bindings/VideoInfo"
import { watchedFolderPlaceholders } from "../placeholders"
import { useRuleLabel, useWatchedFolderPreview } from "../queries"
import { strings } from "../strings"
import { useDebouncedValue } from "../useDebouncedValue"
import { formatWatchedPreviewTooltip } from "../watchedSources"
import { Button } from "./Button"
import { Field, TextInput } from "./Field"
import { IconButton } from "./IconButton"
import { PlaceholderButtons } from "./PlaceholderButtons"

const text = strings.watched

interface WatchedFolderFieldProps {
  id: string
  siteName: string
  sourceId: number | null
  sampleVideos?: readonly VideoInfo[]
  refreshKey?: number | null
  value: string
  presetId: string | null
  disabled?: boolean
  onChange: (value: string) => void
}

/**
 * Watched source Save In field shared by WatchForm and Watched Edit: text input + Choose Folder…, site-filtered
 * placeholder insert buttons, and a live real-item folder preview (showing Rules when empty) with item cycling.
 */
export function WatchedFolderField({
  id,
  siteName,
  sourceId,
  sampleVideos = [],
  refreshKey = null,
  value,
  presetId,
  disabled = false,
  onChange,
}: WatchedFolderFieldProps) {
  const input = useRef<HTMLInputElement>(null)
  const ruleLabel = useRuleLabel()
  const [sampleState, setSampleState] = useState<{ forSourceId: number | null; index: number }>({
    forSourceId: sourceId,
    index: 0,
  })
  const sampleIndex = sampleState.forSourceId === sourceId ? sampleState.index : 0

  const debouncedValue = useDebouncedValue(value, 100)
  const sampleVideo =
    sourceId === null && sampleVideos.length > 0 ? sampleVideos[sampleIndex % sampleVideos.length] : null
  const { data: preview } = useWatchedFolderPreview({
    sourceId,
    sampleVideo,
    sampleIndex,
    folder: debouncedValue,
    presetId,
    refreshKey,
  })

  const totalSamples = sourceId === null ? sampleVideos.length : (preview?.sampleCount ?? 0)
  const displayIndex =
    totalSamples > 0
      ? sourceId === null
        ? sampleIndex % totalSamples
        : (preview?.sampleIndex ?? sampleIndex % totalSamples)
      : 0

  async function chooseFolder() {
    const chosen = await pickFolder(text.chooseFolderTitle)
    if (chosen) onChange(chosen)
  }

  const placeholders = watchedFolderPlaceholders(siteName)
  const sourceLabel = preview ? destinationSourceLabel(preview.destination.source, ruleLabel) : null

  return (
    <Field label={text.saveIn} hint={text.saveInHint} htmlFor={id}>
      <div className="flex flex-col gap-2">
        <div className="flex gap-2">
          <TextInput
            ref={input}
            id={id}
            className="flex-1 font-mono"
            placeholder={text.rulesDecide}
            value={value}
            disabled={disabled}
            onChange={(event) => onChange(event.target.value)}
          />
          <Button tabIndex={-1} disabled={disabled} onClick={() => void chooseFolder()}>
            {text.chooseFolder}
          </Button>
        </div>
        <PlaceholderButtons
          input={input}
          value={value}
          placeholders={placeholders}
          hints={strings.rules.placeholderHints}
          disabled={disabled}
          onChange={onChange}
        />
        {preview && (
          <div className="flex min-w-0 items-center gap-1.5 text-xs text-fg-muted">
            <Folder size={14} className="shrink-0 text-fg-secondary" aria-hidden />
            <span
              className="min-w-0 flex-1 truncate"
              data-tooltip={formatWatchedPreviewTooltip(
                preview.destination.folder,
                preview.sampleTitle,
                preview.sampleUploader,
                preview.sampleAccount,
              )}
            >
              {text.previewExample}{" "}
              <span className="font-mono text-fg-secondary select-text">{preview.destination.folder}</span>
            </span>
            {sourceLabel && <span className="shrink-0 text-fg-muted">{strings.preview.destinationFrom(sourceLabel)}</span>}
            {totalSamples > 1 && (
              <span className="-my-1.5 flex shrink-0 items-center">
                <IconButton
                  label={text.previewNextItem(displayIndex + 1, totalSamples)}
                  icon={ArrowRight}
                  tabIndex={-1}
                  disabled={disabled}
                  onClick={() => setSampleState({ forSourceId: sourceId, index: (sampleIndex + 1) % totalSamples })}
                />
              </span>
            )}
          </div>
        )}
      </div>
    </Field>
  )
}

function destinationSourceLabel(source: DestinationSource, ruleLabel: (number: number) => string): string | null {
  const labels = strings.preview.destinationSources
  switch (source.kind) {
    case "rule":
      return labels.rule(ruleLabel(source.number))
    case "preset":
      return labels.preset
    case "downloadFolder":
      return labels.downloadFolder
    case "package":
      return labels.package(source.name)
    case "chosen":
      return null
  }
}
