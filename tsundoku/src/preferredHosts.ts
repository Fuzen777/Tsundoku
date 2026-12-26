/** Preferred Hosts with the host at `index` moved by `step` places, or as it was when it can't go there. */
export function movedHost(domains: readonly string[], index: number, step: -1 | 1): string[] {
  const moved = [...domains]
  const target = index + step
  if (index < 0 || index >= moved.length || target < 0 || target >= moved.length) return moved
  const [domain] = moved.splice(index, 1)
  if (domain !== undefined) moved.splice(target, 0, domain)
  return moved
}
