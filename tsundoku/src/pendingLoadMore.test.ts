import { describe, expect, it, vi } from "vitest"
import type { PendingLoadMoreEvent } from "./bindings/PendingLoadMoreEvent"
import { dispatchPendingLoadMoreEvent, subscribePendingLoadMore } from "./pendingLoadMore"

describe("pendingLoadMore event router", () => {
  it("routes events only to subscribers for the matching Pending link ID", () => {
    const handlerA = vi.fn()
    const handlerB = vi.fn()
    const unsubA = subscribePendingLoadMore(10, handlerA)
    const unsubB = subscribePendingLoadMore(20, handlerB)

    const resumedA: PendingLoadMoreEvent = { kind: "resumed", id: 10 }
    const finishedB: PendingLoadMoreEvent = { kind: "finished", id: 20, error: null, itemCount: 50 }
    const other: PendingLoadMoreEvent = { kind: "resumed", id: 30 }

    dispatchPendingLoadMoreEvent(resumedA)
    dispatchPendingLoadMoreEvent(finishedB)
    dispatchPendingLoadMoreEvent(other)

    expect(handlerA).toHaveBeenCalledTimes(1)
    expect(handlerA).toHaveBeenCalledWith(resumedA)
    expect(handlerB).toHaveBeenCalledTimes(1)
    expect(handlerB).toHaveBeenCalledWith(finishedB)

    unsubA()
    dispatchPendingLoadMoreEvent(resumedA)
    expect(handlerA).toHaveBeenCalledTimes(1)

    unsubB()
  })

  it("supports multiple listeners for the same ID and unsubscribes independently", () => {
    const first = vi.fn()
    const second = vi.fn()
    const unsubFirst = subscribePendingLoadMore(7, first)
    const unsubSecond = subscribePendingLoadMore(7, second)

    const event: PendingLoadMoreEvent = { kind: "finished", id: 7, error: null, itemCount: 12 }
    dispatchPendingLoadMoreEvent(event)
    expect(first).toHaveBeenCalledWith(event)
    expect(second).toHaveBeenCalledWith(event)

    unsubFirst()
    dispatchPendingLoadMoreEvent(event)
    expect(first).toHaveBeenCalledTimes(1)
    expect(second).toHaveBeenCalledTimes(2)

    unsubSecond()
  })
})
