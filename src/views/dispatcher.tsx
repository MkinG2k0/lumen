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
    <div className="flex flex-col gap-6 px-1 pt-1">
      <section>
        <h2 className="mb-2 text-[12px] text-faint">Node.js</h2>
        <p className="mb-3 text-[12px] leading-relaxed text-muted">
          Завершает все процессы node.exe на этой машине — Vite, скрипты, локальные серверы.
        </p>
        <button className="quiet" disabled={busy != null} onClick={() => run("node", onKillNode)}>
          {busy === "node" ? "Закрываю…" : "Закрыть все Node.js"}
        </button>
      </section>

      <section>
        <h2 className="mb-2 text-[12px] text-faint">Порт</h2>
        <p className="mb-3 text-[12px] leading-relaxed text-muted">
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
          <button className="quiet" disabled={busy != null || !port} onClick={closePort}>
            {busy === "port" ? "Закрываю…" : "Закрыть"}
          </button>
        </div>
      </section>

      {status && <p className="text-[12px] text-muted">{status}</p>}
      {error && <p className="text-[12px] text-muted">{error}</p>}
    </div>
  );
}
