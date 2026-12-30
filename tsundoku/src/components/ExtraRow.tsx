import type { ReactNode } from "react"
import { Check } from "lucide-react"

/** One of the first-run setup's extras: what it is and does, with its control on the right. */
export function ExtraRow({ title, detail, children }: { title: string; detail: string; children: ReactNode }) {
  return (
    <div className="flex items-center gap-3 border-t border-line pt-4">
      <div className="min-w-0 flex-1">
        <p className="font-medium">{title}</p>
        <p className="text-xs wrap-anywhere text-fg-secondary">{detail}</p>
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  )
}

/** In place of an extra's button once it's on. */
export function ExtraOn({ label }: { label: string }) {
  return (
    <span className="flex items-center gap-1 text-xs font-medium text-success">
      <Check size={14} />
      {label}
    </span>
  )
}
