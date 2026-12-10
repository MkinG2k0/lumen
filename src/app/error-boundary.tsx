import { Component, useState, type ErrorInfo, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";

import { api, desktop } from "@shared/api";
import { devLog } from "@shared/lib/dev-log";
import { reloadWindow } from "@shared/ui";

export type CrashDetails = {
  name: string;
  message: string;
  stack: string;
  componentStack: string;
  where: string;
};

type Props = { children: ReactNode };
type State = { crash: CrashDetails | null };

function currentLocation(): string {
  const parts: string[] = [];
  try {
    if (desktop()) {
      parts.push(`окно: ${getCurrentWindow().label}`);
    }
  } catch {
    // ignore
  }
  if (typeof window !== "undefined") {
    const hashOrPath = window.location.hash || window.location.pathname;
    if (hashOrPath && hashOrPath !== "/") {
      parts.push(hashOrPath);
    }
  }
  return parts.join(" · ");
}

export function buildCrashDetails(
  error: unknown,
  componentStack = "",
  where = currentLocation(),
): CrashDetails {
  if (error instanceof Error) {
    return {
      name: error.name || "Error",
      message: error.message || "Интерфейс остановился",
      stack: (error.stack ?? "").trim(),
      componentStack: componentStack.trim(),
      where,
    };
  }
  const text = typeof error === "string" ? error : String(error ?? "Интерфейс остановился");
  return {
    name: "Error",
    message: text || "Интерфейс остановился",
    stack: "",
    componentStack: componentStack.trim(),
    where,
  };
}

export function formatCrashReport(crash: CrashDetails): string {
  const lines: string[] = [`${crash.name}: ${crash.message}`];
  if (crash.where) lines.push(`Место: ${crash.where}`);
  if (crash.stack) {
    lines.push("", "Стек:", crash.stack);
  }
  if (crash.componentStack) {
    lines.push("", "Компоненты React:", crash.componentStack);
  }
  return lines.join("\n");
}

function logCrash(crash: CrashDetails) {
  const summary = `ui-error ${crash.name}: ${crash.message}${crash.where ? ` (${crash.where})` : ""}`;
  devLog(summary);
  if (desktop()) {
    void api.debugLog("error", summary).catch(() => undefined);
    if (crash.stack) {
      void api.debugLog("error", `ui-stack ${crash.stack.slice(0, 380)}`).catch(() => undefined);
    }
    if (crash.componentStack) {
      void api
        .debugLog("error", `ui-tree ${crash.componentStack.replace(/\s+/g, " ").slice(0, 380)}`)
        .catch(() => undefined);
    }
  }
}

export class ErrorBoundary extends Component<Props, State> {
  state: State = { crash: null };

  static getDerivedStateFromError(error: Error): State {
    return { crash: buildCrashDetails(error) };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    const crash = buildCrashDetails(error, info.componentStack ?? "");
    this.setState({ crash });
    logCrash(crash);
  }

  render() {
    if (this.state.crash == null) return this.props.children;
    return <CrashScreen crash={this.state.crash} />;
  }
}

function CrashScreen({ crash }: { crash: CrashDetails }) {
  const [copied, setCopied] = useState(false);
  const fullReport = formatCrashReport(crash);
  const trace = [
    crash.stack ? crash.stack : "",
    crash.componentStack ? `Компоненты:\n${crash.componentStack}` : "",
  ]
    .filter(Boolean)
    .join("\n\n");

  const copyReport = async () => {
    try {
      if (desktop()) {
        await api.writeText(fullReport);
      } else if (typeof navigator !== "undefined" && navigator.clipboard) {
        await navigator.clipboard.writeText(fullReport);
      }
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      // ignore
    }
  };

  return (
    <section className="fixed inset-0 flex overflow-y-auto rounded-[18px] bg-panel p-6">
      <div className="my-auto flex w-full flex-col items-start gap-2.5">
        <div className="flex w-full items-center justify-between gap-2">
          <p className="m-0 text-[11px] tracking-[0.01em] text-muted">Lumen</p>
          {crash.where ? (
            <p className="m-0 font-mono text-[10.5px] text-faint">{crash.where}</p>
          ) : null}
        </div>
        <h1 className="m-0 text-[15px] font-medium tracking-tight text-ink">Интерфейс остановился</h1>
        <p className="m-0 text-[12px] leading-relaxed text-muted">
          Настройки и буфер на диске. Перезагрузка поднимает только это окно.
        </p>
        <div className="w-full rounded-[10px] border border-line bg-surface px-3 py-2">
          <p className="m-0 select-text font-mono text-[11.5px] leading-snug text-ink break-words whitespace-pre-wrap">
            {crash.name}: {crash.message}
          </p>
        </div>
        {trace ? (
          <pre className="m-0 max-h-[38vh] w-full overflow-auto select-text rounded-[10px] border border-line bg-void/60 px-3 py-2 font-mono text-[10.5px] leading-relaxed text-muted break-words whitespace-pre-wrap">
            {trace}
          </pre>
        ) : null}
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            className="inline-flex items-center justify-center rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-2 text-[13px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
            onClick={() => reloadWindow()}
          >
            Перезагрузить
          </button>
          <button
            type="button"
            className="inline-flex items-center justify-center rounded-[10px] border border-line bg-surface px-3 py-2 text-[12px] text-muted transition-[border-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] enabled:hover:text-ink"
            onClick={() => void copyReport()}
          >
            {copied ? "Скопировано" : "Копировать ошибку"}
          </button>
        </div>
        <p className="m-0 text-[11px] text-faint">Если окно не отвечает — Ctrl+Alt+R</p>
      </div>
    </section>
  );
}
