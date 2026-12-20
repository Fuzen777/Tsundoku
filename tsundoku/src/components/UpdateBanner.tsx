import { CircleArrowUp } from "lucide-react"
import { formatBytes } from "../format"
import { strings } from "../strings"
import type { AppUpdateOfferController } from "../useAppUpdateOffer"
import { Button } from "./Button"
import { Card } from "./Card"
import { ProgressBar } from "./ProgressBar"
import { StatusMessage } from "./StatusMessage"

const text = strings.appUpdate

/**
 * Slim non-blocking banner above the view when a newer Tsundoku is out: offers Later, View Update (opens the
 * `@fuzen/ui` Offer modal with release notes and live progress), and Install and Restart.
 */
export function UpdateBanner({ offer }: { offer: AppUpdateOfferController }) {
  const { update, bannerVisible, progress, error, openOffer, dismissBanner, install } = offer
  if (!update || !bannerVisible) return null

  const progressText =
    progress &&
    text.downloading(formatBytes(progress.received), progress.total === null ? null : formatBytes(progress.total))

  return (
    <Card className="relative flex flex-col gap-3 p-4">
      <div className="flex flex-wrap items-center gap-3">
        <CircleArrowUp size={18} className="shrink-0 text-accent" />
        <div className="min-w-0 flex-1">
          <p className="font-medium">{text.available(update.version)}</p>
          {progressText && <p className="text-xs text-fg-secondary tabular-nums">{progressText}</p>}
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {!progress && (
            <Button size="sm" variant="ghost" onClick={dismissBanner}>
              {text.later}
            </Button>
          )}
          <Button size="sm" variant="secondary" onClick={openOffer}>
            {text.viewUpdate}
          </Button>
          {!progress && (
            <Button size="sm" variant="primary" onClick={() => void install()}>
              {text.install}
            </Button>
          )}
        </div>
      </div>
      {error && <StatusMessage tone="danger" {...error} />}
      {progress && progressText && (
        <ProgressBar value={progress.total ? progress.received / progress.total : undefined} label={progressText} />
      )}
    </Card>
  )
}
