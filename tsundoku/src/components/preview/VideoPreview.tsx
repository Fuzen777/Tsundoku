import { useState } from "react"
import { Loader2, Play } from "lucide-react"
import { strings } from "../../strings"
import { Button } from "../Button"
import { StatusMessage } from "../StatusMessage"

interface VideoPreviewProps {
  url: string | null
  preparing: boolean
  prepareError: string | null
  onOpenExternal: () => void
}

export function VideoPreview({ url, preparing, prepareError, onOpenExternal }: VideoPreviewProps) {
  const [playbackError, setPlaybackError] = useState(false)
  const text = strings.filePreview

  if (preparing) {
    return (
      <div className="flex flex-col items-center gap-3 p-8 text-center">
        <Loader2 size={32} className="animate-spin text-accent" />
        <p className="font-medium text-fg">{text.preparingMedia}</p>
        <p className="text-xs text-fg-secondary">{text.preparingDetail}</p>
      </div>
    )
  }

  if (prepareError || playbackError || !url) {
    return (
      <div className="flex max-w-md flex-col items-center gap-4 rounded-md border border-line bg-card p-6 text-center">
        <StatusMessage tone="warning" message={prepareError ?? text.mediaFallback} />
        <Button variant="primary" onClick={onOpenExternal}>
          <Play size={14} />
          {text.openInDefaultApp}
        </Button>
      </div>
    )
  }

  return (
    <div className="flex size-full items-center justify-center p-4">
      <video
        key={url}
        src={url}
        controls
        autoPlay
        playsInline
        onError={() => setPlaybackError(true)}
        className="max-h-full max-w-full rounded-md bg-bg shadow-lg"
      />
    </div>
  )
}
