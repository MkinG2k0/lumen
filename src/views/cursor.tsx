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
      <div className="flex flex-col gap-3 px-1 pt-2">
        <p className="text-[13px] leading-relaxed text-muted">
          Недельный лимит читается по ключу входа Grok. Сначала сохрани его в настройках.
        </p>
        <button className="quiet self-start" onClick={onSettings}>
          Открыть настройки
        </button>
      </div>
    );
  }
  if (!usage && !error) {
    return <p className="px-1 pt-6 text-[13px] text-muted">Читаю недельный лимит…</p>;
  }
  const reset = usage?.periodEnd
    ? new Date(usage.periodEnd).toLocaleDateString("ru-RU", { day: "numeric", month: "long" })
    : null;
  return (
    <div className="flex flex-col gap-4 px-1 pt-1">
      {usage && (
        <>
          <div>
            <p className="text-[12px] text-faint">Включено за неделю</p>
            <p className="stat mt-1">
              {Math.round(usage.usedPercent)}
              <span>%</span>
            </p>
            <p className="mt-2 text-[12px] text-muted">{reset ? `сброс ${reset}` : "дата сброса не пришла"}</p>
          </div>
          {usage.products.map((product) => (
            <Bar
              key={product.name}
              label={PRODUCTS[product.name] ?? product.name}
              value={product.percent}
            />
          ))}
          <div className="grid grid-cols-2 gap-2">
            <Cell label="дополнительно" value={money(usage.extraUsd, usage.extraCapUsd)} />
            <Cell label="кредиты" value={usage.creditUsd == null ? "—" : usd(usage.creditUsd)} />
          </div>
        </>
      )}
      {error && <p className="text-[12px] leading-relaxed text-muted">{error}</p>}
      {cursor && (
        <p className="text-[12px] text-faint">
          {cursor.running ? "Cursor запущен" : "Cursor не запущен"} · {cursor.processCount} проц. ·{" "}
          {cursor.memoryMb} МБ
        </p>
      )}
      <div className="flex gap-4">
        <button className="quiet" disabled={busy} onClick={onRefresh}>
          {busy ? "Обновляю…" : "Обновить"}
        </button>
        <button className="quiet" onClick={onSettings}>
          Ключ
        </button>
      </div>
    </div>
  );
}

function Bar({ label, value }: { label: string; value: number | null }) {
  return (
    <div>
      <div className="mb-1.5 flex justify-between text-[12px]">
        <span>{label}</span>
        <span className="font-mono text-muted">{value == null ? "—" : `${Math.round(value)}%`}</span>
      </div>
      <div className="meter">
        <i style={{ width: `${Math.max(0, Math.min(100, value ?? 0))}%` }} />
      </div>
    </div>
  );
}

function Cell({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-xl border border-line px-2 py-2">
      <div className="text-[11px] text-faint">{label}</div>
      <div className="mt-1 font-mono text-[12px]">{value}</div>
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
