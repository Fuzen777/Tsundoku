import { Trash2, X } from "lucide-react"
import { describe, expect, it, vi } from "vitest"
import type { QueueItem } from "./bindings/QueueItem"
import type { QueueState } from "./bindings/QueueState"
import { queueBatchActions, queueBatches } from "./queueBatches"

function item(id: number, state: QueueState): QueueItem {
  return { id, state } as QueueItem
}

/** Each batch's kind, the IDs of the downloads it acts on, and whether it's an icon after the heading. */
function batchesOf(items: QueueItem[]) {
  return queueBatches(items).map(({ kind, items: these, inline }) => ({ kind, ids: these.map(({ id }) => id), inline }))
}

describe("queueBatches", () => {
  it("gives a group of every state its source heading's icons, × cancelling what isn't finished", () => {
    const items = [item(1, "running"), item(2, "waiting"), item(3, "stopped"), item(4, "failed"), item(5, "done")]
    expect(batchesOf(items)).toEqual([
      { kind: "pause", ids: [1, 2], inline: true },
      { kind: "resume", ids: [3], inline: true },
      { kind: "retry", ids: [4], inline: true },
      { kind: "copyLinks", ids: [1, 2, 3, 4, 5], inline: false },
      { kind: "clear", ids: [5], inline: false },
      { kind: "cancel", ids: [1, 2, 3, 4], inline: true },
    ])
  })

  it("clears with × once every one is finished", () => {
    expect(batchesOf([item(1, "done"), item(2, "done")])).toEqual([
      { kind: "copyLinks", ids: [1, 2], inline: false },
      { kind: "clear", ids: [1, 2], inline: true },
    ])
  })

  it("retries and cancels failed downloads", () => {
    expect(batchesOf([item(1, "failed")])).toEqual([
      { kind: "retry", ids: [1], inline: true },
      { kind: "copyLinks", ids: [1], inline: false },
      { kind: "cancel", ids: [1], inline: true },
    ])
  })

  it("uses neutral X for Clear and danger Trash2 for Cancel in batch actions", () => {
    const context = {
      act: vi.fn(),
      offerUndo: vi.fn(),
      copy: vi.fn(),
    }

    const doneOnly = queueBatchActions([item(1, "done")], context)
    const doneClear = doneOnly.find((action) => action.inline)
    expect(doneClear?.icon).toBe(X)
    expect(doneClear && "danger" in doneClear ? doneClear.danger : undefined).toBe(false)

    const mixed = queueBatchActions([item(1, "running"), item(2, "done")], context)
    const mixedCancel = mixed.find((action) => action.inline && action.icon === Trash2)
    const mixedClear = mixed.find((action) => !action.inline && action.icon === X)
    expect(mixedCancel && "danger" in mixedCancel ? mixedCancel.danger : undefined).toBe(true)
    expect(mixedCancel && "confirmLabel" in mixedCancel ? mixedCancel.confirmLabel : undefined).toBe(
      "Click again to cancel 1 download",
    )
    expect(mixedCancel && "confirmTarget" in mixedCancel ? mixedCancel.confirmTarget : undefined).toBe("1")
    expect(mixedClear && "danger" in mixedClear ? mixedClear.danger : undefined).toBe(false)

    const four = queueBatchActions(
      [item(1, "running"), item(2, "waiting"), item(3, "stopped"), item(4, "failed")],
      context,
    )
    const fourCancel = four.find((action) => action.inline && action.icon === Trash2)
    expect(fourCancel && "confirmLabel" in fourCancel ? fourCancel.confirmLabel : undefined).toBe(
      "Click again to cancel 4 downloads",
    )
    expect(fourCancel && "confirmTarget" in fourCancel ? fourCancel.confirmTarget : undefined).toBe("1,2,3,4")
  })
})
