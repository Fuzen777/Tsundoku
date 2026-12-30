import { useState } from "react"
import { useQueryClient } from "@tanstack/react-query"
import { Gauge } from "lucide-react"
import { dismissExactBandwidthOffer, queryKeys, setExactBandwidth } from "../api"
import type { ExactBandwidthOutcome } from "../bindings/ExactBandwidthOutcome"
import { useIdentity } from "../identity"
import { useExactBandwidthStatus } from "../queries"
import { strings } from "../strings"
import { Button } from "./Button"
import { Card } from "./Card"
import { ExtraOn, ExtraRow } from "./ExtraRow"
import { StatusMessage } from "./StatusMessage"

const text = strings.settings.exactBandwidth

/** Turning Exact Bandwidth on or off through Windows' prompt, and how it went when it didn't work. */
function useExactBandwidth() {
  const queryClient = useQueryClient()
  const { data: status } = useExactBandwidthStatus()
  const [asking, setAsking] = useState(false)
  const [problem, setProblem] = useState<{ on: boolean; outcome: ExactBandwidthOutcome } | null>(null)

  const set = async (on: boolean) => {
    setAsking(true)
    setProblem(null)
    let outcome: ExactBandwidthOutcome
    try {
      outcome = await setExactBandwidth(on)
    } catch (caught) {
      outcome = { kind: "failed", detail: String(caught) }
    }
    await queryClient.invalidateQueries({ queryKey: queryKeys.exactBandwidth })
    setProblem(outcome.kind === "done" ? null : { on, outcome })
    setAsking(false)
  }
  const dismiss = async () => {
    try {
      queryClient.setQueryData(queryKeys.exactBandwidth, await dismissExactBandwidthOffer())
    } catch (caught) {
      setProblem({ on: true, outcome: { kind: "failed", detail: String(caught) } })
    }
  }
  return { status, asking, problem, set, dismiss }
}

function Problem({ on, outcome }: { on: boolean; outcome: ExactBandwidthOutcome }) {
  if (outcome.kind === "cancelled") return <StatusMessage tone="warning" message={text.declined} />
  if (outcome.kind === "failed") {
    return <StatusMessage tone="danger" message={on ? text.turnOnFailed : text.turnOffFailed} detail={outcome.detail} />
  }
  return null
}

/** Offers Exact Bandwidth while it's off, until it's turned on or dismissed; Settings has it from then on. */
export function ExactBandwidthBanner() {
  const { status, asking, problem, set, dismiss } = useExactBandwidth()
  const { isDev } = useIdentity()
  if (!status || status.enabled || status.offerDismissed || isDev) return null
  return (
    <Card className="flex flex-col gap-3 p-4">
      <div className="flex flex-wrap items-center gap-3">
        <Gauge size={18} className="shrink-0 text-accent" aria-hidden />
        <div className="min-w-0 flex-1 basis-64">
          <p className="font-medium text-fg">{text.offerTitle}</p>
          <p className="text-xs text-fg-secondary">{text.explanation}</p>
        </div>
        <div className="ml-auto flex shrink-0 items-center gap-2">
          <Button size="sm" variant="ghost" disabled={asking} onClick={() => void dismiss()}>
            {text.dismiss}
          </Button>
          <Button size="sm" variant="primary" loading={asking} onClick={() => void set(true)}>
            {text.turnOn}
          </Button>
        </div>
      </div>
      {problem && <Problem {...problem} />}
    </Card>
  )
}

/** Its row in the first-run setup's Extras. Its banner still offers it later while it's off. */
export function ExactBandwidthExtra() {
  const { status, asking, problem, set } = useExactBandwidth()
  const { isDev } = useIdentity()
  if (!status || isDev) return null
  return (
    <>
      <ExtraRow title={text.title} detail={text.setupDetail}>
        {status.enabled ? (
          <ExtraOn label={text.on} />
        ) : (
          <Button size="sm" loading={asking} onClick={() => void set(true)}>
            {text.turnOn}
          </Button>
        )}
      </ExtraRow>
      {problem && <Problem {...problem} />}
    </>
  )
}

/** Its row in Settings → Interface & Behavior, only once its banner was dismissed or while it's on (Fuzen's ask, so
 * Settings isn't crowded needlessly). */
export function ExactBandwidthSetting() {
  const { status, asking, problem, set } = useExactBandwidth()
  const { isDev } = useIdentity()
  // One service serves the PC, and it belongs to the daily app.
  if (!status || !(status.enabled || status.offerDismissed) || isDev) return null
  return (
    <div id="settings-exact-bandwidth" className="flex scroll-mt-4 flex-col gap-2">
      <div className="flex flex-wrap items-center gap-3">
        <div className="min-w-0 flex-1 basis-64">
          <p className="flex items-center gap-2 text-sm font-medium text-fg">
            {text.title}
            <span className={status.enabled ? "text-[11px] text-success" : "text-[11px] text-fg-muted"}>
              {status.enabled ? text.on : text.off}
            </span>
          </p>
          <p className="text-xs text-fg-muted">{status.enabled ? text.onExplanation : text.explanation}</p>
        </div>
        <Button size="sm" variant="secondary" loading={asking} onClick={() => void set(!status.enabled)}>
          {status.enabled ? text.turnOff : text.turnOn}
        </Button>
      </div>
      {status.problem && <StatusMessage tone="warning" message={text.notAnswering} detail={status.problem} />}
      {problem && <Problem {...problem} />}
    </div>
  )
}
