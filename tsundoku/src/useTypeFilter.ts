import { useState } from "react"
import type { VideoInfo } from "./bindings/VideoInfo"
import { ofType, typeCounts, typeInEffect, type TypeFilter } from "./listingPicker"

/**
 * A picker's type filter over `items`: how many are of each type, the type in effect (the one chosen, while there are
 * several types and some of it, else all) and the items it shows. When `remembered` is provided, the choice survives
 * view/tab switches while the app runs.
 */
export function useTypeFilter<Item extends { video: Pick<VideoInfo, "post" | "files"> }>(
  items: readonly Item[],
  remembered?: { get: () => TypeFilter; set: (next: TypeFilter) => void },
) {
  const [chosen, setChosen] = useState<TypeFilter>(() => remembered?.get() ?? "all")
  const choose = (next: TypeFilter) => {
    remembered?.set(next)
    setChosen(next)
  }
  const counts = typeCounts(items)
  const type = typeInEffect(chosen, counts)
  return { counts, type, choose, shown: ofType(items, type) }
}
