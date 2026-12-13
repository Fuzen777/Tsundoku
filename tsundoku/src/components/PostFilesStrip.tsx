import { useEffect, useRef } from "react"
import { Check, Film, Image as ImageIcon, Play } from "lucide-react"
import type { PostFile } from "../bindings/PostFile"
import { formatBytes } from "../format"
import { useMarqueeSelection } from "../marqueeSelection"
import { usePickerLayout } from "../queries"
import { strings } from "../strings"
import { MarqueeOverlay } from "./MarqueeOverlay"
import { MediaTiles, TileLabel, type MediaTile } from "./MediaTiles"
import { PickerViewControls } from "./PickerViewControls"
import { classes } from "./styles"
import { sitePictureUrl } from "../api"
import { cachedPreviewSource, useImageSource } from "../previewThumbnails"

const text = strings.postFiles

/** What a file says about a post downloaded before: taken then, or left out. */
type Mark = "downloaded" | "notPicked"

export interface PostFilesStripProps {
  files: readonly PostFile[]
  /** The numbers of the files ticked. */
  picked: ReadonlySet<number>
  /** For a post downloaded before that left files out: those files, marked Not Picked, the others Downloaded. */
  leftOut: readonly number[] | null
  /** Downloaded before: without `leftOut`, every file is marked Downloaded. */
  downloadedBefore: boolean
  disabled?: boolean
  /** Cache loaded thumbnails on disk via `previewthumbnail` (for persisted Pending posts). */
  cacheThumbnails?: boolean
  onChange: (picked: Set<number>) => void
}

/**
 * A post's images and videos to pick from, in the view its picker keeps: as pictures (Gallery, cut square, or Masonry,
 * in their own shapes), each with a box, a play mark on videos and its number in the post, or as rows (List). Above
 * them, a box for all of them with how many are ticked, and the view's controls. For a post downloaded before, each
 * file says whether it was downloaded or not picked then.
 */
export function PostFilesStrip({
  files,
  picked,
  leftOut,
  downloadedBefore,
  disabled,
  cacheThumbnails = false,
  onChange,
}: PostFilesStripProps) {
  const allBox = useRef<HTMLInputElement>(null)
  const { layout, change: changeLayout } = usePickerLayout("postFiles")
  const count = files.filter((file) => picked.has(file.number)).length
  const some = count > 0 && count < files.length

  useEffect(() => {
    if (allBox.current) allBox.current.indeterminate = some
  }, [some])

  const { bindContainer, bindOverlay, handleToggle } = useMarqueeSelection({
    enabled: !disabled,
    orderedKeys: files.map((file) => String(file.number)),
    isSelected: (key) => picked.has(Number(key)),
    onCommit: (keys, on) => {
      const next = new Set(picked)
      for (const key of keys) {
        const number = Number(key)
        if (on) next.add(number)
        else next.delete(number)
      }
      onChange(next)
    },
  })

  function toggle(number: number, on: boolean) {
    handleToggle(String(number), on)
  }

  function markOf(number: number): Mark | null {
    if (leftOut) return leftOut.includes(number) ? "notPicked" : "downloaded"
    return downloadedBefore ? "downloaded" : null
  }

  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-2">
        <label className="flex w-fit items-center gap-2 text-fg-secondary">
          <input
            ref={allBox}
            type="checkbox"
            className="size-4 accent-accent"
            aria-label={text.selectAll}
            data-tooltip={text.selectAll}
            checked={count === files.length}
            disabled={disabled}
            onChange={(event) => onChange(new Set(event.target.checked ? files.map((file) => file.number) : []))}
          />
          <span className="whitespace-nowrap tabular-nums">{text.count(count, files.length)}</span>
        </label>
        <PickerViewControls layout={layout} onChange={changeLayout} />
      </div>
      {layout.view === "list" ? (
        <ul ref={bindContainer} className="-mx-2 flex max-h-[min(28rem,50vh)] flex-col overflow-y-auto">
          {files.map((file) => (
            <PostFileRow
              key={file.number}
              file={file}
              picked={picked.has(file.number)}
              mark={markOf(file.number)}
              disabled={disabled}
              cacheThumbnails={cacheThumbnails}
              onToggle={(on) => toggle(file.number, on)}
            />
          ))}
        </ul>
      ) : (
        <MediaTiles
          containerRef={bindContainer}
          tiles={files.map((file) =>
            fileTile(file, picked.has(file.number), markOf(file.number), cacheThumbnails, (on) =>
              toggle(file.number, on),
            ),
          )}
          view={layout.view}
          size={layout.size}
          galleryRatio={1}
          disabled={disabled}
          className="-mx-1 max-h-[min(28rem,50vh)]"
        />
      )}
      <MarqueeOverlay boxRef={bindOverlay} />
    </div>
  )
}

