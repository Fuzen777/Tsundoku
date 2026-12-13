import { classes } from "./styles"
import { sitePictureUrl } from "../api"
import { useImageSource } from "../previewThumbnails"

interface ThumbnailProps {
  url: string | null
  /** Shown when `url` doesn't load, such as the site's picture when the thumbnail kept in the data folder is gone. */
  fallbackUrl?: string | null
  className: string
}

/**
 * A video's thumbnail in a 16:9 tile: `url`, else `fallbackUrl`, else the empty tile when it has none or neither
 * loads. Its width comes from `className`.
 */
export function Thumbnail({ url, fallbackUrl = null, className }: ThumbnailProps) {
  const { source, advance } = useImageSource(url, fallbackUrl)
  return (
    <div className={classes("aspect-video shrink-0 overflow-hidden rounded-md bg-input", className)}>
      {source && (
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
      )}
    </div>
  )
}
