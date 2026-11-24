import { useState } from "react";

import type { KillResult } from "../types";

type Props = {
  onKillNode: () => Promise<KillResult>;
  onKillPort: (port: number) => Promise<KillResult>;
  onToast: (text: string) => void;
};

export function DispatcherView({ onKillNode, onKillPort, onToast }: Props) {
  const [port, setPort] = useState("");
  const [busy, setBusy] = useState<"node" | "port" | null>(null);
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");

  const run = (kind: "node" | "port", action: () => Promise<KillResult>) => {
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
        <p className="mt-1.5 mb-3 text-[12px] leading-relaxed text-faint">
          Завершает все процессы node.exe на этой машине — Vite, скрипты, локальные серверы.
        </p>
        <button
          className="soft-btn"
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
