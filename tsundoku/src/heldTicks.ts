import { useState } from "react"
import { sameFiles } from "./sharedFiles"

/** A saved item's ticks as they show (a pending link's post or shared folder, a torrent's files): the ones made here
 * show at once and hold until the item comes back with them all (`saved`), so a tick made meanwhile builds on them,
 * not on what the item said before, and quick ticks aren't lost. A tick that couldn't be saved goes back. */
export function useHeldTicks(
  saved: ReadonlySet<number>,
  save: (picked: Set<number>) => Promise<void>,
  onError: (error: unknown) => void,
): [ReadonlySet<number>, (picked: Set<number>) => void] {
  const [ticked, setTicked] = useState<ReadonlySet<number> | null>(null)
  if (ticked && sameFiles(ticked, saved)) setTicked(null)
  return [
    ticked ?? saved,
    (next) => {
      setTicked(next)
      save(next).catch((error: unknown) => {
        setTicked(null)
        onError(error)
      })
    },
  ]
}
