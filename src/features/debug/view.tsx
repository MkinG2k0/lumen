import { useCallback, useEffect, useState } from "react";

import { api } from "@shared/api";
import { formatBytes } from "@shared/lib/format";
import { notify } from "@shared/notifications";
import type { DebugSnapshot } from "@shared/model/types";

export function DebugView() {
  const [snap, setSnap] = useState<DebugSnapshot | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const refresh = useCallback(() => {
    setBusy(true);
    setError("");
    void api
      .debugSnapshot()
      .then(setSnap)
      .catch((reason: unknown) => {
        setError(reason instanceof Error ? reason.message : "Не собралось");
      })
      .finally(() => setBusy(false));
  }, []);

  useEffect(() => {
    refresh();
    const id = window.setInterval(refresh, 2500);
    return () => window.clearInterval(id);
  }, [refresh]);

  const copyReport = () => {
    void api
      .debugReport()
      .then(async (text) => {
        await api.writeText(text);
        notify.success("Отчёт скопирован", undefined, { source: "Отладка" });
      })
      .catch((reason: unknown) => {
        notify.fromError(reason, "Не скопировалось", { source: "Отладка" });
      });
  };

  const clearLogs = () => {
    void api
      .debugClearLogs()
      .then(refresh)
      .catch((reason: unknown) => {
        notify.fromError(reason, "Не очистилось", { source: "Отладка" });
      });
  };

  const trimMemory = () => {
    setBusy(true);
    void api
      .debugTrimMemory()
      .then(() => {
        notify.success("Память освобождена", "Неиспользуемые окна и кеши очищены", {
          source: "Отладка",
        });
        refresh();
      })
      .catch((reason: unknown) => {
        notify.fromError(reason, "Не удалось освободить память", { source: "Отладка" });
        setBusy(false);
      });
  };

  if (!snap && !error) {
    return <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">Собираю диагностику…</p>;
  }

  const mem = snap ? formatBytes(snap.lumenMemory) : "—";
  const cpu = snap ? Math.round(snap.lumenCpu) : 0;

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <div className="flex items-baseline justify-end px-0.5 pb-0.5 text-[11px] tracking-[0.01em] text-faint">
        <span>{busy ? "обновляю…" : snap ? `v${snap.version}` : "—"}</span>
      </div>

      {(error || snap?.shortcutError) && (
        <section className="rounded-[14px] border border-[color-mix(in_srgb,var(--color-warn)_28%,transparent)] bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <p className="m-0 text-[12px] text-faint">проблемы</p>
          <p className="mt-1.5 mb-0 text-[13px] leading-relaxed text-ink">
            {error || snap?.shortcutError}
          </p>
        </section>
      )}

      <div className="flex flex-wrap gap-2">
        <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]" disabled={busy} onClick={refresh}>
          Обновить
        </button>
        <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]" onClick={copyReport}>
          Копировать отчёт
        </button>
        <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]" onClick={clearLogs}>
          Очистить логи
        </button>
        <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]" disabled={busy} onClick={trimMemory}>
          Освободить память
        </button>
      </div>

      {snap && (
        <>
          <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
            <div className="flex items-start justify-between gap-3">
              <div>
                <p className="text-[12px] text-faint">Lumen</p>
                <p className={`m-0 font-mono text-[48px] font-[420] leading-[0.92] tracking-[-0.05em] text-ink tabular-nums mt-1${cpu >= 40 ? " !text-mid" : ""}`}>
                  {cpu}
                  <span className="ml-[0.5em] text-[16px] font-[450] tracking-normal text-faint">%</span>
                </p>
              </div>
              <div className="text-right">
                <p className="text-[12px] text-faint">память</p>
                <p className="mt-1 font-mono text-[18px] tabular-nums text-ink">{mem}</p>
              </div>
            </div>
            <div className="mt-3 grid grid-cols-2 gap-2">
              <Cell label="процессов" value={String(snap.lumenProcessCount)} />
              <Cell label="pid" value={String(snap.pid)} />
              <Cell label="режим" value={snap.openMode} />
              <Cell label="тема" value={snap.theme} />
            </div>
          </section>

          <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
            <h2 className="m-0 text-[13px] tracking-tight text-ink">Приложение</h2>
            <div className="mt-3 flex flex-col gap-2">
              <Row label="ОС" value={`${snap.os}/${snap.arch}`} />
              <Row label="Данные" value={snap.root} mono />
              <Row label="Exe" value={snap.exePath} mono />
              <Row
                label="Окно"
                value={`${snap.windowW ?? "—"}×${snap.windowH ?? "—"} · ${snap.windows.join(", ") || "—"}`}
              />
              <Row
                label="Флаги"
                value={[
                  snap.pinned ? "pin" : null,
                  snap.closeOutside ? "closeOutside" : null,
                  snap.autostart ? "autostart" : null,
                  snap.hotkeyHints ? "hints" : null,
                ]
                  .filter(Boolean)
                  .join(" · ") || "—"}
              />
              <Row label="Obsidian" value={snap.obsidianPath || "—"} mono />
            </div>
          </section>

          <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
            <h2 className="m-0 text-[13px] tracking-tight text-ink">Состояние</h2>
            <div className="mt-3 grid grid-cols-3 gap-2">
              <Cell label="клипы" value={String(snap.clips)} />
              <Cell label="заметки" value={String(snap.notes)} />
              <Cell label="чаты" value={String(snap.chats)} />
            </div>
            <div className="mt-3 flex flex-col gap-2">
              <Row
                label="Панель"
                value={
                  snap.panelLinked
                    ? `${snap.panelPort ?? "COM?"} · ${snap.panelHost || "host"}`
                    : `нет связи · pref ${snap.panelPortPref ?? "auto"}`
                }
              />
              {snap.panelFrameErr && <Row label="Кадр" value={snap.panelFrameErr} />}
            </div>
          </section>

          <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
            <h2 className="m-0 mb-3 text-[13px] tracking-tight text-ink">Фичи</h2>
            <div className="flex flex-wrap gap-1.5">
              {snap.features.map((feature) => (
                <span
                  key={feature.id}
                  className={feature.on ? "rounded-full border border-[color-mix(in_srgb,var(--color-ink)_28%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-ink)_8%,transparent)] px-2 py-[3px] font-mono text-[10px] text-ink" : "rounded-full border border-line px-2 py-[3px] font-mono text-[10px] text-faint"}
                >
                  {feature.id}
                </span>
              ))}
            </div>
          </section>

          {snap.modules && snap.modules.length > 0 && (() => {
            const procModules = snap.modules.filter((m) => m.category !== "cache");
            const cacheModules = snap.modules.filter((m) => m.category === "cache");
            const maxProcMem = Math.max(1, ...procModules.map((m) => m.memoryBytes));
            const maxCacheMem = Math.max(1, ...cacheModules.map((m) => m.memoryBytes));
            return (
              <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
                <div className="mb-3 flex items-center justify-between gap-3">
                  <h2 className="m-0 text-[13px] tracking-tight text-ink">Ресурсы по модулям</h2>
                  <span className="font-mono text-[11px] tabular-nums text-faint">
                    {formatBytes(snap.lumenMemory)}
                  </span>
                </div>
                <div className="flex flex-col gap-2.5">
                  {procModules.map((mod) => {
                    const pct = Math.min(100, Math.round((mod.memoryBytes / maxProcMem) * 100));
                    return (
                      <div key={mod.id} className="flex flex-col gap-1">
                        <div className="flex items-baseline justify-between gap-2">
                          <span className="min-w-0 truncate text-[12px] text-ink">{mod.label}</span>
                          <span className="shrink-0 font-mono text-[11px] tabular-nums text-muted">
                            {Math.round(mod.cpuPct * 10) / 10}% · {formatBytes(mod.memoryBytes)}
                          </span>
                        </div>
                        <div className="h-1.5 w-full overflow-hidden rounded-full bg-raised">
                          <div
                            className={`h-full rounded-full ${mod.category === "webview" ? "bg-signal" : "bg-ink/70"}`}
                            style={{ width: `${pct}%` }}
                          />
                        </div>
                        <span className="text-[10px] text-faint">{mod.detail}</span>
                      </div>
                    );
                  })}
                </div>
                {cacheModules.length > 0 && (
                  <div className="mt-3 border-t border-line pt-2.5">
                    <p className="m-0 mb-2 text-[11px] tracking-[0.01em] text-faint">
                      кеши внутри процесса Rust
                    </p>
                    <div className="flex flex-col gap-1.5">
                      {cacheModules.map((mod) => {
                        const pct =
                          mod.memoryBytes > 0
                            ? Math.max(2, Math.min(100, Math.round((mod.memoryBytes / maxCacheMem) * 100)))
                            : 0;
                        return (
                          <div key={mod.id} className="flex flex-col gap-0.5">
                            <div className="flex items-baseline justify-between gap-2 text-[11.5px]">
                              <span className="min-w-0 truncate text-ink/90">{mod.label}</span>
                              <span className="shrink-0 font-mono text-[10.5px] tabular-nums text-muted">
                                {mod.detail} · {formatBytes(mod.memoryBytes)}
                              </span>
                            </div>
                            {pct > 0 && (
                              <div className="h-1 w-full overflow-hidden rounded-full bg-raised">
                                <div
                                  className="h-full rounded-full bg-muted/60"
                                  style={{ width: `${pct}%` }}
                                />
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}
              </section>
            );
          })()}

          {snap.windowDetails && snap.windowDetails.length > 0 && (
            <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
              <div className="mb-2.5 flex items-center justify-between gap-3">
                <h2 className="m-0 text-[13px] tracking-tight text-ink">Окна WebView2</h2>
                <span className="text-[11px] text-faint">{snap.windowDetails.length}</span>
              </div>
              <div className="flex flex-col gap-1.5">
                {snap.windowDetails.map((w) => (
                  <div
                    key={w.label}
                    className="flex items-center justify-between gap-2 rounded-lg border border-line bg-raised px-2.5 py-1.5 text-[11.5px]"
                  >
                    <span className="min-w-0 truncate font-mono text-ink">{w.label}</span>
                    <span className="flex shrink-0 items-center gap-2 font-mono text-[10.5px] tabular-nums">
                      <span className="text-faint">
                        {w.width}×{w.height}
                      </span>
                      <span
                        className={
                          w.visible
                            ? "rounded-full bg-[color-mix(in_srgb,var(--color-signal)_16%,transparent)] px-1.5 py-0.5 text-[10px] text-signal"
                            : "rounded-full bg-[var(--color-hover)] px-1.5 py-0.5 text-[10px] text-faint"
                        }
                      >
                        {w.visible ? "видимо" : "скрыто"}
                      </span>
                    </span>
                  </div>
                ))}
              </div>
            </section>
          )}

          <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
            <div className="mb-3 flex items-center justify-between gap-3">
              <h2 className="m-0 text-[13px] tracking-tight text-ink">Процессы</h2>
              <span className="text-[11px] text-faint">{snap.processes.length}</span>
            </div>
            <div className="flex max-h-[220px] flex-col gap-2 overflow-auto">
              {snap.processes.length === 0 && (
                <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">Процессы Lumen не найдены.</p>
              )}
              {snap.processes.map((proc) => (
                <div key={`${proc.pid}-${proc.name}`} className="border-b border-line pb-2 last:border-b-0 last:pb-0">
                  <div className="flex items-baseline justify-between gap-2">
                    <span className="flex min-w-0 items-center gap-1.5">
                      <span className="truncate text-[13px] text-ink">
                        {proc.name}
                        {proc.selfProcess ? " · этот" : ""}
                      </span>
                      {proc.role ? (
                        <span className="shrink-0 rounded-md border border-line bg-panel px-1.5 py-0.5 font-mono text-[9.5px] text-faint">
                          {proc.role}
                        </span>
                      ) : null}
                    </span>
                    <span className="shrink-0 font-mono text-[11px] tabular-nums text-muted">
                      {Math.round(proc.cpu)}% · {formatBytes(proc.memory)}
                    </span>
                  </div>
                  <div className="mt-0.5 truncate font-mono text-[10px] text-faint">
                    pid {proc.pid}
                    {proc.path ? ` · ${proc.path}` : ""}
                  </div>
                </div>
              ))}
            </div>
          </section>

          {snap.system.memTotal > 0 && (
            <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
              <div className="grid grid-cols-2 gap-2">
                <Cell label="CPU" value={`${Math.round(snap.system.cpu)}%`} />
                <Cell
                  label="RAM"
                  value={`${formatBytes(snap.system.memUsed)} / ${formatBytes(snap.system.memTotal)}`}
                />
                <Cell label="GPU" value={snap.system.gpuName || "—"} />
                <Cell
                  label="GPU load"
                  value={
                    snap.system.gpuLoad == null
                      ? "—"
                      : `${Math.round(snap.system.gpuLoad)}%`
                  }
                />
              </div>
            </section>
          )}

          <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
            <div className="mb-3 flex items-center justify-between gap-3">
              <h2 className="m-0 text-[13px] tracking-tight text-ink">Логи</h2>
              <span className="text-[11px] text-faint">{snap.logs.length}</span>
            </div>
            <div className="flex max-h-[220px] flex-col gap-2 overflow-auto">
              {snap.logs.length === 0 && <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">Пока пусто.</p>}
              {[...snap.logs].reverse().map((line, index) => (
                <div key={`${line.at}-${index}`} className="grid grid-cols-[auto_auto_1fr] items-start gap-2 font-mono text-[10px] leading-[1.4]">
                  <span className="whitespace-nowrap text-faint">{formatLogTime(line.at)}</span>
                  <span className={line.level === "warn" || line.level === "error" ? "text-[color-mix(in_srgb,#e8a0a0_80%,var(--color-ink))] uppercase" : "text-muted uppercase"}>{line.level}</span>
                  <span className="text-ink [overflow-wrap:anywhere]">{line.message}</span>
                </div>
              ))}
            </div>
          </section>
        </>
      )}
    </div>
  );
}

function Cell({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-xl border border-line bg-raised px-2.5 py-2">
      <div className="text-[11px] text-faint">{label}</div>
      <div className="mt-1 font-mono text-[12px] text-ink tabular-nums truncate" title={value}>
        {value}
      </div>
    </div>
  );
}

function Row({
  label,
  value,
  mono,
}: {
  label: string;
  value: string;
  mono?: boolean;
}) {
  return (
    <div className="flex items-start justify-between gap-3 text-[12px]">
      <span className="shrink-0 text-faint">{label}</span>
      <span
        className={`min-w-0 text-right text-ink${mono ? " font-mono text-[11px] break-all" : ""}`}
        title={value}
      >
        {value}
      </span>
    </div>
  );
}

function formatLogTime(at: number) {
  try {
    return new Date(at).toLocaleTimeString("ru-RU", {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  } catch {
    return "—";
  }
}
