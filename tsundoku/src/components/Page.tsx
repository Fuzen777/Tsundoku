import { useCallback, useState, type ReactNode, type Ref, type UIEventHandler } from "react"
import type { QuickSettingsViewId } from "../settingsCatalog"
import { assignRef, PageScrollContext } from "../virtualRows"
import { classes } from "./styles"
import { ViewSettingsButton } from "./ViewSettingsPopover"

interface PageProps {
  title: string
  /** Buttons for the whole view, on the title's right. */
  actions?: ReactNode
  /** How the view shows its list (`PickerViewControls`), at the header's right end, after the actions, so it stays
   * where it is whatever the actions are, and in sight however far the list is scrolled. */
  viewControls?: ReactNode
  /** Context-aware quick-settings gear popover anchored at the far right of the header. */
  quickSettings?: QuickSettingsViewId
  /** Between the header and the content, not scrolling with it: a card the view lays over its list, such as the
   * Torrents view's files picker, which takes at most 60% of the window and leaves the rest to the list. */
  top?: ReactNode
  /** The element that scrolls, for a view that draws only the rows on screen. */
  scrollRef?: Ref<HTMLDivElement>
  /** Called as the content scrolls, such as for Settings to tell the sidebar which section shows. */
  onScroll?: UIEventHandler<HTMLDivElement>
  children?: ReactNode
}

/** A view's frame: its title, then content that scrolls on its own. */
export function Page({ title, actions, viewControls, quickSettings, top, scrollRef, onScroll, children }: PageProps) {
  const [scrollEl, setScrollEl] = useState<HTMLDivElement | null>(null)
  const bindScroll = useCallback(
    (node: HTMLDivElement | null) => {
      setScrollEl((current) => (current === node ? current : node))
      return assignRef(scrollRef, node)
    },
    [scrollRef],
  )

  return (
    <section className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 px-6 pt-5 pb-3">
        <h1 className="text-xl font-semibold">{title}</h1>
        {(actions || viewControls || quickSettings) && (
          <div className="flex flex-wrap items-center justify-end gap-2">
            {actions}
            {/* Set apart from the actions, and wrapping under them as one when the window is narrow. */}
            {viewControls && <div className={actions ? "ml-2" : undefined}>{viewControls}</div>}
            {quickSettings && <ViewSettingsButton view={quickSettings} />}
          </div>
        )}
      </header>
      {/* Hidden while it has nothing to show (or shows it elsewhere, as a full page), so it takes no room. It gives up
          room before the content does, which keeps 10 rem under it (the details panel may take the rest). */}
      {top && <div className="flex min-h-0 flex-col px-6 pb-3 empty:hidden">{top}</div>}
      {/* The scrollbar's room is kept while there's nothing to scroll, so nothing moves sideways when it comes: a list
          growing longer, or the details panel taking room from it. */}
      <div
        ref={bindScroll}
        onScroll={onScroll}
        className={classes(
          "flex-1 overflow-auto px-6 pb-6 [scrollbar-gutter:stable]",
          top ? "min-h-40" : "min-h-0",
        )}
      >
        <PageScrollContext value={scrollEl}>{children}</PageScrollContext>
      </div>
    </section>
  )
}
