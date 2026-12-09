import { useMemo, useState } from "react";

import { formatBytes } from "@shared/lib/format";
import { notify } from "@shared/notifications";
import type {
  DevStackGroup,
  KillResult,
  ListeningPort,
  MachineStats,
} from "@shared/model/types";
import { DevToolsCard, memItems, TopRows } from "@shared/ui";

type Props = {
  stats: MachineStats;
  ports: ListeningPort[];
  stacks: DevStackGroup[];
  loadingPorts: boolean;
  onRefresh: () => void;
  onKillNode: () => Promise<KillResult>;
  onKillPort: (port: number) => Promise<KillResult>;
  onKillProgram: (name: string) => Promise<KillResult>;
  onKillPid: (pid: number) => Promise<KillResult>;
  onKillDevGroup: (group: string) => Promise<KillResult>;
};

const cardClass =
  "rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3";

const solidButtonClass =
  "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] disabled:opacity-50";

const tabClass =
  "rounded-[10px] border border-transparent px-3 py-1.5 text-[12px] text-muted transition-[background-color,color,border-color] duration-150 hover:text-ink aria-pressed:border-line aria-pressed:bg-surface aria-pressed:text-ink";

export function DispatcherView({
  stats,
  ports,
  stacks,
  loadingPorts,
  onRefresh,
  onKillNode,
  onKillPort,
  onKillProgram,
  onKillPid,
  onKillDevGroup,
}: Props) {
  const [section, setSection] = useState<"processes" | "tools">("processes");
  const [port, setPort] = useState("");
  const [portFilter, setPortFilter] = useState("");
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
        notify.info(result.message, undefined, { source: "Диспетчер" });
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

  const filteredPorts = useMemo(() => {
    const q = portFilter.trim().toLowerCase();
    if (!q) return ports;
    return ports.filter(
      (item) =>
        String(item.port).includes(q) ||
        item.name.toLowerCase().includes(q) ||
        String(item.pid).includes(q),
    );
  }, [portFilter, ports]);

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1">
          <button
            type="button"
            aria-pressed={section === "processes"}
            className={tabClass}
            onClick={() => setSection("processes")}
          >
            Процессы и порты
          </button>
          <button
            type="button"
            aria-pressed={section === "tools"}
            className={tabClass}
            onClick={() => setSection("tools")}
          >
            Утилиты dev
          </button>
        </div>
        {(status || error) && (
          <span className={`truncate text-[11px] ${error ? "text-warn-soft" : "text-faint"}`}>
            {error || status}
          </span>
        )}
      </div>

      {section === "tools" ? (
        <DevToolsCard />
      ) : (
        <>
          <section className={cardClass}>
            <div className="flex items-center justify-between gap-2">
              <h2 className="m-0 text-[13px] tracking-tight text-ink">Занятые TCP-порты</h2>
              <button
                type="button"
                className="rounded-lg border-0 bg-transparent px-2 py-0.5 text-[11px] text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                onClick={onRefresh}
              >
                {loadingPorts ? "Обновляю…" : `Обновить (${ports.length})`}
              </button>
            </div>
            <div className="mt-2 flex items-center gap-2">
              <input
                className="w-full rounded-xl border border-line bg-surface px-2.5 py-1.5 text-[12px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
                placeholder="Фильтр по порту или процессу"
                aria-label="Фильтр портов"
                value={portFilter}
                onChange={(event) => setPortFilter(event.target.value)}
              />
            </div>

            {filteredPorts.length === 0 ? (
              <p className="mt-2.5 mb-0 text-[12px] text-faint">
                {loadingPorts ? "Сканирую порты…" : "Подходящих открытых портов нет."}
              </p>
            ) : (
              <ul className="mt-2 flex max-h-52 flex-col gap-1 overflow-auto pr-0.5">
                {filteredPorts.map((item) => (
                  <li
                    key={`${item.port}:${item.pid}`}
                    className="flex items-center justify-between gap-2 rounded-xl border border-line bg-raised px-2.5 py-1.5 text-[12px]"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex items-baseline gap-2">
                        <span className="font-mono text-[12.5px] font-medium text-ink tabular-nums">
                          :{item.port}
                        </span>
                        <span className="truncate text-ink">{item.name}</span>
                      </div>
                      <p className="m-0 truncate font-mono text-[10.5px] text-faint tabular-nums">
                        {item.address} · PID {item.pid}
                        {item.memory > 0 ? ` · ${formatBytes(item.memory)}` : ""}
                      </p>
                    </div>
                    <button
                      type="button"
                      disabled={busy != null || item.selfProcess}
                      title={item.selfProcess ? "Процесс Lumen" : `Завершить ${item.name} (PID ${item.pid})`}
                      className="shrink-0 rounded-lg border border-line bg-surface px-2 py-1 text-[11px] text-muted transition-colors enabled:hover:border-[color-mix(in_srgb,var(--color-warn)_45%,var(--color-line))] enabled:hover:text-warn disabled:opacity-45"
                      onClick={() => run(`pid:${item.pid}`, () => onKillPid(item.pid))}
                    >
                      {item.selfProcess ? "Lumen" : busy === `pid:${item.pid}` ? "…" : "Убить"}
                    </button>
                  </li>
                ))}
              </ul>
            )}

            <div className="mt-2.5 flex items-center gap-2 border-t border-line pt-2.5">
              <input
                className="w-28 rounded-xl border border-line bg-surface px-3 py-1.5 text-[12.5px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
                inputMode="numeric"
                placeholder="Порт (3000)"
                aria-label="Порт"
                value={port}
                onChange={(event) => setPort(event.target.value.replace(/\D/g, "").slice(0, 5))}
                onKeyDown={(event) => {
                  if (event.key !== "Enter" || busy != null) return;
                  event.preventDefault();
                  closePort();
                }}
              />
              <button
                className={solidButtonClass}
                disabled={busy != null || !port}
                onClick={closePort}
              >
                {busy === "port" ? "Закрываю…" : "Освободить порт"}
              </button>
            </div>
          </section>

          <section className={cardClass}>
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
            <TopRows
              items={memItems(stats.nodeTop ?? [])}
              busy={busy}
              onClose={(name) => run(name, () => onKillProgram(name))}
            />
            <button
              className={`${solidButtonClass} mt-3`}
              disabled={busy != null}
              onClick={() => run("node", onKillNode)}
            >
              {busy === "node" ? "Закрываю…" : "Закрыть все Node.js"}
            </button>
          </section>

          {stacks.length > 0 ? (
            <section className={cardClass}>
              <h2 className="m-0 text-[13px] tracking-tight text-ink">Стек разработки</h2>
              <div className="mt-2.5 flex flex-col gap-1.5">
                {stacks.map((group) => (
                  <div
                    key={group.id}
                    className="flex items-center justify-between gap-2 rounded-xl border border-line bg-raised px-2.5 py-2 text-[12px]"
                  >
                    <div className="min-w-0">
                      <span className="text-ink">{group.label}</span>
                      <span className="ml-2 font-mono text-[11px] text-faint tabular-nums">
                        {group.count} проц. · {formatBytes(group.memory)}
                      </span>
                    </div>
                    {group.killable ? (
                      <button
                        type="button"
                        disabled={busy != null}
                        className="shrink-0 rounded-lg border border-line bg-surface px-2 py-1 text-[11px] text-muted transition-colors enabled:hover:text-ink disabled:opacity-45"
                        onClick={() => run(`group:${group.id}`, () => onKillDevGroup(group.id))}
                      >
                        {busy === `group:${group.id}` ? "…" : "Закрыть"}
                      </button>
                    ) : (
                      <span className="shrink-0 text-[11px] text-faint">мониторинг</span>
                    )}
                  </div>
                ))}
              </div>
            </section>
          ) : null}
        </>
      )}
    </div>
  );
}
