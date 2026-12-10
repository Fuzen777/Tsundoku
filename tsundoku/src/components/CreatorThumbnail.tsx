import { ListingPicture } from "./ListingPicker"
import { classes } from "./styles"

/** A creator's picture where a post's thumbnail goes (`creatorPictures.ts`): round and centered in the 16:9 box, as a
 * listed channel's is. Its width comes from `className`. */
export function CreatorThumbnail({ url, className }: { url: string; className: string }) {
  return (
    <div className={classes("flex aspect-video shrink-0 items-center justify-center", className)}>
      <ListingPicture listing={{ kind: "channel", thumbnailUrl: url }} size="row" />
    </div>
  )
}
