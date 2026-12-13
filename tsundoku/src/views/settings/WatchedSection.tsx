import type { WatchedSchedule } from "../../bindings/WatchedSchedule"
import { Card } from "../../components/Card"
import { Checkbox, Field, SelectInput } from "../../components/Field"
import { HelpMenu } from "../../components/HelpMenu"
import { Section } from "../../components/Section"
import { SegmentedControl } from "../../components/SegmentedControl"
import { StatusMessage } from "../../components/StatusMessage"
import { classes, INPUT_CLASSES } from "../../components/styles"
import { NOTHING_PAUSED } from "../../pause"
import { usePaused, useSaveWatchedOptions, useWatchedSources } from "../../queries"
import { strings } from "../../strings"
import {
  formatTimeInputValue,
  parseTimeInputValue,
  SCHEDULE_INTERVAL_HOURS,
  scheduleFromOptionValue,
  scheduleOptionValue,
  useWatchedScheduleStatus,
} from "../../watchedSchedule"
import { isSourceEffectivelyDisabled, NEW_ITEMS_STARTS } from "../../watchedSources"

const text = strings.settings
const scheduleText = text.watchedSchedule
const watchedText = strings.watched

/** Settings → Watched: whether what checks find starts ticked, and how often sources are checked automatically. */
export function WatchedSection() {
  const { options, save, error } = useSaveWatchedOptions()
  const { data: sources = [] } = useWatchedSources()
  const { data: paused = NOTHING_PAUSED } = usePaused()
  const schedule: WatchedSchedule = options?.schedule ?? { kind: "off" }
  const disabledSites = options?.disabledSites ?? []
  const eligibleSources = sources.filter((source) => !isSourceEffectivelyDisabled(source, disabledSites))
  const scheduleStatus = useWatchedScheduleStatus(schedule, eligibleSources, paused.watched)

  return (
    <Section
      title={text.watched}
      actions={
        <HelpMenu
          label={watchedText.newItemsHelp.label}
          topics={[{ title: watchedText.newItemsStart, paragraphs: watchedText.newItemsHelp.paragraphs }]}
        />
      }
    >
      <Card className="flex flex-col gap-4 p-4">
        <Field label={watchedText.newItemsStart} hint={text.newItemsStartHint}>
          <SegmentedControl
            label={watchedText.newItemsStart}
            options={NEW_ITEMS_STARTS.map((start) => ({ value: start, label: watchedText.newItemsStarts[start] }))}
            value={options?.newItemsStart ?? "unticked"}
            disabled={!options}
            onChange={(newItemsStart) => void save({ newItemsStart })}
          />
        </Field>
        <Field label={scheduleText.label} hint={scheduleText.hint}>
          <div className="flex flex-wrap items-center gap-2">
            <SelectInput
              aria-label={scheduleText.label}
              value={scheduleOptionValue(schedule)}
              disabled={!options}
              onChange={(event) => void save({ schedule: scheduleFromOptionValue(event.target.value, schedule) })}
            >
              <option value="off">{scheduleText.off}</option>
              {SCHEDULE_INTERVAL_HOURS.map((hours) => (
                <option key={hours} value={`every:${hours}`}>
                  {scheduleText.every(hours)}
                </option>
              ))}
              <option value="daily">{scheduleText.daily}</option>
            </SelectInput>
            {schedule.kind === "daily" && (
              <input
                type="time"
                aria-label={scheduleText.timeLabel}
                value={formatTimeInputValue(schedule.hour, schedule.minute)}
                disabled={!options}
                className={classes(INPUT_CLASSES, "w-auto tabular-nums")}
                onChange={(event) => {
                  const parsed = parseTimeInputValue(event.target.value)
                  if (parsed) void save({ schedule: { kind: "daily", ...parsed } })
                }}
              />
            )}
          </div>
          {scheduleStatus && (
            <p className={classes("text-xs tabular-nums", scheduleStatus.paused ? "text-warning" : "text-fg-secondary")}>
              {scheduleStatus.text}
            </p>
          )}
        </Field>
        <div className="flex flex-col gap-1">
          <Checkbox
            label={scheduleText.notifyNew}
            checked={options?.notifyNew ?? true}
            disabled={!options || schedule.kind === "off"}
            onChange={(notifyNew) => void save({ notifyNew })}
          />
          <p className="pl-6 text-xs text-fg-muted">{scheduleText.notifyNewHint}</p>
        </div>
        {error && <StatusMessage tone="danger" {...error} />}
      </Card>
    </Section>
  )
}
