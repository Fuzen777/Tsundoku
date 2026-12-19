import { describe, expect, it, vi } from "vitest"
import { filterChapterResetTarget } from "./chapters"
import { MIDDLE_MOUSE_BUTTON, middleClickClearProps, type MiddleClickEvent } from "./middleClickClear"

function fakeEvent(button: number): MiddleClickEvent & {
  preventDefault: ReturnType<typeof vi.fn<() => void>>
  stopPropagation: ReturnType<typeof vi.fn<() => void>>
} {
  return {
    button,
    preventDefault: vi.fn<() => void>(),
    stopPropagation: vi.fn<() => void>(),
  }
}

describe("middleClickClearProps", () => {
  it("prevents autoscroll on mousedown and clears on auxclick for middle button when active", () => {
    const onClear = vi.fn()
    const props = middleClickClearProps(onClear)

    const down = fakeEvent(MIDDLE_MOUSE_BUTTON)
    props.onMouseDown(down)
    expect(down.preventDefault).toHaveBeenCalledTimes(1)
    expect(down.stopPropagation).not.toHaveBeenCalled()
    expect(onClear).not.toHaveBeenCalled()

    const aux = fakeEvent(MIDDLE_MOUSE_BUTTON)
    props.onAuxClick(aux)
    expect(aux.preventDefault).toHaveBeenCalledTimes(1)
    expect(aux.stopPropagation).toHaveBeenCalledTimes(1)
    expect(onClear).toHaveBeenCalledTimes(1)
  })

  it("ignores left and right mouse buttons", () => {
    const onClear = vi.fn()
    const props = middleClickClearProps(onClear)

    for (const button of [0, 2]) {
      const down = fakeEvent(button)
      const aux = fakeEvent(button)
      props.onMouseDown(down)
      props.onAuxClick(aux)
      expect(down.preventDefault).not.toHaveBeenCalled()
      expect(aux.preventDefault).not.toHaveBeenCalled()
      expect(aux.stopPropagation).not.toHaveBeenCalled()
    }
    expect(onClear).not.toHaveBeenCalled()
  })

  it("suppresses autoscroll without clearing when inactive by default", () => {
    const onClear = vi.fn()
    const props = middleClickClearProps(onClear, { active: false })

    const down = fakeEvent(MIDDLE_MOUSE_BUTTON)
    const aux = fakeEvent(MIDDLE_MOUSE_BUTTON)
    props.onMouseDown(down)
    props.onAuxClick(aux)

    expect(down.preventDefault).toHaveBeenCalledTimes(1)
    expect(aux.preventDefault).toHaveBeenCalledTimes(1)
    expect(aux.stopPropagation).not.toHaveBeenCalled()
    expect(onClear).not.toHaveBeenCalled()
  })

  it("can leave inactive middle clicks untouched when preventAutoscrollWhenInactive is false", () => {
    const onClear = vi.fn()
    const props = middleClickClearProps(onClear, { active: false, preventAutoscrollWhenInactive: false })

    const down = fakeEvent(MIDDLE_MOUSE_BUTTON)
    const aux = fakeEvent(MIDDLE_MOUSE_BUTTON)
    props.onMouseDown(down)
    props.onAuxClick(aux)

    expect(down.preventDefault).not.toHaveBeenCalled()
    expect(aux.preventDefault).not.toHaveBeenCalled()
    expect(onClear).not.toHaveBeenCalled()
  })

  it("supports chip removal, secondary-only filter clearing, and search/date reset callbacks", () => {
    const state = {
      filtersOpen: true,
      origin: "browser" as string | null,
      search: "zoo",
      site: "youtube",
      dates: "week",
      files: "present" as string | null,
    }

    const chipProps = middleClickClearProps(() => {
      state.site = ""
    })
    chipProps.onAuxClick(fakeEvent(MIDDLE_MOUSE_BUTTON))
    expect(state.site).toBe("")

    const clearSecondary = middleClickClearProps(() => {
      state.dates = "any"
      state.files = null
    })
    clearSecondary.onAuxClick(fakeEvent(MIDDLE_MOUSE_BUTTON))
    expect(state.dates).toBe("any")
    expect(state.files).toBeNull()
    expect(state.filtersOpen).toBe(true)
    expect(state.origin).toBe("browser")
    expect(state.search).toBe("zoo")

    const searchProps = middleClickClearProps(() => {
      state.search = ""
    }, { active: state.search.length > 0 })
    searchProps.onAuxClick(fakeEvent(MIDDLE_MOUSE_BUTTON))
    expect(state.search).toBe("")
  })
})

describe("filterChapterResetTarget", () => {
  it("resets an active non-default filter chapter back to the default filter", () => {
    expect(filterChapterResetTarget("downloading", "downloading", "all")).toBe("all")
    expect(filterChapterResetTarget("paused", "paused", "all")).toBe("all")
  })

  it("marks the active default filter as null so autoscroll is suppressed as a no-op", () => {
    expect(filterChapterResetTarget("all", "all", "all")).toBeNull()
  })

  it("leaves inactive filter chapters and views without a default filter undefined", () => {
    expect(filterChapterResetTarget("downloading", "all", "all")).toBeUndefined()
    expect(filterChapterResetTarget("all", "paused", "all")).toBeUndefined()
    expect(filterChapterResetTarget("downloading", "downloading")).toBeUndefined()
  })
})
