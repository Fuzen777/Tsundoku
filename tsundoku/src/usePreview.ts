import { useCallback, useEffect, useRef, useState } from "react"
import { cancelPreview, fetchPreview, listingKind, openPendingListing } from "./api"
import type { CookieSource } from "./bindings/CookieSource"
import type { FoldedMirror } from "./bindings/FoldedMirror"
import type { ItemKey } from "./bindings/ItemKey"
import type { LinkPreview } from "./bindings/LinkPreview"
import type { Listing } from "./bindings/Listing"
import type { ListingKind } from "./bindings/ListingKind"
import type { ListingProgress } from "./bindings/ListingProgress"
import type { SavedTicks } from "./bindings/SavedTicks"
import type { VideoInfo } from "./bindings/VideoInfo"
import { isCancelled, needsPassword } from "./errors"

export type PreviewState =
  | { stage: "idle" }
  /** `listing` is what the link is when its address says so (a channel, playlist or account), for the waiting text. */
  | {
      stage: "loading"
      link: string
      listing: ListingKind | null
      progress: ListingProgress | null
      cookieSource: CookieSource | null
    }
  /** `password` is the one typed that opened the link, which its download takes too. */
  | {
      stage: "ready"
      preview: LinkPreview
      password: string | null
      savedTicks?: SavedTicks | null
      cookieSource: CookieSource | null
    }
  /** For a link that needs a password: `unlocking` while a typed one is tried, and `tries` counts the wrong ones. */
  | {
      stage: "failed"
      link: string
      error: unknown
      unlocking: boolean
      tries: number
      cookieSource: CookieSource | null
    }

/**
 * The preview card's state. Showing a link replaces whatever was shown, and only the latest link's answer is kept:
 * the core cancels an earlier fetch, and an answer that arrives late is ignored.
 */
export function usePreview(onFoldedMirror?: (folded: FoldedMirror) => void) {
  const [state, setState] = useState<PreviewState>({ stage: "idle" })
  const latestRequest = useRef(0)
  const onFoldedRef = useRef(onFoldedMirror)
  useEffect(() => {
    onFoldedRef.current = onFoldedMirror
  }, [onFoldedMirror])

  const show = useCallback(
    async (
      link: string,
      password: string | null = null,
      pendingId: number | null = null,
      cookieSource: CookieSource | null = null,
    ) => {
      latestRequest.current += 1
      const request = latestRequest.current
      setState({ stage: "loading", link, listing: null, progress: null, cookieSource })
      listingKind(link)
        .then((listing) => {
          if (listing && request === latestRequest.current) {
            setState((current) => (current.stage === "loading" ? { ...current, listing } : current))
          }
        })
        .catch(() => {
          // Only the waiting text would have said more.
        })
      try {
        const preview = await fetchPreview(
          link,
          password,
          pendingId,
          (progress) => {
            if (request === latestRequest.current) {
              setState((current) => (current.stage === "loading" ? { ...current, progress } : current))
            }
          },
          cookieSource,
        )
        if (request === latestRequest.current) {
          if (preview.kind === "foldedMirror") {
            setState({ stage: "idle" })
            onFoldedRef.current?.(preview)
            return
          }
          setState({ stage: "ready", preview, password, savedTicks: null, cookieSource })
        }
      } catch (error) {
        if (request !== latestRequest.current) return
        setState(
          isCancelled(error)
            ? { stage: "idle" }
            : { stage: "failed", link, error, unlocking: false, tries: 0, cookieSource },
        )
      }
    },
    [],
  )

  /** Opens a Pending link's saved listing from disk without flashing the loading state. Returns `true` if opened
   * or superseded by a newer request, `false` when nothing is saved yet so the caller can fall back to fetching. */
  const openPending = useCallback(async (id: number, cookieSource: CookieSource | null = null): Promise<boolean> => {
    latestRequest.current += 1
    const request = latestRequest.current
    void cancelPreview()
    try {
      const saved = await openPendingListing(id)
      if (request !== latestRequest.current) return true
      if (saved) {
        setState({
          stage: "ready",
          preview: { kind: "listing", listing: saved.listing, skipped: saved.skipped },
          password: null,
          savedTicks: saved.ticks,
          cookieSource: saved.listing.more?.cookieSource ?? cookieSource,
        })
        return true
      }
    } catch {
      if (request !== latestRequest.current) return true
    }
    return false
  }, [])

  /** Unlock, for a link that needs a password: reads it again with `password`, keeping the card's field while it's
   * tried, and again after a wrong one. */
  const unlock = useCallback(
    async (password: string) => {
      if (state.stage !== "failed" || !needsPassword(state.error)) return
      const { link, tries, cookieSource } = state
      latestRequest.current += 1
      const request = latestRequest.current
      setState({ ...state, unlocking: true })
      try {
        const preview = await fetchPreview(link, password, null, () => {}, cookieSource)
        if (request === latestRequest.current) {
          if (preview.kind === "foldedMirror") {
            setState({ stage: "idle" })
            onFoldedRef.current?.(preview)
            return
          }
          setState({ stage: "ready", preview, password, cookieSource })
        }
      } catch (error) {
        if (request !== latestRequest.current) return
        setState(
          isCancelled(error)
            ? { stage: "idle" }
            : { stage: "failed", link, error, unlocking: false, tries: tries + 1, cookieSource },
        )
      }
    },
    [state],
  )

  /** Shows a listing as it was kept (`keptPickers`), loaded items and all, without reading it again; a fetch in
   * progress stops. */
  const showListing = useCallback((listing: Listing, skipped: ItemKey[], cookieSource: CookieSource | null = null) => {
    latestRequest.current += 1
    void cancelPreview()
    setState({
      stage: "ready",
      preview: { kind: "listing", listing, skipped },
      password: null,
      cookieSource: listing.more?.cookieSource ?? cookieSource,
    })
  }, [])

  /** Replaces the shown video preview's `VideoInfo` in place (for example after manual remote `.zip` inspection). */
  const updateVideo = useCallback((video: VideoInfo) => {
    setState((current) => {
      if (current.stage !== "ready" || current.preview.kind !== "video") return current
      return { ...current, preview: { ...current.preview, video } }
    })
  }, [])

  /** Closes the card, cancelling a fetch in progress. */
  const close = useCallback(() => {
    latestRequest.current += 1
    void cancelPreview()
    setState({ stage: "idle" })
  }, [])

  return { state, show, openPending, showListing, updateVideo, unlock, close }
}

