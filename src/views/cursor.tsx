import type { CursorStatus, GrokUsage } from "../types";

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
      <div className="view-stack">
        <div className="surface">
          <p className="empty-title">Нужен ключ Grok</p>
          <p className="empty-copy">
            Недельный лимит читается по ключу входа. Сначала сохрани его в настройках.
          </p>
          <button className="soft-btn mt-3" onClick={onSettings}>
            Открыть настройки
          </button>
        </div>
      </div>
    );
  }
  if (!usage && !error) {
    return <p className="empty">Читаю недельный лимит…</p>;
  }
  const reset = usage?.periodEnd
    ? new Date(usage.periodEnd).toLocaleDateString("ru-RU", { day: "numeric", month: "long" })
    : null;
  const used = usage ? Math.round(usage.usedPercent) : 0;

  return (
    <div className="view-stack">
      {usage && (
        <>
          <div className="view-summary">
            <span>лимиты за неделю</span>
            {reset ? <span className="text-faint">сброс {reset}</span> : null}
          </div>

          <section className={`surface${used >= 90 ? " is-warn" : ""}`}>
            <p className="text-[12px] text-faint">Включено</p>
            <p className={`stat mt-1 text-[40px]${used >= 90 ? " is-low" : used >= 75 ? " is-mid" : ""}`}>
              {used}
              <span>%</span>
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
        <section className="surface is-warn">
          <p className="text-[12px] leading-relaxed text-muted">{error}</p>
        </section>
      )}

      {cursor && (
        <section className="surface is-quiet">
          <p className="text-[12px] text-muted">
            {cursor.running ? "Cursor запущен" : "Cursor не запущен"} · {cursor.processCount} проц. ·{" "}
            {cursor.memoryMb} МБ
          </p>
        </section>
      )}

      <div className="flex gap-2 px-0.5 pt-1">
        <button className="soft-btn" disabled={busy} onClick={onRefresh}>
          {busy ? "Обновляю…" : "Обновить"}
        </button>
        <button className="soft-btn is-ghost" onClick={onSettings}>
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
    <div className="metric-cell">
      <div className="metric-cell-label">{label}</div>
      <div className="metric-cell-value">{value}</div>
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
