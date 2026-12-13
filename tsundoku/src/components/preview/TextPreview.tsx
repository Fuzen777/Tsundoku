import { Fragment, useMemo, type ReactNode } from "react"
import { Code2, Eye, WrapText } from "lucide-react"
import type { TextFormat } from "../../bindings/TextFormat"
import { strings } from "../../strings"
import { Button } from "../Button"
import { classes } from "../styles"

interface TextPreviewToolbarProps {
  format: TextFormat
  wrap: boolean
  viewSource: boolean
  onToggleWrap: () => void
  onToggleSource: () => void
}

export function TextPreviewToolbar({
  format,
  wrap,
  viewSource,
  onToggleWrap,
  onToggleSource,
}: TextPreviewToolbarProps) {
  const text = strings.filePreview
  const hasRendered = format === "markdown" || format === "html"
  return (
    <div className="flex items-center gap-1">
      {hasRendered && (
        <Button size="sm" variant="ghost" onClick={onToggleSource}>
          {viewSource ? <Eye size={14} /> : <Code2 size={14} />}
          {viewSource ? text.renderedView : text.viewSource}
        </Button>
      )}
      {(!hasRendered || viewSource) && (
        <Button
          size="sm"
          variant={wrap ? "secondary" : "ghost"}
          onClick={onToggleWrap}
        >
          <WrapText size={14} />
          {text.wrapLines}
        </Button>
      )}
    </div>
  )
}

interface TextPreviewProps {
  format: TextFormat
  text: string
  sanitizedHtml: string | null
  truncated: boolean
  wrap: boolean
  viewSource: boolean
}

export function TextPreview({ format, text, sanitizedHtml, truncated, wrap, viewSource }: TextPreviewProps) {
  const blocks = useMemo(
    () => (format === "markdown" && !viewSource ? renderMarkdownBlocks(text) : null),
    [format, text, viewSource],
  )

  return (
    <div className="flex size-full flex-col overflow-hidden p-4">
      {truncated && (
        <div className="mb-2 shrink-0 rounded-md border border-line bg-card px-3 py-1.5 text-xs text-fg-secondary">
          {strings.filePreview.truncatedNotice}
        </div>
      )}
      {format === "html" && sanitizedHtml !== null && !viewSource ? (
        <iframe
          sandbox=""
          aria-label={strings.filePreview.renderedView}
          srcDoc={sanitizedHtml}
          className="min-h-0 w-full flex-1 rounded-md border border-line bg-card"
        />
      ) : blocks ? (
        <div className="min-h-0 w-full flex-1 overflow-auto rounded-md border border-line bg-card p-6">
          <div className="mx-auto flex max-w-3xl flex-col gap-3 text-sm leading-relaxed text-fg select-text">
            {blocks}
          </div>
        </div>
      ) : (
        <div className="min-h-0 w-full flex-1 overflow-auto rounded-md border border-line bg-card p-5">
          <pre
            className={classes(
              "font-mono text-xs leading-relaxed text-fg select-text",
              wrap ? "whitespace-pre-wrap break-words" : "whitespace-pre",
            )}
          >
            {text}
          </pre>
        </div>
      )}
    </div>
  )
}

function renderMarkdownBlocks(markdown: string): ReactNode[] {
  const lines = markdown.replaceAll("\r\n", "\n").split("\n")
  const out: ReactNode[] = []
  let i = 0
  let key = 0
  while (i < lines.length) {
    const line = lines[i] ?? ""
    if (line.startsWith("```")) {
      const codeLines: string[] = []
      i += 1
      while (i < lines.length && !(lines[i] ?? "").startsWith("```")) {
        codeLines.push(lines[i] ?? "")
        i += 1
      }
      i += 1
      out.push(
        <pre key={key++} className="overflow-x-auto rounded-md border border-line bg-input p-3 font-mono text-xs text-fg">
          {codeLines.join("\n")}
        </pre>,
      )
      continue
    }
    const heading = /^(#{1,6})\s+(.*)$/.exec(line)
    if (heading) {
      const level = heading[1].length
      const content = renderInline(heading[2])
      const cls =
        level === 1
          ? "text-xl font-semibold text-fg"
          : level === 2
            ? "text-base font-semibold text-fg"
            : "text-sm font-semibold text-fg"
      out.push(
        <p key={key++} className={cls}>
          {content}
        </p>,
      )
      i += 1
      continue
    }
    if (/^\s*[-*+]\s+/.test(line)) {
      const items: string[] = []
      while (i < lines.length && /^\s*[-*+]\s+/.test(lines[i] ?? "")) {
        items.push((lines[i] ?? "").replace(/^\s*[-*+]\s+/, ""))
        i += 1
      }
      out.push(
        <ul key={key++} className="list-disc space-y-1 pl-6">
          {items.map((item, idx) => (
            <li key={idx}>{renderInline(item)}</li>
          ))}
        </ul>,
      )
      continue
    }
    if (line.trim() === "") {
      i += 1
      continue
    }
    const para: string[] = []
    while (
      i < lines.length &&
      (lines[i] ?? "").trim() !== "" &&
      !/^(#{1,6}\s+|```|\s*[-*+]\s+)/.test(lines[i] ?? "")
    ) {
      para.push(lines[i] ?? "")
      i += 1
    }
    out.push(<p key={key++}>{renderInline(para.join(" "))}</p>)
  }
  return out
}

function renderInline(text: string): ReactNode[] {
  const parts: ReactNode[] = []
  const tokenRe = /(`[^`]+`|\*\*[^*]+\*\*|\*[^*]+\*)/g
  let last = 0
  let match: RegExpExecArray | null
  let k = 0
  while ((match = tokenRe.exec(text)) !== null) {
    if (match.index > last) {
      parts.push(<Fragment key={k++}>{text.slice(last, match.index)}</Fragment>)
    }
    const token = match[0]
    if (token.startsWith("`")) {
      parts.push(
        <code key={k++} className="rounded bg-input px-1 py-0.5 font-mono text-xs text-fg">
          {token.slice(1, -1)}
        </code>,
      )
    } else if (token.startsWith("**")) {
      parts.push(<strong key={k++}>{token.slice(2, -2)}</strong>)
    } else {
      parts.push(<em key={k++}>{token.slice(1, -1)}</em>)
    }
    last = tokenRe.lastIndex
  }
  if (last < text.length) {
    parts.push(<Fragment key={k}>{text.slice(last)}</Fragment>)
  }
  return parts
}
