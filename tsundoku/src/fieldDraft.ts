import { useState, type ChangeEvent, type KeyboardEvent } from "react"

/**
 * A text field saved when it's left or Enter is pressed, not at every key (Settings' speed limits, Settings → Torrents'
 * ratio and time): it shows what's typed while it's typed, else `saved`. `commit` saves what was typed and answers
 * whether it did; until it does, what was typed stays. `justSaved` is true from a save until the next key.
 */
export function useFieldDraft(saved: string, commit: (typed: string) => Promise<boolean>) {
  const [typed, setTyped] = useState<string | null>(null)
  const [justSaved, setJustSaved] = useState(false)
  const leave = async () => {
    if (typed === null) return
    if (await commit(typed)) {
      setTyped(null)
      setJustSaved(true)
    }
  }
  return {
    justSaved,
    inputProps: {
      value: typed ?? saved,
      onChange: (event: ChangeEvent<HTMLInputElement>) => {
        setJustSaved(false)
        setTyped(event.target.value)
      },
      onBlur: () => void leave(),
      onKeyDown: (event: KeyboardEvent<HTMLInputElement>) => {
        if (event.key === "Enter") void leave()
      },
    },
  }
}
