import { describe, expect, it } from "vitest"
import { placeTooltip } from "./tooltips"

const WINDOW = { width: 1000, height: 800 }

describe("placeTooltip", () => {
  it("centers a tooltip under a control narrower than it", () => {
    const around = { left: 100, top: 100, width: 28, height: 28 }
    expect(placeTooltip({ around, box: { width: 80, height: 24 }, window: WINDOW })).toEqual({ x: 74, y: 134 })
  })

  it("starts a tooltip at the left edge of an element wider than it, such as a title cut short", () => {
    const around = { left: 200, top: 300, width: 600, height: 20 }
    expect(placeTooltip({ around, box: { width: 400, height: 24 }, window: WINDOW })).toEqual({ x: 200, y: 326 })
  })

  it("puts a tooltip over its element when there's no room below", () => {
    const around = { left: 100, top: 760, width: 28, height: 28 }
    expect(placeTooltip({ around, box: { width: 80, height: 24 }, window: WINDOW })).toEqual({ x: 74, y: 730 })
  })

  it("keeps a tooltip 8 px from the window's edges", () => {
    const atLeft = { left: 0, top: 100, width: 28, height: 28 }
    expect(placeTooltip({ around: atLeft, box: { width: 120, height: 24 }, window: WINDOW }).x).toBe(8)
    const atRight = { left: 980, top: 100, width: 20, height: 28 }
    expect(placeTooltip({ around: atRight, box: { width: 120, height: 24 }, window: WINDOW }).x).toBe(872)
  })

  it("puts a tall element's tooltip under the pointer, centered on it", () => {
    const around = { left: 100, top: 100, width: 300, height: 200 }
    const place = placeTooltip({ around, box: { width: 200, height: 40 }, window: WINDOW, pointer: { x: 250, y: 150 } })
    expect(place).toEqual({ x: 150, y: 170 })
  })

  it("puts a tall element's tooltip over the pointer when there's no room below", () => {
    const around = { left: 100, top: 500, width: 300, height: 290 }
    const place = placeTooltip({ around, box: { width: 200, height: 40 }, window: WINDOW, pointer: { x: 250, y: 770 } })
    expect(place).toEqual({ x: 150, y: 724 })
  })

  it("keeps a line of text's tooltip under the line, wherever the pointer is", () => {
    const around = { left: 200, top: 300, width: 600, height: 20 }
    const place = placeTooltip({ around, box: { width: 100, height: 24 }, window: WINDOW, pointer: { x: 700, y: 310 } })
    expect(place).toEqual({ x: 200, y: 326 })
  })
})
