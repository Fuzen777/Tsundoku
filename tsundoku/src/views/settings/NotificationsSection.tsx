import { playNotificationChime } from "@fuzen/ui/core"
import type { DesktopNotificationMode } from "../../bindings/DesktopNotificationMode"
import type { NotificationCorner } from "../../bindings/NotificationCorner"
import { sendTestNotification } from "../../api"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { Checkbox, Field } from "../../components/Field"
import { Section } from "../../components/Section"
import { SegmentedControl } from "../../components/SegmentedControl"
import { StatusMessage } from "../../components/StatusMessage"
import { useSaveAddingOptions, useSaveWatchedOptions, useWatchedSources } from "../../queries"
import { strings } from "../../strings"
import { hasActiveWatchedSchedule } from "../../watchedSchedule"

const text = strings.settings
const scheduleText = text.watchedSchedule

const MODE_OPTIONS = [
  { value: "custom", label: text.notificationModes.custom },
  { value: "native", label: text.notificationModes.native },
  { value: "off", label: text.notificationModes.off },
] as const satisfies readonly { value: DesktopNotificationMode; label: string }[]

const CORNER_OPTIONS = [
  { value: "br", label: text.notificationCorners.br },
  { value: "tr", label: text.notificationCorners.tr },
  { value: "bl", label: text.notificationCorners.bl },
  { value: "tl", label: text.notificationCorners.tl },
] as const satisfies readonly { value: NotificationCorner; label: string }[]

/**
 * Settings → General → Notifications: desktop stacking style, corner, cues, history, event toggles, and test trigger.
 */
export function NotificationsSection() {
  const adding = useSaveAddingOptions()
  const watched = useSaveWatchedOptions()
  const { data: sources = [] } = useWatchedSources()
  const scheduleOff = !hasActiveWatchedSchedule(watched.options?.schedule, sources, watched.options?.disabledSites)
  const mode = adding.options?.desktopNotificationMode ?? "custom"

  return (
    <Section title={text.notifications}>
      <Card className="flex flex-col gap-4 p-4">
        <div id="settings-notifications-custom" className="scroll-mt-4">
          <Field label={text.desktopNotificationMode} hint={text.desktopNotificationModeHint}>
            <SegmentedControl
              label={text.desktopNotificationMode}
              options={MODE_OPTIONS}
              value={mode}
              disabled={!adding.options}
              onChange={(desktopNotificationMode) =>
                void adding.save({
                  desktopNotificationMode,
                  customNotifications: desktopNotificationMode === "custom",
                })
              }
            />
          </Field>
        </div>

        {mode === "custom" && (
          <div className="flex flex-col gap-3 border-t border-line pt-3">
            <div id="settings-notifications-corner" className="scroll-mt-4">
              <Field label={text.notificationCorner}>
                <SegmentedControl
                  label={text.notificationCorner}
                  options={CORNER_OPTIONS}
                  value={adding.options?.notificationCorner ?? "br"}
                  disabled={!adding.options}
                  onChange={(notificationCorner) => void adding.save({ notificationCorner })}
                />
              </Field>
            </div>
            <Checkbox
              label={text.notificationShowCountdown}
              checked={adding.options?.notificationShowCountdown ?? true}
              disabled={!adding.options}
              onChange={(notificationShowCountdown) => void adding.save({ notificationShowCountdown })}
            />
            <div className="flex flex-wrap items-center gap-3">
              <Checkbox
                label={text.notificationSound}
                checked={adding.options?.notificationSound ?? false}
                disabled={!adding.options}
                onChange={(notificationSound) => void adding.save({ notificationSound })}
              />
              <Button size="sm" onClick={() => playNotificationChime("info")}>
                {text.testNotificationSound}
              </Button>
            </div>
            <div className="flex flex-col gap-1">
              <Checkbox
                label={text.notificationKeepHistory}
                checked={adding.options?.notificationKeepHistory ?? true}
                disabled={!adding.options}
                onChange={(notificationKeepHistory) => void adding.save({ notificationKeepHistory })}
              />
              <p className="pl-6 text-xs text-fg-muted">{text.notificationKeepHistoryHint}</p>
            </div>
          </div>
        )}

        <div className="flex flex-col gap-3 border-t border-line pt-3">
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
        </div>

        <div className="flex items-center justify-end border-t border-line pt-3">
          <Button size="sm" onClick={() => void sendTestNotification()}>
            {text.sendTestNotification}
          </Button>
        </div>

        {adding.error && <StatusMessage tone="danger" {...adding.error} />}
        {watched.error && <StatusMessage tone="danger" {...watched.error} />}
      </Card>
    </Section>
  )
}
