import { Component, type ReactNode } from "react";

import { devLog } from "../lib/dev-log";
import { reloadWindow } from "../shared/reload";

type Props = { children: ReactNode };
type State = { message: string | null };

export class ErrorBoundary extends Component<Props, State> {
  state: State = { message: null };

  static getDerivedStateFromError(error: Error): State {
    return { message: error.message || "Интерфейс остановился" };
  }

  componentDidCatch(error: Error) {
    devLog(`ui-error ${error.name}: ${error.message}`);
  }

  render() {
    if (this.state.message == null) return this.props.children;
    return <CrashScreen message={this.state.message} />;
  }
}

function CrashScreen({ message }: { message: string }) {
  return (
    <section className="fixed inset-0 flex flex-col items-start justify-center gap-3 overflow-hidden rounded-[18px] bg-panel px-6">
      <p className="m-0 text-[11px] tracking-[0.01em] text-muted">Lumen</p>
      <h1 className="m-0 text-[15px] font-medium tracking-tight text-ink">Интерфейс остановился</h1>
      <p className="m-0 max-w-[36ch] text-[12px] leading-relaxed text-muted">
        Настройки и буфер на диске. Перезагрузка поднимает только это окно.
      </p>
      <button
        type="button"
        className="inline-flex items-center justify-center rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-2 text-[13px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
        onClick={() => reloadWindow()}
      >
        Перезагрузить
      </button>
      <p className="m-0 max-w-[42ch] truncate text-[11px] text-faint">{message}</p>
      <p className="m-0 text-[11px] text-faint">Если окно не отвечает — Ctrl+Alt+R</p>
    </section>
  );
}
