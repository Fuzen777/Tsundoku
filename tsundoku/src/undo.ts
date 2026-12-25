import { useCallback } from "react"
import { useToast } from "@fuzen/ui/react"
import type { ErrorDescription } from "./errors"
import { strings } from "./strings"

/** What the toast shows: what was done, and optionally one action about it. */
export interface ToastOffer {
  /** What was done, as the toast says it: "Removed 12 links". */
  message: string
  /** Undo, or another way on ("Open in Pending"), or none for a toast that only says what was done ("Link copied").
   * One that answers a promise shows it running, and closes the toast once it's done; when it fails, the toast says
   * why and stays. */
  action?: { label: string; run: () => Promise<void> | void }
  /** Turns a failure of the action into a sentence. Without it, a failure closes the toast. */
  describeError?: (error: unknown) => ErrorDescription
}

/** Thin adapter over `@fuzen/ui`'s single `ToastProvider` stack so existing callers stay unchanged. */
export function useOfferToast(): (offer: ToastOffer) => void {
  const toast = useToast()
  return useCallback(
    (offer: ToastOffer) => {
      toast.show({
        tone: "info",
        title: offer.message,
        action: offer.action
          ? {
              label: offer.action.label,
              onClick: offer.action.run,
              describeError: offer.describeError
                ? (error) => {
                    const described = offer.describeError!(error)
                    return { title: described.message, detail: described.detail }
                  }
                : undefined,
            }
          : undefined,
      })
    },
    [toast],
  )
}

/** What a view hands the toast once it has removed something. */
export interface UndoOffer {
  /** What was done, as the toast says it: "Removed 12 links". */
  message: string
  /** Puts back what was removed. */
  undo: () => Promise<void>
  /** Turns a failure of `undo` into a sentence. */
  describeError: (error: unknown) => ErrorDescription
}

/** Shows the toast for a removal, with Undo. */
export function useOfferUndo(): (offer: UndoOffer) => void {
  const offerToast = useOfferToast()
  return useCallback(
    ({ message, undo, describeError }: UndoOffer) =>
      offerToast({ message, action: { label: strings.undoToast.undo, run: undo }, describeError }),
    [offerToast],
  )
}
