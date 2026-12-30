import type { ReactNode } from "react"

interface SetupScreenProps {
  title: string
  body: string
  children?: ReactNode
  /** The buttons at the bottom right. */
  footer?: ReactNode
}

/** A step of the first-run setup, under its progress: the title, a sentence, the cards and the buttons. Padded, since the
 * progress cuts what's outside a step while it slides, focus outlines included. */
export function SetupScreen({ title, body, children, footer }: SetupScreenProps) {
  return (
    <div className="flex flex-col gap-4 p-1">
      <header>
        <h1 className="text-xl font-semibold">{title}</h1>
        <p className="mt-1 text-fg-secondary">{body}</p>
      </header>
      {children}
      {footer && <footer className="flex justify-end gap-2">{footer}</footer>}
    </div>
  )
}
