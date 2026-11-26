import { useCallback, useEffect, useState } from "react";

import { api } from "../api";
import { formatBytes } from "../lib/format";
import type { DebugSnapshot } from "../types";

export function DebugView({ onToast }: { onToast: (text: string) => void }) {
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
        onToast("Отчёт скопирован");
      })
      .catch((reason: unknown) => {
        onToast(reason instanceof Error ? reason.message : "Не скопировалось");
      });
  };

  const clearLogs = () => {
    void api
      .debugClearLogs()
      .then(refresh)
      .catch((reason: unknown) => {
        onToast(reason instanceof Error ? reason.message : "Не очистилось");
      });
  };

  if (!snap && !error) {
    return <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">Собираю диагностику…</p>;
  }

  const mem = snap ? formatBytes(snap.lumenMemory) : "—";
  const cpu = snap ? Math.round(snap.lumenCpu) : 0;

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <div className="flex items-baseline justify-between gap-3 px-0.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
        <span>диагностика</span>
        <span className="text-faint">
          {busy ? "обновляю…" : snap ? `v${snap.version}` : "—"}
        </span>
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
                    <span className="truncate text-[13px] text-ink">
                      {proc.name}
                      {proc.selfProcess ? " · этот" : ""}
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
              <h2 className="m-0 text-[13px] tracking-tight text-ink">Система</h2>
              <div className="mt-3 grid grid-cols-2 gap-2">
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
    <div className="rounded-xl border border-line bg-[var(--color-sheen)] px-2.5 py-2">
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
