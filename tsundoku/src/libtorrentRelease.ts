import { useEffect, useRef } from "react"
import { openWebPage } from "./api"
import { useLibtorrentRelease } from "./queries"
import { strings } from "./strings"
import type { ToastOffer } from "./undo"

/** In a copy that looks (a dev build, a portable copy built on a PC), a libtorrent release newer than the one built in
 * is announced in a toast, once for each version (the core says which is new); Settings → About keeps saying it. */
export function useLibtorrentAnnouncement(offerToast: (offer: ToastOffer) => void) {
  const { data: notice } = useLibtorrentRelease()
  // React's strict mode runs effects twice in a dev build: one toast still.
  const announced = useRef<string | null>(null)
  useEffect(() => {
    const newer = notice?.newer
    if (!notice?.announce || !newer || announced.current === newer.version) return
    announced.current = newer.version
    offerToast({
      message: strings.libtorrentRelease.newer(newer.version, notice.linked),
      action: { label: strings.libtorrentRelease.releasePage, run: () => openWebPage(newer.page) },
    })
  }, [notice, offerToast])
}
