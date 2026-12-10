import { creatorPictureUrl } from "./api"
import type { HistoryVideo } from "./bindings/HistoryVideo"
import type { PendingLink } from "./bindings/PendingLink"

/** What a link or a History item shows for a picture: its own (`thumbnail`, shown as a thumbnail is), else its
 * creator's (`creator`, round, as a channel's is), else none. */
export type PostPicture = { kind: "thumbnail"; url: string } | { kind: "creator"; url: string } | null

/** The first of `own` there is, else the creator's picture. */
export function postPicture(own: readonly (string | null | undefined)[], creatorUrl: string | null): PostPicture {
  const url = own.find((candidate): candidate is string => !!candidate)
  if (url) return { kind: "thumbnail", url }
  return creatorUrl ? { kind: "creator", url: creatorUrl } : null
}

/** A pending link's picture: the post's own once read, else the cover a site shows for a post that can't be read
 * (Fanbox's), else its creator's (Patreon's, Fanbox's), kept once for all their links. */
export function pendingPicture(link: PendingLink, urlOf: (file: string) => string | null = creatorPictureUrl) {
  return postPicture(
    [link.preview?.video.thumbnailUrl, link.creator?.coverUrl],
    link.creatorPicture ? urlOf(link.creatorPicture) : null,
  )
}

/** A History item's picture when it has none of its own (`thumbnailFile` nor `thumbnailUrl`): its creator's. */
export function historyCreatorPicture(
  video: Pick<HistoryVideo, "thumbnailFile" | "thumbnailUrl" | "creatorPicture">,
  urlOf: (file: string) => string | null = creatorPictureUrl,
): string | null {
  const picture = postPicture(
    [video.thumbnailFile, video.thumbnailUrl],
    video.creatorPicture ? urlOf(video.creatorPicture) : null,
  )
  return picture?.kind === "creator" ? picture.url : null
}
