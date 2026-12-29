import { Loader2 } from "lucide-react"
import { useShowFoundSoFar } from "../queries"
import { strings } from "../strings"
import type { CheckWaveSummary } from "../watchedCheckWave"
import { Button } from "./Button"
import { ProgressBar } from "./ProgressBar"

const text = strings.watched.heldCheck

/** What All New Items shows in place of an empty list while a check runs and its finds wait for its end. */
export function CheckInProgress({ wave }: { wave: CheckWaveSummary }) {
  const showFoundSoFar = useShowFoundSoFar()
  const done = wave.total - wave.remaining
  return (
    <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-line-strong p-6 text-center">
      <Loader2 size={40} strokeWidth={1.25} className="mb-1 text-accent motion-safe:animate-spin" aria-hidden />
      <p className="text-base font-semibold">{text.title}</p>
      <p className="max-w-sm text-fg-secondary tabular-nums">
        {wave.total === 1 ? text.bodySingle(wave.label) : text.body(done, wave.total)}
      </p>
      {wave.total > 1 && (
        <div className="relative my-2 h-1.5 w-56 overflow-hidden rounded-full bg-input">
          <ProgressBar value={done / wave.total} label={text.title} rounded="none" />
        </div>
      )}
      <Button size="sm" variant="ghost" onClick={showFoundSoFar}>
        {text.showSoFar}
      </Button>
    </div>
  )
}
