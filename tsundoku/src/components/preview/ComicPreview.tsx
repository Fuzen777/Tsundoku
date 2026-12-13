import { Images, Maximize2, MoveHorizontal } from "lucide-react"
import { previewAssetUrl } from "../../api"
import { strings } from "../../strings"
import { Button } from "../Button"
import { classes } from "../styles"

export type ComicFit = "height" | "width"

export function ComicToolbar({
  fit,
  pageIndex,
  total,
  onToggleFit,
}: {
  fit: ComicFit
  pageIndex: number
  total: number
  onToggleFit: () => void
}) {
  const text = strings.filePreview
  return (
    <div className="flex items-center gap-2">
      {total > 0 && <span className="text-xs text-fg-secondary tabular-nums">{text.comicPage(pageIndex + 1, total)}</span>}
      <Button size="sm" variant="ghost" onClick={onToggleFit}>
        {fit === "height" ? <MoveHorizontal size={14} /> : <Maximize2 size={14} />}
        {fit === "height" ? text.fitWidth : text.fitHeight}
      </Button>
    </div>
  )
}

interface ComicPreviewProps {
  pageTokens: readonly string[]
  pageNames: readonly string[]
  pageIndex: number
  fit: ComicFit
  onSelectPage: (index: number) => void
}

export function ComicPreview({ pageTokens, pageNames, pageIndex, fit, onSelectPage }: ComicPreviewProps) {
  const text = strings.filePreview

  if (pageTokens.length === 0) {
    return (
      <div className="flex flex-col items-center gap-2 rounded-md border border-line bg-card p-6 text-center">
        <Images size={28} className="text-fg-muted" />
        <p className="text-sm text-fg-secondary">{text.noComicPages}</p>
      </div>
    )
  }

  const currentUrl = previewAssetUrl(pageTokens[pageIndex] ?? "")
  const currentName = pageNames[pageIndex] ?? `Page ${pageIndex + 1}`

  return (
    <div className="flex size-full flex-col overflow-hidden">
      <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto p-4">
        <img
          src={currentUrl}
          alt={currentName}
          className={classes(
            "rounded-sm shadow-md",
            fit === "height" ? "max-h-full max-w-full object-contain" : "w-full max-w-4xl object-contain",
          )}
        />
      </div>
      {pageTokens.length > 1 && (
        <div className="flex shrink-0 items-center justify-center gap-2 overflow-x-auto border-t border-line bg-surface px-4 py-2">
          {pageTokens.map((tok, idx) => {
            const active = idx === pageIndex
            const label = pageNames[idx] ?? `${idx + 1}`
            return (
              <button
                key={tok}
                type="button"
                aria-label={text.comicPage(idx + 1, pageTokens.length)}
                data-tooltip={label}
                onClick={() => onSelectPage(idx)}
                className={classes(
                  "h-14 w-11 shrink-0 overflow-hidden rounded border bg-input transition-opacity",
                  active ? "ring-2 ring-accent border-accent" : "border-line opacity-70 hover:opacity-100",
                )}
              >
                <img src={previewAssetUrl(tok)} alt="" className="size-full object-cover" />
              </button>
            )
          })}
        </div>
      )}
    </div>
  )
}
