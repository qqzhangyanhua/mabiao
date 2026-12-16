import { Component, type ErrorInfo, type ReactNode } from "react";
import { AlertTriangle } from "lucide-react";
import { useI18n } from "../i18n/provider";
import { Button } from "./ui/button";

interface BoundaryCopy {
  title: string;
  hint: string;
  retry: string;
  reload: string;
}

interface InnerProps {
  children: ReactNode;
  copy: BoundaryCopy;
  resetKey?: string;
}

interface InnerState {
  error: Error | null;
}

class ErrorBoundaryInner extends Component<InnerProps, InnerState> {
  state: InnerState = { error: null };

  static getDerivedStateFromError(error: Error): InnerState {
    return { error };
  }

  componentDidUpdate(prevProps: InnerProps) {
    if (this.state.error && prevProps.resetKey !== this.props.resetKey) {
      this.setState({ error: null });
    }
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("Render error caught by ErrorBoundary:", error, info.componentStack);
  }

  handleReset = () => {
    this.setState({ error: null });
  };

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    const { copy } = this.props;
    return (
      <div
        role="alert"
        className="mx-auto my-12 max-w-lg rounded-xl border border-destructive/30 bg-card p-6 shadow-sm"
      >
        <div className="mb-3 flex items-center gap-2 text-destructive">
          <AlertTriangle className="size-5 shrink-0" />
          <h2 className="text-base font-semibold">{copy.title}</h2>
        </div>
        <p className="mb-3 text-sm text-muted-foreground">{copy.hint}</p>
        <pre className="mb-4 max-h-40 overflow-auto rounded-lg bg-muted p-3 text-xs text-foreground">
          {error.message}
        </pre>
        <div className="flex gap-2">
          <Button onClick={this.handleReset}>{copy.retry}</Button>
          <Button variant="outline" onClick={() => window.location.reload()}>
            {copy.reload}
          </Button>
        </div>
      </div>
    );
  }
}

export function ErrorBoundary({ children, resetKey }: { children: ReactNode; resetKey?: string }) {
  const { m } = useI18n();
  return (
    <ErrorBoundaryInner copy={m.errorBoundary} resetKey={resetKey}>
      {children}
    </ErrorBoundaryInner>
  );
}
