import type { ReactNode } from "react"
import { useQuery } from "@tanstack/react-query"
import { ToastProvider } from "@fuzen/ui/react"
import { getAddingOptions, queryKeys } from "../api"
import { prefersReducedMotion } from "../motion"

/** Wraps the app in `@fuzen/ui`'s single toast stack, synced live to Settings → Notifications. */
export function NotificationProvider({ children }: { children: ReactNode }) {
  const { data } = useQuery({
    queryKey: queryKeys.addingOptions,
    queryFn: getAddingOptions,
  })
  return (
    <ToastProvider
      bottomOffset={16}
      showCountdown={data?.notificationShowCountdown ?? true}
      sound={data?.notificationSound ?? false}
      keepHistory={data?.notificationKeepHistory ?? true}
      reducedMotion={prefersReducedMotion()}
    >
      {children}
    </ToastProvider>
  )
}
