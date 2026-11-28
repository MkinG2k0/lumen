import type { CursorStatus, GrokUsage } from "../../types";

const PRODUCTS: Record<string, string> = {
  Cursor: "Cursor",
  GrokBot: "Grok Bot",
  GrokBuild: "Grok",
  GrokChat: "Чат",
  GrokImagine: "Картинки",
};

export function CursorView({
  usage,
  cursor,
  busy,
  keySaved,
  error,
  onRefresh,
  onSettings,
}: {
  usage: GrokUsage | null;
  cursor: CursorStatus | null;
  busy: boolean;
  keySaved: boolean;
  error: string;
  onRefresh: () => void;
  onSettings: () => void;
}) {
  if (!keySaved) {
    return (
      <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
        <div className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <p className="m-0 mb-1.5 text-[13px] text-ink">Нужен ключ Grok</p>
          <p className="m-0 text-[12px] leading-[1.55] text-faint">
            Недельный лимит читается по ключу входа. Сначала сохрани его в настройках.
          </p>
          <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] mt-3" onClick={onSettings}>
            Открыть настройки
          </button>
        </div>
      </div>
    );
  }
  if (!usage && !error) {
    return <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">Читаю недельный лимит…</p>;
  }
  const reset = usage?.periodEnd
    ? new Date(usage.periodEnd).toLocaleDateString("ru-RU", { day: "numeric", month: "long" })
    : null;
  const used = usage ? Math.round(usage.usedPercent) : 0;

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      {usage && (
        <>
          <div className="flex items-baseline justify-between gap-3 px-0.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
            <span>лимиты за неделю</span>
            {reset ? <span className="text-faint">сброс {reset}</span> : null}
          </div>

          <section className={`rounded-[14px] border bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3 ${used >= 90 ? "border-[color-mix(in_srgb,var(--color-warn)_28%,transparent)]" : "border-line"}`}>
            <p className="text-[12px] text-faint">Включено</p>
            <p className={`m-0 font-mono text-[48px] font-[420] leading-[0.92] tracking-[-0.05em] text-ink tabular-nums mt-1${used >= 90 ? " !text-warn" : used >= 75 ? " !text-mid" : ""}`}>
              {used}
              <span className="ml-[0.5em] text-[16px] font-[450] tracking-normal text-faint">%</span>
            </p>
            <div className="mt-4 flex flex-col gap-3">
              {usage.products.map((product) => (
                <Bar
                  key={product.name}
                  label={PRODUCTS[product.name] ?? product.name}
                  value={product.percent}
                />
              ))}
            </div>
            <div className="mt-4 grid grid-cols-2 gap-2">
              <Cell label="дополнительно" value={money(usage.extraUsd, usage.extraCapUsd)} />
              <Cell label="кредиты" value={usage.creditUsd == null ? "—" : usd(usage.creditUsd)} />
            </div>
          </section>
        </>
      )}

      {error && (
        <section className="rounded-[14px] border border-[color-mix(in_srgb,var(--color-warn)_28%,transparent)] bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <p className="text-[12px] leading-relaxed text-muted">{error}</p>
        </section>
      )}

      {cursor && (
        <section className="rounded-[14px] border border-line bg-[color-mix(in_srgb,var(--color-void)_70%,var(--color-surface))] p-3">
          <p className="text-[12px] text-muted">
            {cursor.running ? "Cursor запущен" : "Cursor не запущен"} · {cursor.processCount} проц. ·{" "}
            {cursor.memoryMb} МБ
          </p>
        </section>
      )}

      <div className="flex gap-2 px-0.5 pt-1">
        <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]" disabled={busy} onClick={onRefresh}>
          {busy ? "Обновляю…" : "Обновить"}
        </button>
        <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink" onClick={onSettings}>
          Ключ
        </button>
      </div>
    </div>
  );
}

function Bar({ label, value }: { label: string; value: number | null }) {
  const pct = Math.max(0, Math.min(100, value ?? 0));
  const tone = value == null ? "is-offline" : pct >= 90 ? "is-low" : pct >= 75 ? "is-mid" : "";
  return (
    <div>
      <div className="mb-1.5 flex justify-between text-[12px]">
        <span>{label}</span>
        <span className="font-mono text-muted">{value == null ? "—" : `${Math.round(value)}%`}</span>
      </div>
      <div className={`meter ${tone}`.trim()}>
        <i style={{ width: `${pct}%` }} />
      </div>
    </div>
  );
}

function Cell({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-xl border border-line bg-[var(--color-sheen)] px-2.5 py-2">
      <div className="text-[11px] text-faint">{label}</div>
      <div className="mt-1 font-mono text-[12px] text-ink tabular-nums">{value}</div>
    </div>
  );
}

function usd(value: number) {
  return `$${value.toFixed(2)}`;
}

function money(used: number | null, cap: number | null) {
  if (used == null) return "—";
  if (cap != null && cap > 0) return `${usd(used)} из ${usd(cap)}`;
  return usd(used);
}
