import { describe, expect, it } from "vitest"
import {
  confirmTargetForIds,
  menuConfirmTarget,
  resolveArmedState,
  stepTwoStepConfirm,
} from "./twoStepConfirm"

describe("twoStepConfirm", () => {
  it("keeps the armed key only while enabled and matching the current target", () => {
    expect(resolveArmedState("1,2", "1,2", true)).toBe("1,2")
    expect(resolveArmedState("1,2", "1,2,3", true)).toBeNull()
    expect(resolveArmedState("1,2", null, true)).toBeNull()
    expect(resolveArmedState("1,2", "1,2", false)).toBeNull()
    expect(resolveArmedState(null, "1,2", true)).toBeNull()
  })

  it("arms on the first click and confirms on the second for the same target", () => {
    const first = stepTwoStepConfirm(null, "1,2", true)
    expect(first).toEqual({ next: "1,2", confirmed: false })

    const second = stepTwoStepConfirm(first.next, "1,2", true)
    expect(second).toEqual({ next: null, confirmed: true })
  })

  it("re-arms instead of confirming when the target changes", () => {
    const step = stepTwoStepConfirm("1,2", "1,2,3", true)
    expect(step).toEqual({ next: "1,2,3", confirmed: false })
  })

  it("does not arm or confirm when disabled or missing a target", () => {
    expect(stepTwoStepConfirm("1,2", "1,2", false)).toEqual({ next: null, confirmed: false })
    expect(stepTwoStepConfirm(null, null, true)).toEqual({ next: null, confirmed: false })
  })

  it("formats link IDs and menu item confirmation targets stably", () => {
    expect(confirmTargetForIds([3, 7, 11])).toBe("3,7,11")
    expect(confirmTargetForIds([])).toBe("")
    expect(menuConfirmTarget(0, { label: "Start 3 Links" })).toBeNull()
    expect(
      menuConfirmTarget(4, {
        label: "Remove 3 Links",
        confirmLabel: "Click again to remove 3 links",
        confirmTarget: "1,2,3",
      }),
    ).toBe("4:1,2,3")
    expect(
      menuConfirmTarget(2, {
        label: "Remove 3 Links",
        confirmLabel: "Click again to remove 3 links",
      }),
    ).toBe("2:Remove 3 Links")
  })
})
