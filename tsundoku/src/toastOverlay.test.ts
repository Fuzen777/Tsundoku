import { describe, expect, it } from "vitest"
import type { NotificationToast } from "./bindings/NotificationToast"
import { finishToastExit, notificationTargetLabel, reconcileToastEntries } from "./toastOverlay"

function sample(id: number, overrides: Partial<NotificationToast> = {}): NotificationToast {
  return {
    id,
    kind: "addedToPending",
    tone: "info",
    target: "pending",
    title: "Added to Pending",
    body: `Item ${id}`,
    count: 1,
    revision: 0,
    ...overrides,
  }
}

describe("toastOverlay state helpers", () => {
  it("keeps exiting toasts until their exit animation finishes and removes them on finishToastExit", () => {
    const first = sample(1)
    const second = sample(2, { kind: "addedToTorrents", target: "torrents", title: "Added to Torrents" })
    const initial = reconcileToastEntries([], [first, second])
    expect(initial).toEqual([
      { toast: first, exiting: false },
      { toast: second, exiting: false },
    ])

    const updatedFirst = sample(1, { count: 3, revision: 1, body: "3 links added to Pending." })
    const next = reconcileToastEntries(initial, [updatedFirst])
    expect(next).toEqual([
      { toast: updatedFirst, exiting: false },
      { toast: second, exiting: true },
    ])

    const settled = finishToastExit(next, 2)
    expect(settled).toEqual([{ toast: updatedFirst, exiting: false }])
  })

  it("maps every notification target view to a localized display name", () => {
    expect(notificationTargetLabel("pending")).toBe("Pending")
    expect(notificationTargetLabel("queue")).toBe("Downloads")
    expect(notificationTargetLabel("torrents")).toBe("Torrents")
    expect(notificationTargetLabel("watched")).toBe("Watched")
  })
})
