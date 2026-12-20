import { Card } from "../../components/Card"
import { Checkbox } from "../../components/Field"
import { Section } from "../../components/Section"
import { StatusMessage } from "../../components/StatusMessage"
import { useSaveAddingOptions, useSaveWatchedOptions, useWatchedSources } from "../../queries"
import { hasActiveWatchedSchedule } from "../../watchedSchedule"
import { strings } from "../../strings"

const text = strings.settings
const scheduleText = text.watchedSchedule

/**
 * Settings → General → Notifications: all 5 notification toggles consolidated into one card (stacking cards,
 * copied/sent links, failed downloads, finished runs, and scheduled Watched new items).
 */
export function NotificationsSection() {
  const adding = useSaveAddingOptions()
  const watched = useSaveWatchedOptions()
  const { data: sources = [] } = useWatchedSources()
  const scheduleOff = !hasActiveWatchedSchedule(watched.options?.schedule, sources, watched.options?.disabledSites)

  return (
    <Section title={text.notifications}>
      <Card className="flex flex-col gap-4 p-4">
        <div id="settings-notifications-custom" className="flex scroll-mt-4 flex-col gap-1">
          <Checkbox
            label={text.customNotifications}
            checked={adding.options?.customNotifications ?? false}
            disabled={!adding.options}
            onChange={(checked) => void adding.save({ customNotifications: checked })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.customNotificationsHint}</p>
        </div>
        <div id="settings-notifications-notify" className="flex scroll-mt-4 flex-col gap-1">
          <Checkbox
            label={text.notify}
            checked={adding.options?.notify ?? true}
            disabled={!adding.options}
            onChange={(checked) => void adding.save({ notify: checked })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.notifyHint}</p>
        </div>
        <div id="settings-notifications-failures" className="flex scroll-mt-4 flex-col gap-1">
          <Checkbox
            label={text.notifyFailures}
            checked={adding.options?.notifyFailures ?? true}
            disabled={!adding.options}
            onChange={(checked) => void adding.save({ notifyFailures: checked })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.notifyFailuresHint}</p>
        </div>
        <div id="settings-notifications-finished" className="flex scroll-mt-4 flex-col gap-1">
          <Checkbox
            label={text.notifyFinished}
            checked={adding.options?.notifyFinished ?? true}
            disabled={!adding.options}
            onChange={(checked) => void adding.save({ notifyFinished: checked })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.notifyFinishedHint}</p>
        </div>
        <div id="settings-notifications-watched" className="flex scroll-mt-4 flex-col gap-1">
          <Checkbox
            label={scheduleText.notifyNew}
            checked={watched.options?.notifyNew ?? true}
            disabled={!watched.options || scheduleOff}
            onChange={(notifyNew) => void watched.save({ notifyNew })}
          />
          <p className="pl-6 text-xs text-fg-muted">{scheduleText.notifyNewHint}</p>
          {scheduleOff && <p className="pl-6 text-xs text-fg-muted">{scheduleText.notifyNewNeedsSchedule}</p>}
        </div>
        {adding.error && <StatusMessage tone="danger" {...adding.error} />}
        {watched.error && <StatusMessage tone="danger" {...watched.error} />}
      </Card>
    </Section>
  )
}
