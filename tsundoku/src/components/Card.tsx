import { useContext, type HTMLAttributes, type Ref } from "react"
import { FlatCardContext } from "../tileRows"

/** A raised block inside a view, such as a tool in Settings. Its padding and layout come from `className`; what else a
 * div takes (an id, a double-click) passes through. In the details panel, the outermost one is the panel itself
 * (`FlatCardContext`). */
export function Card({
  className,
  selected = false,
  ref,
  ...props
}: Omit<HTMLAttributes<HTMLDivElement>, "title"> & { selected?: boolean; ref?: Ref<HTMLDivElement> }) {
  const flat = useContext(FlatCardContext)
  const surface = selected ? "rounded-lg border border-accent/45 bg-accent/10" : "rounded-lg border border-line bg-card"
  const card = (
    <div
      ref={ref}
      {...props}
      className={[!flat && surface, className].filter(Boolean).join(" ")}
    />
  )
  return flat ? <FlatCardContext value={false}>{card}</FlatCardContext> : card
}
