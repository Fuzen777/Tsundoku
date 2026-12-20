import { useRef } from "react"
import { Pause, Play } from "lucide-react"
import type { ErrorDescription } from "../errors"
import { anyPaused, anyTransfersPaused, NOTHING_PAUSED, pauseButtonLabel, pauseChoices } from "../pause"
import { useAddingOptions, useChangePaused, usePaused, useWatchedOptions, useWatchedSources } from "../queries"
import { hasActiveWatchedSchedule } from "../watchedSchedule"
import { strings } from "../strings"
import { useContextMenu } from "../useContextMenu"
import { ContextMenu } from "./ContextMenu"
import { IconButton } from "./IconButton"

/**
 * The title bar's Pause button, just before Settings: a click pauses or resumes transfers (downloads, torrent
 * downloads, and seeding) leaving automation monitors untouched; a right-click (or the keyboard's menu key) opens a
 * grouped menu with quick actions plus Transfers and Automation toggles. The glyph shows Play when any transfer is
 * paused (matching left-click) and stays amber whenever anything—transfers or monitors—is paused. What's paused is
 * kept across a restart (`tsundoku_core::pause`).
 */
export function PauseButton({ onError }: { onError: (error: ErrorDescription) => void }) {
  const { data: paused = NOTHING_PAUSED } = usePaused()
  const { data: adding } = useAddingOptions()
  const { data: watched } = useWatchedOptions()
  const { data: watchedSources = [] } = useWatchedSources()
  const watching = adding?.watchClipboard ?? false
  const scheduledWatched = hasActiveWatchedSchedule(watched?.schedule, watchedSources, watched?.disabledSites)
  const { toggleTransfers, set } = useChangePaused(onError)
  const button = useRef<HTMLButtonElement>(null)
  const menu = useContextMenu(button)
  const transfersPaused = anyTransfersPaused(paused)
  const anything = anyPaused(paused)
  return (
    <>
      <IconButton
        ref={button}
        label={pauseButtonLabel(paused, watching, scheduledWatched)}
        icon={transfersPaused ? Play : Pause}
        iconClassName={anything ? "text-warning" : undefined}
        onClick={() => void toggleTransfers()}
        onContextMenu={menu.onContextMenu}
        onKeyDown={(event) => void menu.openFromKey(event)}
      />
      {menu.at && (
        <ContextMenu
          label={strings.pauseButton.menuLabel}
          items={pauseChoices(paused, watching, scheduledWatched).map((choice) => ({
            label: choice.label,
            icon: choice.icon,
            group: choice.group,
            onSelect: () => void set(choice.paused),
          }))}
          at={menu.at}
          onClose={menu.close}
        />
      )}
    </>
  )
}