/** What was dropped on the window: its text (a link, several, or text holding them) and its files, either of which
 * may be missing. A browser often gives both, such as a linked image's file with the link. */
export interface Drop {
  text: string | null
  files: File[]
}

/**
 * Calls `onDrop` with what was dropped anywhere on the window: a link dragged from a browser's address bar, several
 * links, text holding them, or files from File Explorer. Needs `dragDropEnabled: false` in tauri.conf.json, or Tauri
 * takes the drop before the page sees it: WebView2 then gives the page text and files alike, files as `File`s.
 */
export function useLinkDrop(onDrop: (drop: Drop) => void) {
  useEffect(() => {
    function onDragOver(event: DragEvent) {
      const types = event.dataTransfer?.types ?? []
      if (types.includes("text/uri-list") || types.includes("text/plain") || types.includes("Files")) {
        event.preventDefault()
        if (event.dataTransfer) event.dataTransfer.dropEffect = "copy"
      }
    }
    function onDropped(event: DragEvent) {
      const text = droppedText(event.dataTransfer)
      const files = Array.from(event.dataTransfer?.files ?? [])
      if (!text && files.length === 0) return
      // Otherwise a dropped file would open in the window, as in a browser.
      event.preventDefault()
      onDrop({ text, files })
    }
    window.addEventListener("dragover", onDragOver)
    window.addEventListener("drop", onDropped)
    return () => {
      window.removeEventListener("dragover", onDragOver)
      window.removeEventListener("drop", onDropped)
    }
  }, [onDrop])
}

/** The links of a uri-list, one per line (lines starting with # are comments), or else the dropped text. */
function droppedText(data: DataTransfer | null): string | null {
  if (!data) return null
  const fromList = data
    .getData("text/uri-list")
    .split(/\r?\n/)
    .filter((line) => line.trim() && !line.startsWith("#"))
  const text = (fromList.length > 0 ? fromList.join("\n") : data.getData("text/plain")).trim()
  return text || null
}
