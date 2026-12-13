import { useEffect, useState } from "react"
import { BookOpen, ChevronLeft, ChevronRight, List, Loader2 } from "lucide-react"
import { readEpubChapter } from "../../api"
import type { EpubChapterContent } from "../../bindings/EpubChapterContent"
import type { EpubChapterInfo } from "../../bindings/EpubChapterInfo"
import type { PreviewSource } from "../../bindings/PreviewSource"
import { describeFilePreviewError, type ErrorDescription } from "../../errors"
import { strings } from "../../strings"
import { Button } from "../Button"
import { IconButton } from "../IconButton"
import { StatusMessage } from "../StatusMessage"
import { classes } from "../styles"

interface EpubPreviewProps {
  source: PreviewSource
  cacheKey: string | null
  bookTitle: string | null
  author: string | null
  chapters: readonly EpubChapterInfo[]
}

export function EpubPreview({ source, cacheKey, bookTitle, author, chapters }: EpubPreviewProps) {
  const [chapterIndex, setChapterIndex] = useState(0)
  const [tocOpen, setTocOpen] = useState(true)
  const text = strings.filePreview
  const current = chapters[chapterIndex]

  if (chapters.length === 0 || !current) {
    return (
      <div className="flex flex-col items-center gap-2 rounded-md border border-line bg-card p-6 text-center">
        <BookOpen size={28} className="text-fg-muted" />
        <p className="text-sm text-fg-secondary">{text.noChapters}</p>
      </div>
    )
  }

  return (
    <div className="flex size-full min-h-0 gap-3 p-4">
      {tocOpen && (
        <aside
          aria-label={text.tableOfContents}
          className="flex w-64 shrink-0 flex-col gap-2 overflow-hidden rounded-md border border-line bg-card p-3"
        >
          <div className="flex items-center justify-between gap-2 border-b border-line pb-2">
            <div className="min-w-0">
              {bookTitle && <p className="truncate text-xs font-semibold text-fg">{bookTitle}</p>}
              {author && <p className="truncate text-xs text-fg-muted">{author}</p>}
            </div>
          </div>
          <ul className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto">
            {chapters.map((chapter, idx) => {
              const active = idx === chapterIndex
              return (
                <li key={chapter.index}>
                  <button
                    type="button"
                    onClick={() => setChapterIndex(idx)}
                    className={classes(
                      "w-full truncate rounded px-2 py-1.5 text-left text-xs transition-colors",
                      active
                        ? "bg-accent-fill font-medium text-on-accent"
                        : "text-fg-secondary hover:bg-input hover:text-fg",
                    )}
                    data-tooltip={chapter.title}
                  >
                    {chapter.title}
                  </button>
                </li>
              )
            })}
          </ul>
        </aside>
      )}
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden rounded-md border border-line bg-card">
        <div className="flex shrink-0 items-center justify-between gap-2 border-b border-line bg-surface px-3 py-2">
          <div className="flex min-w-0 items-center gap-2">
            <IconButton label={text.tableOfContents} icon={List} onClick={() => setTocOpen((open) => !open)} />
            <span className="truncate text-xs font-medium text-fg">{current.title}</span>
          </div>
          <div className="flex shrink-0 items-center gap-1">
            <Button
              size="sm"
              variant="ghost"
              disabled={chapterIndex <= 0}
              onClick={() => setChapterIndex((idx) => Math.max(0, idx - 1))}
            >
              <ChevronLeft size={14} />
              {text.previousChapter}
            </Button>
            <Button
              size="sm"
              variant="ghost"
              disabled={chapterIndex >= chapters.length - 1}
              onClick={() => setChapterIndex((idx) => Math.min(chapters.length - 1, idx + 1))}
            >
              {text.nextChapter}
              <ChevronRight size={14} />
            </Button>
          </div>
        </div>
        <EpubChapterBody
          key={`${current.index}-${cacheKey ?? "direct"}`}
          source={source}
          cacheKey={cacheKey}
          chapterIndex={current.index}
        />
      </div>
    </div>
  )
}

function EpubChapterBody({
  source,
  cacheKey,
  chapterIndex,
}: {
  source: PreviewSource
  cacheKey: string | null
  chapterIndex: number
}) {
  const [loaded, setLoaded] = useState<EpubChapterContent | null>(null)
  const [error, setError] = useState<ErrorDescription | null>(null)

  useEffect(() => {
    let cancelled = false
    readEpubChapter(source, chapterIndex, cacheKey).then(
      (content) => {
        if (!cancelled) setLoaded(content)
      },
      (caught: unknown) => {
        if (!cancelled) setError(describeFilePreviewError(caught))
      },
    )
    return () => {
      cancelled = true
    }
  }, [cacheKey, chapterIndex, source])

  if (error) {
    return (
      <div className="p-6">
        <StatusMessage tone="danger" {...error} />
      </div>
    )
  }
  if (!loaded) {
    return (
      <div className="flex flex-1 items-center justify-center p-8">
        <Loader2 size={24} className="animate-spin text-accent" />
      </div>
    )
  }
  return (
    <iframe
      sandbox=""
      aria-label={loaded.title}
      srcDoc={loaded.html}
      className="min-h-0 w-full flex-1 border-0 bg-bg"
    />
  )
}
