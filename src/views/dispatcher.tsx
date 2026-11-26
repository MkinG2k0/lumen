import { useState } from "react";

import { formatBytes } from "../lib/format";
import type { KillResult, MachineStats } from "../types";
import { memItems, TopRows } from "./top-load";

type Props = {
  stats: MachineStats;
  onKillNode: () => Promise<KillResult>;
  onKillPort: (port: number) => Promise<KillResult>;
  onKillProgram: (name: string) => Promise<KillResult>;
  onToast: (text: string) => void;
};

export function DispatcherView({ stats, onKillNode, onKillPort, onKillProgram, onToast }: Props) {
  const [port, setPort] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");

  const run = (kind: string, action: () => Promise<KillResult>) => {
    setBusy(kind);
    setError("");
    setStatus("");
    void action()
      .then((result) => {
        setStatus(result.message);
        onToast(result.message);
      })
      .catch((reason: unknown) => {
        setError(reason instanceof Error ? reason.message : "Не закрылось");
      })
      .finally(() => setBusy(null));
  };

  const closePort = () => {
    const value = Number(port);
    if (!Number.isInteger(value) || value < 1 || value > 65535) {
      setError("Укажи порт от 1 до 65535");
      return;
    }
    run("port", () => onKillPort(value));
  };

  return (
    <div className="view-stack">
      <div className="view-summary">
        <span>диспетчер</span>
        {(status || error) && (
          <span className={error ? "view-summary-warn" : "text-faint"}>
            {error || status}
          </span>
        )}
      </div>

      <section className="surface">
        <h2 className="m-0 text-[13px] tracking-tight text-ink">Node.js</h2>
        <p className="mt-1.5 mb-0 text-[12px] leading-relaxed text-faint">
          Завершает все процессы node.exe на этой машине — Vite, скрипты, локальные серверы.
        </p>
        <div className="mt-3 flex items-baseline justify-between gap-3 text-[12px]">
          <span className="text-ink">ОЗУ Node.js</span>
          <span className="font-mono text-[12px] tabular-nums text-muted">
            {(stats.nodeMem ?? 0) > 0 ? formatBytes(stats.nodeMem) : "не запущено"}
          </span>
        </div>
        <TopRows items={memItems(stats.nodeTop ?? [])} busy={busy} onClose={(name) => run(name, () => onKillProgram(name))} />
        <button
          className="soft-btn mt-3"
          disabled={busy != null}
          onClick={() => run("node", onKillNode)}
        >
          {busy === "node" ? "Закрываю…" : "Закрыть все Node.js"}
        </button>
      </section>

      <section className="surface">
        <h2 className="m-0 text-[13px] tracking-tight text-ink">Порт</h2>
        <p className="mt-1.5 mb-3 text-[12px] leading-relaxed text-faint">
          Находит процесс, который слушает указанный TCP-порт, и завершает его.
        </p>
        <div className="flex items-center gap-2">
          <input
            className="field w-28"
            inputMode="numeric"
            placeholder="3000"
            aria-label="Порт"
            value={port}
            onChange={(event) => setPort(event.target.value.replace(/\D/g, "").slice(0, 5))}
            onKeyDown={(event) => {
              if (event.key !== "Enter" || busy != null) return;
              event.preventDefault();
              closePort();
            }}
          />
          <button className="soft-btn" disabled={busy != null || !port} onClick={closePort}>
            {busy === "port" ? "Закрываю…" : "Закрыть"}
          </button>
        </div>
      </section>
    </div>
  );
}
