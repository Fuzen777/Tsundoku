import { useRef } from "react"
import { Pause, Play } from "lucide-react"
import type { ErrorDescription } from "../errors"
import { anyPaused, NOTHING_PAUSED, pauseButtonLabel, pauseChoices } from "../pause"
import { useAddingOptions, useChangePaused, usePaused, useWatchedOptions, useWatchedSources } from "../queries"
import { hasActiveWatchedSchedule } from "../watchedSchedule"
import { strings } from "../strings"
import { useContextMenu } from "../useContextMenu"
import { ContextMenu } from "./ContextMenu"
import { IconButton } from "./IconButton"

/**
 * The title bar's Pause button, just before Settings: a click pauses everything Tsundoku does by itself (the
 * downloads, the torrents downloading and seeding, the clipboard watcher while Watch Clipboard is on, and scheduled
 * Watched checks while a schedule is enabled), or resumes everything while anything is paused; a right-click (or the
 * keyboard's menu key) opens a menu to pause or resume each part. It shows Play in the paused amber while anything is
 * paused. What's paused is kept across a restart, and the tray's Pause Everything does the same (`tsundoku_core::pause`).
 */
export function PauseButton({ onError }: { onError: (error: ErrorDescription) => void }) {
  const { data: paused = NOTHING_PAUSED } = usePaused()
  const { data: adding } = useAddingOptions()
  const { data: watched } = useWatchedOptions()
  const { data: watchedSources = [] } = useWatchedSources()
  const watching = adding?.watchClipboard ?? false
  const scheduledWatched = hasActiveWatchedSchedule(watched?.schedule, watchedSources, watched?.disabledSites)
  const { toggle, set } = useChangePaused(onError)
  const button = useRef<HTMLButtonElement>(null)
  const menu = useContextMenu(button)
  const anything = anyPaused(paused)
  return (
    <>
      <IconButton
        ref={button}
        label={pauseButtonLabel(paused, watching, scheduledWatched)}
        icon={anything ? Play : Pause}
        iconClassName={anything ? "text-warning" : undefined}
        onClick={() => void toggle()}
        onContextMenu={menu.onContextMenu}
        onKeyDown={(event) => void menu.openFromKey(event)}
      />
      {menu.at && (
        <ContextMenu
          label={strings.pauseButton.menuLabel}
          items={pauseChoices(paused, watching, scheduledWatched).map((choice) => ({
            label: choice.label,
            icon: choice.icon,
            onSelect: () => void set(choice.paused),
          }))}
          at={menu.at}
          onClose={menu.close}
        />
      )}
    </>
  )
}
