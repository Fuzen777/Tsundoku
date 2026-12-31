import type { BrowserRow } from "./bindings/BrowserRow"
import type { BrowserStatus } from "./bindings/BrowserStatus"
import { formatTimeAgo } from "./format"
import { strings } from "./strings"

/** The first browser whose extension has to be installed again, as it's older than the one this Tsundoku ships. */
export function outdatedBrowser(status: BrowserStatus | undefined): BrowserRow | null {
  return status?.browsers.find((row) => row.outdated) ?? null
}

/** The row of a browser by its name, as what waits for one gives it. */
export function browserRow(status: BrowserStatus | undefined, name: string | null): BrowserRow | null {
  const wanted = name?.toLowerCase()
  return status?.browsers.find((row) => row.name.toLowerCase() === wanted) ?? null
}

/** Where a browser stands, under its name: which extension it has and when it last connected, or that it has none. */
export function describeBrowserRow({ last, connected }: Pick<BrowserRow, "last" | "connected">): string {
  const text = strings.settings.browser.rows
  if (!last) return text.notSetUp
  const extension = last.extension ?? "?"
  return connected ? text.connectedNow(extension) : text.connectedAgo(extension, formatTimeAgo(last.at / 1000))
}
