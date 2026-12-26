import { describe, expect, it, vi } from "vitest"
import { Pencil, SquareMousePointer, Trash2 } from "lucide-react"
import { strings } from "./strings"
import { withThisItem } from "./thisItemMenu"

const remove = { label: "Remove 2 Links", icon: Trash2, onSelect: vi.fn() }
const rename = { label: "Rename…", icon: Pencil, onSelect: vi.fn() }

describe("withThisItem", () => {
  it("keeps the selection's menu and adds the item's own at its end", () => {
    expect(withThisItem([remove], [rename])).toEqual([
      remove,
      { label: strings.tiles.thisItem, icon: SquareMousePointer, items: [rename] },
    ])
  })

  it("adds no empty submenu", () => {
    expect(withThisItem([remove], [])).toEqual([remove])
  })
})
