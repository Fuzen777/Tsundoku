import { Link, Pause, Play, RefreshCw, Trash2, X, type LucideIcon } from "lucide-react"
import {
  cancelTheseDownloads,
  clearTheseDownloads,
  restoreClearedDownloads,
  resumeTheseDownloads,
  retryTheseDownloads,
  stopTheseDownloads,
} from "./api"
import type { QueueItem } from "./bindings/QueueItem"
import type { HeadingAction } from "./components/ArrangedList"
import type { CopiedMessages } from "./copyLink"
import { describeDownloadError } from "./errors"
import { strings } from "./strings"
import { confirmTargetForIds } from "./twoStepConfirm"
import type { UndoOffer } from "./undo"

/*
  What can be done at once to the downloads under a heading of the Downloads view: a group's (its right-click menu, and
  its obvious actions as icons after it) and a source's (its right-click menu, beside its own buttons).
*/

/** Pause (those downloading or waiting), Resume (those paused), Retry (those that failed), Copy Links (all), Clear
 * (those finished, which Undo puts back) and Cancel (those not finished, with a two-step confirm, since what they
 * downloaded is deleted). */
export type QueueBatchKind = "pause" | "resume" | "retry" | "copyLinks" | "clear" | "cancel"

/** One of a heading's actions, with the downloads it acts on, and whether it shows as an icon after a group's heading
 * rather than only in its right-click menu. */
export interface QueueBatch {
  kind: QueueBatchKind
  items: QueueItem[]
  inline: boolean
}

/** What a heading offers for its downloads, in its menu's order, each only when some of them fit it. The icons are a
 * source heading's buttons: Pause, Resume and Retry, then × for Cancel while any isn't finished, else for Clear. */
export function queueBatches(items: readonly QueueItem[]): QueueBatch[] {
  const unfinished = items.filter((item) => item.state !== "done")
  const fitting: Record<QueueBatchKind, QueueItem[]> = {
    pause: items.filter((item) => item.state === "running" || item.state === "waiting"),
    resume: items.filter((item) => item.state === "stopped"),
    retry: items.filter((item) => item.state === "failed"),
    copyLinks: [...items],
    clear: items.filter((item) => item.state === "done"),
    cancel: unfinished,
  }
  const cross: QueueBatchKind = unfinished.length > 0 ? "cancel" : "clear"
  const inline = (kind: QueueBatchKind) => kind === "pause" || kind === "resume" || kind === "retry" || kind === cross
  return (Object.keys(fitting) as QueueBatchKind[]).flatMap((kind) =>
    fitting[kind].length > 0 ? [{ kind, items: fitting[kind], inline: inline(kind) }] : [],
  )
}

const ICONS: Record<QueueBatchKind, LucideIcon> = {
  pause: Pause,
  resume: Play,
  retry: RefreshCw,
  copyLinks: Link,
  clear: X,
  cancel: Trash2,
}

/** What a heading's actions need from where it is. */
export interface QueueBatchContext {
  /** Runs an action, showing its error where the heading shows errors. */
  act: (action: () => Promise<unknown>) => void
  offerUndo: (offer: UndoOffer) => void
  copy: (text: string, messages: CopiedMessages) => void
}

/** A heading's actions on its downloads (`queueBatches`), labeled with how many each acts on. */
export function queueBatchActions(items: readonly QueueItem[], context: QueueBatchContext): HeadingAction[] {
  const text = strings.queue.batches
  return queueBatches(items).map(({ kind, items: these, inline }) => {
    const ids = these.map((item) => item.id)
    const run: () => Promise<unknown> = {
      pause: () => stopTheseDownloads(ids),
      resume: () => resumeTheseDownloads(ids),
      retry: () => retryTheseDownloads(ids),
      copyLinks: async () =>
        context.copy(these.map((item) => item.video.url).join("\n"), strings.copyLinks(these.length)),
      clear: () => clearDownloads(ids, context.offerUndo),
      cancel: () => cancelTheseDownloads(ids),
    }[kind]
    return {
      label: text[kind](these.length),
      icon: ICONS[kind],
      inline,
      danger: kind === "cancel",
      ...(kind === "cancel"
        ? {
            confirmLabel: text.confirmCancel(ids.length),
            confirmTarget: confirmTargetForIds(ids),
          }
        : {}),
      onSelect: () => context.act(run),
    }
  })
}

/** Clear Finished for some downloads, then an offer for a few seconds to put them back. */
export async function clearDownloads(ids: number[], offerUndo: (offer: UndoOffer) => void): Promise<void> {
  const cleared = await clearTheseDownloads(ids)
  if (cleared > 0) {
    offerUndo({
      message: strings.queue.cleared(cleared),
      undo: restoreClearedDownloads,
      describeError: describeDownloadError,
    })
  }
}
