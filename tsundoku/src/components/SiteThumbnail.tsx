import { SiteIcon } from "./SiteIcon"
import { classes } from "./styles"

/** A site's icon where a link's or a download's picture goes when it has none (a file host's, say): centered in the
 * 16:9 box. The box stays empty while there's no icon. Its width comes from `className`. */
export function SiteThumbnail({ page, site, className }: { page: string; site: string; className: string }) {
  return (
    <div
      className={classes("flex aspect-video shrink-0 items-center justify-center rounded-md bg-input", className)}
    >
      <SiteIcon page={page} site={site} className="size-6" />
    </div>
  )
}
