import { formatBytes } from "../lib/format";
import type { LoadHit } from "../types";

export function TopRows({
  items,
  busy,
  onClose,
}: {
  items: { name: string; value: string }[];
  busy?: string | null;
  onClose?: (name: string) => void;
}) {
  const rows = items.slice(0, 2);
  if (rows.length === 0) return null;
  return (
    <ul className={onClose ? "top-load is-closable" : "top-load"}>
      {rows.map((item) => {
        const locked = item.name === "Lumen" || item.name === "Рабочий стол";
        const closable = onClose != null && !locked;
        return (
          <li key={item.name}>
            {closable ? (
              <button
                type="button"
                className="top-load-row is-action"
                aria-label={`Закрыть ${item.name}`}
                disabled={busy != null}
                onClick={() => onClose?.(item.name)}
              >
                <span className="top-load-name truncate">{item.name}</span>
                <span className="top-load-value">{busy === item.name ? "…" : item.value}</span>
                <span className="top-load-x" aria-hidden="true">
                  ×
                </span>
              </button>
            ) : (
              <div className="top-load-row">
                <span className="top-load-name truncate">{item.name}</span>
                <span className="top-load-value">{item.value}</span>
                {onClose ? <span className="top-load-x" /> : null}
              </div>
            )}
          </li>
        );
      })}
    </ul>
  );
}

export function cpuItems(rows: LoadHit[]) {
  return rows.slice(0, 2).flatMap((row) => {
    if (row.cpu < 1) return [];
    return [{ name: row.name, value: `${Math.round(row.cpu)}%` }];
  });
}

export function memItems(rows: LoadHit[]) {
  return rows.slice(0, 2).map((row) => ({
    name: row.name,
    value: formatBytes(row.memory),
  }));
}

export function gpuItems(rows: LoadHit[]) {
  return rows.slice(0, 2).flatMap((row) => {
    const parts = [
      row.gpu >= 1 ? `${Math.round(row.gpu)}%` : "",
      row.gpuMem > 0 ? formatBytes(row.gpuMem) : "",
    ].filter((part) => part.length > 0);
    if (parts.length === 0) return [];
    return [{ name: row.name, value: parts.join(" · ") }];
  });
}
