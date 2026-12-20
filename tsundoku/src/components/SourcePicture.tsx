import { useState } from "react"
import { sitePictureUrl, watchedPictureUrl } from "../api"
import type { ListingKind } from "../bindings/ListingKind"
import type { PictureCrop } from "../bindings/PictureCrop"
import type { SourcePicture as PickedPicture } from "../bindings/SourcePicture"
import { cropPlacement } from "../pictureCrop"
import { useWatchedSources } from "../queries"
import { ListingPicture } from "./ListingPicker"
import { classes } from "./styles"

interface SourcePictureProps {
  /** The channel, playlist or account, with its listing's own picture. */
  listing: { kind: ListingKind; thumbnailUrl: string | null }
  /** The picture picked for it by hand, if any, shown instead. */
  picture: PickedPicture | null
  /** Small on Cards (default), or compact on single-line Feeds rows. */
  size?: "small" | "compact"
}

/** A watched source's picture, small or compact: the one picked for it, cropped, else its listing's own
 * (`ListingPicture`). The listing's shows too when the picked one doesn't load, or in a browser, where it can't be
 * read. */
export function SourcePicture({ listing, picture, size = "small" }: SourcePictureProps) {
  const url = picture && watchedPictureUrl(picture.file)
  const [failed, setFailed] = useState<string | null>(null)
  if (!picture || !url || failed === url) return <ListingPicture listing={listing} size={size} />
  return <CroppedPicture kind={listing.kind} url={url} crop={picture.crop} size={size} onError={() => setFailed(url)} />
}

/** A channel's, playlist's or account's picture in the Downloads view, which shows the picture picked for it when it's
 * watched. */
export function QueueSourcePicture({ listing }: { listing: { kind: ListingKind; thumbnailUrl: string | null; url: string } }) {
  const { data: sources } = useWatchedSources()
  const picture = sources?.find((source) => source.url === listing.url)?.picture ?? null
  return <SourcePicture listing={listing} picture={picture} />
}

interface CroppedPictureProps {
  kind: ListingKind
  url: string
  crop: PictureCrop
  size?: "small" | "compact"
  onError?: () => void
}

/** `crop` of a picture in a source's small frame (56 px circle or 96 px 16:9 playlist thumbnail) or compact frame
 * (28 px circle or 48×28 px playlist thumbnail). */
export function CroppedPicture({ kind, url, crop, size = "small", onError }: CroppedPictureProps) {
  const frame =
    size === "compact"
      ? kind === "playlist"
        ? "h-7 w-12 rounded"
        : "size-7 rounded-full"
      : kind === "playlist"
        ? "aspect-video w-24 rounded-md"
        : "size-14 rounded-full"
  return (
    <div className={classes("relative shrink-0 overflow-hidden bg-input", frame)}>
      <img
        src={sitePictureUrl(url)}
        alt=""
        referrerPolicy="no-referrer"
        draggable={false}
        className="absolute max-w-none"
        style={cropPlacement(crop)}
        onError={onError}
      />
    </div>
  )
}
