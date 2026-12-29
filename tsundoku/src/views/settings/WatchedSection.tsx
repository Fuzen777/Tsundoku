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
  AUTO_CAP_HOURS,
  AUTO_MIN_HOURS,
  DEFAULT_DAILY_TIME,
  formatTimeInputValue,
  MANUAL_INTERVAL_HOURS,
  manualFromOptionValue,
  manualOptionValue,
  parseTimeInputValue,
  switchWatchedScheduleMode,
  useWatchedScheduleStatus,
} from "../../watchedSchedule"
import { NEW_ITEMS_STARTS } from "../../watchedSources"

const text = strings.settings
const scheduleText = text.watchedSchedule
const watchedText = strings.watched

type GlobalScheduleMode = WatchedSchedule["kind"]

const MODE_OPTIONS: readonly { value: GlobalScheduleMode; label: string }[] = [
  { value: "off", label: scheduleText.modes.off },
  { value: "auto", label: scheduleText.modes.auto },
  { value: "manual", label: scheduleText.modes.manual },
]

/** The delays Sources Go Dormant After offers, in days. */
const DORMANT_AFTER_DAYS = [30, 90, 180, 365, 730]

/** Settings → Downloads → Feeds: new items default and unified Off | Auto | Manual check scheduling with Auto floor/cap. */
export function WatchedSection() {
  const { options, save, error } = useSaveWatchedOptions()
  const { data: sources = [] } = useWatchedSources()
  const { data: paused = NOTHING_PAUSED } = usePaused()
  const schedule: WatchedSchedule = options?.schedule ?? { kind: "off" }
  const disabledSites = options?.disabledSites ?? []
  const scheduleStatus = useWatchedScheduleStatus(schedule, sources, paused.watched, disabledSites)

  const switchMode = (nextMode: GlobalScheduleMode) => {
    void save({ schedule: switchWatchedScheduleMode(schedule, nextMode) })
  }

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
        <div className="flex flex-col gap-1">
          <Checkbox
            label={text.showNewOnceChecked}
            checked={options?.showNewOnceChecked ?? true}
            disabled={!options}
            onChange={(showNewOnceChecked) => void save({ showNewOnceChecked })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.showNewOnceCheckedHint}</p>
        </div>
        <Field label={text.dormantAfter} hint={text.dormantAfterHint}>
          <SelectInput
            aria-label={text.dormantAfter}
            className="w-fit"
            value={String(options?.dormantAfterDays ?? "never")}
            disabled={!options}
            onChange={(event) => {
              const days = event.target.value
              void save({ dormantAfterDays: days === "never" ? null : Number(days) })
            }}
          >
            <option value="never">{text.dormantNever}</option>
            {DORMANT_AFTER_DAYS.map((days) => (
              <option key={days} value={String(days)}>
                {days % 365 === 0 ? text.dormantYears(days / 365) : text.dormantDays(days)}
              </option>
            ))}
          </SelectInput>
        </Field>
        <Field label={scheduleText.label} hint={scheduleText.hint}>
          <div className="flex flex-col gap-2.5">
            <div>
              <SegmentedControl<GlobalScheduleMode>
                label={scheduleText.label}
                options={MODE_OPTIONS}
                value={schedule.kind}
                disabled={!options}
                onChange={switchMode}
              />
            </div>
            {schedule.kind === "auto" && (
              <div className="flex flex-wrap items-center gap-3">
                <label className="flex items-center gap-2 text-xs text-fg-secondary">
                  <span>{scheduleText.minInterval}</span>
                  <SelectInput
                    aria-label={scheduleText.minInterval}
                    value={String(schedule.minHours)}
                    disabled={!options}
                    onChange={(event) => {
                      const minHours = Number(event.target.value)
                      const maxHours =
                        schedule.maxHours === null ? null : Math.max(minHours, schedule.maxHours)
                      void save({ schedule: { kind: "auto", minHours, maxHours } })
                    }}
                  >
                    {AUTO_MIN_HOURS.map((hours) => (
                      <option key={hours} value={String(hours)}>
                        {scheduleText.every(hours)}
                      </option>
                    ))}
                  </SelectInput>
                </label>
                <label className="flex items-center gap-2 text-xs text-fg-secondary">
                  <span>{scheduleText.maxCap}</span>
                  <SelectInput
                    aria-label={scheduleText.maxCap}
                    value={schedule.maxHours === null ? "none" : String(schedule.maxHours)}
                    disabled={!options}
                    onChange={(event) => {
                      const raw = event.target.value
                      const maxHours = raw === "none" ? null : Math.max(schedule.minHours, Number(raw))
                      void save({ schedule: { kind: "auto", minHours: schedule.minHours, maxHours } })
                    }}
                  >
                    {AUTO_CAP_HOURS.filter((hours) => hours >= schedule.minHours).map((hours) => (
                      <option key={hours} value={String(hours)}>
                        {scheduleText.every(hours)}
                      </option>
                    ))}
                    <option value="none">{scheduleText.noCap}</option>
                  </SelectInput>
                </label>
              </div>
            )}
            {schedule.kind === "manual" && (
              <div className="flex flex-wrap items-center gap-2">
                <SelectInput
                  aria-label={scheduleText.interval}
                  value={manualOptionValue(schedule.schedule)}
                  disabled={!options}
                  onChange={(event) =>
                    void save({
                      schedule: {
                        kind: "manual",
                        schedule: manualFromOptionValue(event.target.value, schedule.schedule),
                      },
                    })
                  }
                >
                  {MANUAL_INTERVAL_HOURS.map((hours) => (
                    <option key={hours} value={`every:${hours}`}>
                      {scheduleText.every(hours)}
                    </option>
                  ))}
                  <option value="daily">{scheduleText.daily}</option>
                </SelectInput>
                {schedule.schedule.kind === "daily" && (
                  <input
                    type="time"
                    aria-label={scheduleText.timeLabel}
                    value={formatTimeInputValue(schedule.schedule.hour, schedule.schedule.minute)}
                    disabled={!options}
                    className={classes(INPUT_CLASSES, "w-auto tabular-nums")}
                    onChange={(event) => {
                      const parsed = parseTimeInputValue(event.target.value) ?? DEFAULT_DAILY_TIME
                      void save({ schedule: { kind: "manual", schedule: { kind: "daily", ...parsed } } })
                    }}
                  />
                )}
              </div>
            )}
          </div>
          {scheduleStatus && (
            <p className={classes("text-xs tabular-nums", scheduleStatus.paused ? "text-warning" : "text-fg-secondary")}>
              <span data-tooltip={scheduleStatus.tooltip}>{scheduleStatus.text}</span>
            </p>
          )}
        </Field>
        {error && <StatusMessage tone="danger" {...error} />}
      </Card>
    </Section>
  )
}
