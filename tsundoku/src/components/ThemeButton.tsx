import { Moon, Sun, SunMoon, type LucideIcon } from "lucide-react"
import type { Theme } from "../bindings/Theme"
import { useAppearanceOptions, useSaveAppearanceOptions } from "../queries"
import { strings } from "../strings"
import { toggledTheme, useWindowsDark } from "../theme"
import { IconButton } from "./IconButton"

/** The theme picked, as the button shows it. */
const ICONS: Record<Theme, LucideIcon> = { light: Sun, dark: Moon, auto: SunMoon }

/**
 * The title bar's theme button, before the window's caption buttons: a click switches between light and dark (from
 * Windows' own under Auto), a right-click (or the keyboard's menu key) goes back to Auto. It saves Settings →
 * Appearance's theme, which shows the same choice.
 */
export function ThemeButton() {
  const { data: options } = useAppearanceOptions()
  const { save } = useSaveAppearanceOptions()
  const windowsDark = useWindowsDark()
  const theme = options?.theme ?? "auto"
  const next = toggledTheme(theme, windowsDark)
  const text = strings.themeButton
  const label = [
    next === "light" ? text.toLight : text.toDark,
    theme === "auto" ? text.followingWindows : text.rightClickForAuto,
  ].join("\n")
  return (
    <IconButton
      label={label}
      icon={ICONS[theme]}
      onClick={() => void save({ theme: next })}
      onContextMenu={(event) => {
        event.preventDefault()
        if (theme !== "auto") void save({ theme: "auto" })
      }}
    />
  )
}
