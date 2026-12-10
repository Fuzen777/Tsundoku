import { useCallback } from "react"
import { copyText } from "./api"
import { strings } from "./strings"
import { useOfferToast } from "./undo"

/** What a toast says once something is copied, or once copying failed. */
export interface CopiedMessages {
  copied: string
  failed: string
}

/** Copies text and says how it went in the toast. The clipboard watcher leaves alone what Tsundoku itself copies, so
 * a link copied doesn't come back to Pending. */
export function useCopy(): (text: string, messages: CopiedMessages) => void {
  const offerToast = useOfferToast()
  return useCallback(
    (text: string, messages: CopiedMessages) => {
      copyText(text).then(
        () => offerToast({ message: messages.copied }),
        () => offerToast({ message: messages.failed }),
      )
    },
    [offerToast],
  )
}

/** Copy Link, on a row (also in the details panel) and in a picture's right-click menu: copies the link and says so
 * in the toast. */
export function useCopyLink(): (link: string) => void {
  const copy = useCopy()
  return useCallback((link: string) => copy(link, strings.copyLink), [copy])
}
