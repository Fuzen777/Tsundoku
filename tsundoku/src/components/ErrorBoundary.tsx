import { Component, type ErrorInfo, type ReactNode } from "react"
import { writeUiDebugLog } from "../api"
import { formatUiError } from "../debugLog"
import { strings } from "../strings"
import { Button } from "./Button"

interface ErrorBoundaryProps {
  children: ReactNode
}

interface ErrorBoundaryState {
  hasError: boolean
}

/** Catches uncaught React render errors, logs a sanitized diagnostic to `Area::Ui`, and offers window reload. */
export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = { hasError: false }

  static getDerivedStateFromError(): ErrorBoundaryState {
    return { hasError: true }
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    const trace = info.componentStack?.trim().split("\n").slice(0, 4).join("\n")
    const detail = trace ? `${formatUiError("React render error", error)}\n${trace}` : formatUiError("React render error", error)
    writeUiDebugLog(detail, false)
  }

  render() {
    if (!this.state.hasError) return this.props.children
    return (
      <div className="flex min-h-screen flex-col items-center justify-center gap-3 bg-bg p-6 text-center text-fg">
        <h1 className="text-xl font-semibold">{strings.settings.errorBoundaryTitle}</h1>
        <p className="max-w-md text-sm text-fg-secondary">{strings.settings.errorBoundaryMessage}</p>
        <Button size="sm" variant="primary" onClick={() => window.location.reload()}>
          {strings.settings.errorBoundaryReload}
        </Button>
      </div>
    )
  }
}
