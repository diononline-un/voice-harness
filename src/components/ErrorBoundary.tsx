import React from "react";

export interface ErrorBoundaryProps {
  children: React.ReactNode;
  scope?: string;
}

interface ErrorBoundaryState {
  error: Error | null;
  copied: boolean;
}

/**
 * Catches unexpected React render errors and displays a calm, accessible recovery
 * view instead of unmounting into a blank/transparent desktop window.
 */
export class ErrorBoundary extends React.Component<
  ErrorBoundaryProps,
  ErrorBoundaryState
> {
  public state: ErrorBoundaryState = {
    error: null,
    copied: false,
  };

  public static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { error, copied: false };
  }

  public componentDidCatch(error: Error, info: React.ErrorInfo): void {
    console.error("[Voice Harness ErrorBoundary]", error, info.componentStack);
  }

  private handleReload = (): void => {
    this.setState({ error: null, copied: false });
    if (typeof window !== "undefined" && typeof window.location?.reload === "function") {
      window.location.reload();
    }
  };

  private handleCopyError = async (): Promise<void> => {
    const err = this.state.error;
    if (!err) return;
    const details = `${err.name}: ${err.message}\n${err.stack ?? ""}`.trim();
    try {
      await navigator.clipboard?.writeText(details);
      this.setState({ copied: true });
    } catch {
      // Clipboard may be unavailable in restricted webviews.
    }
  };

  public render(): React.ReactNode {
    const { error, copied } = this.state;
    if (!error) {
      return this.props.children;
    }

    const label = this.props.scope ? `${this.props.scope} view` : "workspace";
    const details = `${error.name}: ${error.message}`.trim();

    return (
      <div className="vh-error-boundary" role="alert" aria-live="assertive">
        <div className="vh-error-boundary-card">
          <h1 className="vh-error-boundary-title">
            Something went wrong in the {label}
          </h1>
          <p className="vh-error-boundary-copy">
            Your local recordings and notes are safe. Reload to recover or copy
            the error details for troubleshooting.
          </p>
          <pre className="vh-error-boundary-details">{details}</pre>
          <div className="vh-error-boundary-actions">
            <button
              type="button"
              className="vh-pill-btn vh-pill-btn-primary"
              onClick={this.handleReload}
            >
              Reload Workspace
            </button>
            <button
              type="button"
              className="vh-pill-btn"
              onClick={() => void this.handleCopyError()}
            >
              {copied ? "Copied Details" : "Copy Error Details"}
            </button>
          </div>
        </div>
      </div>
    );
  }
}
