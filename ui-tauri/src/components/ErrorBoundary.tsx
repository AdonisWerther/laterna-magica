import { Component, type ErrorInfo, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { RotateCw, X } from "lucide-react";

interface ErrorBoundaryState {
  error: Error | null;
}

export class ErrorBoundary extends Component<{ children: ReactNode }, ErrorBoundaryState> {
  state: ErrorBoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("Laterna Magica UI error:", error, info);
  }

  render() {
    if (!this.state.error) {
      return this.props.children;
    }

    const win = getCurrentWindow();
    return (
      <div
        style={{
          width: "100vw",
          height: "100vh",
          background: "radial-gradient(circle at 40% 35%, #1d222c 0%, #0c0e12 75%)",
          color: "#eceff4",
          display: "flex",
          flexDirection: "column",
        }}
      >
        <div
          data-tauri-drag-region
          style={{
            height: 46,
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            padding: "0 8px 0 16px",
            borderBottom: "1px solid rgba(255,255,255,0.09)",
            background: "rgba(24,28,36,0.68)",
          }}
        >
          <span data-tauri-drag-region style={{ fontWeight: 600, fontSize: 13.5 }}>
            Laterna Magica — Fehlerwiederherstellung
          </span>
          <button
            type="button"
            className="win-btn close"
            onClick={() => void win.close()}
            title="Schließen"
          >
            <X size={14} />
          </button>
        </div>

        <div
          style={{
            flex: 1,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            padding: 24,
          }}
        >
          <div className="glass-panel" style={{ width: 520, maxWidth: "92vw", padding: 22, display: "flex", flexDirection: "column", gap: 12 }}>
            <div style={{ fontSize: 15, fontWeight: 600 }}>Oberflächenfehler abgefangen</div>
            <div style={{ fontSize: 12, color: "rgba(232,236,243,0.72)" }}>
              Die App ist nicht abgestürzt — ein UI-Fehler wurde sicher abgefangen.
            </div>
            <pre
              className="thin-scroll"
              style={{
                margin: 0,
                padding: 10,
                maxHeight: 160,
                borderRadius: 7,
                background: "rgba(0,0,0,0.4)",
                border: "1px solid rgba(240,88,88,0.35)",
                color: "#ffb4b4",
                fontFamily: "var(--font-mono)",
                fontSize: 11,
                whiteSpace: "pre-wrap",
                userSelect: "text",
              }}
            >
              {this.state.error.message || String(this.state.error)}
            </pre>
            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
              <button
                type="button"
                className="glass-chip"
                style={{ height: 30, padding: "0 12px", fontSize: 12 }}
                onClick={() => void win.close()}
              >
                Schließen
              </button>
              <button
                type="button"
                className="glass-export-btn"
                style={{ height: 30 }}
                onClick={() => window.location.reload()}
              >
                <RotateCw size={12.5} />
                <span>Neu laden</span>
              </button>
            </div>
          </div>
        </div>
      </div>
    );
  }
}
