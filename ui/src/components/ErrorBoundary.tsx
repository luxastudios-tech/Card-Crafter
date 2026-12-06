import { Component, type ErrorInfo, type ReactNode } from "react";
import { api } from "../api/client";

interface State {
  error: Error | null;
}

/** Catches rendering errors so one broken screen never blanks the whole app. */
export class ErrorBoundary extends Component<{ children: ReactNode }, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    void api.logFrontendError(error.message, `${error.stack ?? ""}\n${info.componentStack ?? ""}`).catch(() => {});
  }

  render() {
    if (this.state.error) {
      return (
        <div className="panel" role="alert">
          <h2>Something went wrong on this screen</h2>
          <p className="muted">{this.state.error.message}</p>
          <p className="muted">The error was written to the log file. Your projects are not affected.</p>
          <button className="primary" onClick={() => this.setState({ error: null })}>
            Try again
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}