/** A file as a picture: its number at the bottom left, a play mark on a video, and its mark under it. */
function fileTile(
  file: PostFile,
  picked: boolean,
  mark: Mark | null,
  cacheThumbnails: boolean,
  onToggle: (picked: boolean) => void,
): MediaTile {
  const name = text.file(file.number, file.video)
  const { url, fallbackUrl } = cacheThumbnails
    ? cachedPreviewSource(file.thumbnailUrl)
    : { url: file.thumbnailUrl, fallbackUrl: null }
  return {
    key: String(file.number),
    thumbnailUrl: url,
    fallbackThumbnailUrl: fallbackUrl,
    fallbackIcon: file.video ? Film : ImageIcon,
    label: name,
    hint: mark === "notPicked" ? text.notPickedHint : mark === "downloaded" ? text.downloadedHint : name,
    picked,
    ratio: 1,
    badge: <TileLabel>{file.number}</TileLabel>,
    corner: file.video && (
      <span className="block rounded bg-accent-fill p-1 text-on-accent">
        <Play size={10} fill="currentColor" />
      </span>
    ),
    mark:
      mark === "notPicked"
        ? { text: text.notPicked, tone: "notPicked" }
        : mark === "downloaded"
          ? { text: text.downloaded, tone: "done" }
          : null,
    onToggle,
  }
}

interface PostFileRowProps {
  file: PostFile
  picked: boolean
  mark: Mark | null
  disabled?: boolean
  cacheThumbnails?: boolean
  onToggle: (picked: boolean) => void
}

/** A file as a row: its box, a small square of its picture, "Image 3" (its file name as the hover text), its mark and
 * its size. */
function PostFileRow({ file, picked, mark, disabled, cacheThumbnails = false, onToggle }: PostFileRowProps) {
  const { url, fallbackUrl } = cacheThumbnails
    ? cachedPreviewSource(file.thumbnailUrl)
    : { url: file.thumbnailUrl, fallbackUrl: null }
  const { source, advance } = useImageSource(url, fallbackUrl)
  const label = text.file(file.number, file.video)
  const FallbackIcon = file.video ? Film : ImageIcon
  return (
    <li
      data-select-key={String(file.number)}
      data-select-disabled={disabled ? "true" : undefined}
      className="rounded-md"
    >
      <label
        data-tooltip={
          mark === "notPicked" ? text.notPickedHint : mark === "downloaded" ? text.downloadedHint : undefined
        }
        className={classes(
          "flex items-center gap-3 rounded-md px-2 py-1 transition-colors",
          disabled ? "cursor-default" : "cursor-pointer hover:bg-input",
        )}
      >
        <input
          type="checkbox"
          className="size-4 shrink-0 accent-accent"
          aria-label={label}
          checked={picked}
          disabled={disabled}
          onChange={(event) => onToggle(event.target.checked)}
        />
        <span
          className={classes(
            "relative flex size-10 shrink-0 items-center justify-center overflow-hidden rounded bg-input text-fg-muted",
            mark === "notPicked" && "ring-2 ring-accent",
          )}
        >
          {source ? (
            <img
              key={source}
              src={sitePictureUrl(source)}
              alt=""
              draggable={false}
              loading="lazy"
              referrerPolicy="no-referrer"
              className="size-full object-cover"
              onError={advance}
            />
          ) : (
            <FallbackIcon size={16} />
          )}
          {file.video && (
            <span className="absolute right-0.5 bottom-0.5 rounded bg-accent-fill p-0.5 text-on-accent">
              <Play size={8} fill="currentColor" />
            </span>
          )}
        </span>
        <span className={classes("min-w-0 flex-1 truncate", !picked && "text-fg-muted")} data-tooltip={file.name}>
          {label}
        </span>
        {mark && (
          <span
            className={classes(
              "flex shrink-0 items-center gap-1 text-xs",
              mark === "notPicked" ? "font-medium text-accent" : "text-fg-muted",
            )}
          >
            {mark === "downloaded" && <Check size={12} className="shrink-0 text-success" />}
            {mark === "notPicked" ? text.notPicked : text.downloaded}
          </span>
        )}
        {file.size !== undefined && (
          <span className="w-16 shrink-0 text-right text-xs text-fg-secondary tabular-nums">{formatBytes(file.size)}</span>
        )}
      </label>
    </li>
  )
}
