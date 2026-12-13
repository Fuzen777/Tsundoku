import { useState } from "react"
import { AudioLines, Loader2, Play } from "lucide-react"
import { formatBytes } from "../../format"
import { strings } from "../../strings"
import { Button } from "../Button"
import { StatusMessage } from "../StatusMessage"

interface AudioPreviewProps {
  url: string | null
  fileName: string
  size: number | null
  preparing: boolean
  prepareError: string | null
  onOpenExternal: () => void
}

export function AudioPreview({ url, fileName, size, preparing, prepareError, onOpenExternal }: AudioPreviewProps) {
  const [playbackError, setPlaybackError] = useState(false)
  const text = strings.filePreview

  return (
    <div className="flex w-full max-w-lg flex-col items-center gap-5 rounded-md border border-line bg-card p-8 shadow-lg">
      <div className="flex size-16 items-center justify-center rounded-full bg-input text-accent">
        {preparing ? <Loader2 size={28} className="animate-spin" /> : <AudioLines size={28} />}
      </div>
      <div className="min-w-0 text-center">
        <p className="truncate font-semibold text-fg" data-tooltip={fileName}>
          {fileName}
        </p>
        {size !== null && <p className="mt-1 text-xs text-fg-secondary tabular-nums">{formatBytes(size)}</p>}
      </div>
      {preparing ? (
        <p className="text-xs text-fg-secondary">{text.preparingMedia}</p>
      ) : prepareError || playbackError || !url ? (
        <div className="flex w-full flex-col items-center gap-3">
          <StatusMessage tone="warning" message={prepareError ?? text.mediaFallback} />
          <Button variant="primary" onClick={onOpenExternal}>
            <Play size={14} />
            {text.openInDefaultApp}
          </Button>
        </div>
      ) : (
        <audio
          key={url}
          src={url}
          controls
          autoPlay
          onError={() => setPlaybackError(true)}
          className="w-full"
        />
      )}
    </div>
  )
}
