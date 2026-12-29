import devIconSvg from "../src-tauri/icons/dev/icon-dev.svg?raw"
import appIconSvg from "../src-tauri/icons/source.svg?raw"
import { useAppInfo } from "./queries"
import { strings } from "./strings"

/** The running app's name and icon: Tsundoku's, or Tsundoku Dev's. */
export function useIdentity() {
  const isDev = useAppInfo().data?.isDev ?? false
  return { isDev, name: isDev ? strings.devAppName : strings.appName, icon: isDev ? devIconSvg : appIconSvg }
}
