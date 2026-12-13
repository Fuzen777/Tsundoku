import { createPortal } from "react-dom"
import type { Ref } from "react"

/**
 * Translucent marquee drag rectangle rendered in a body portal so virtualized lists or CSS transforms never offset its
 * fixed viewport coordinates. Hidden until a marquee drag starts (`useMarqueeSelection`).
 */
export function MarqueeOverlay({ boxRef }: { boxRef: Ref<HTMLDivElement> }) {
  return createPortal(
    <div
      ref={boxRef}
      data-marquee-box
      aria-hidden
      className="pointer-events-none fixed z-40 hidden rounded-xs border border-accent bg-accent/15"
    />,
    document.body,
  )
}
