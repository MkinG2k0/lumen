import { useEffect, useRef } from "react";

import { formatBytes } from "@shared/lib/format";
import type { LoadHit } from "@shared/model/types";

const VISIBLE_COLS = 4;

const APP_COLORS = [
  "#6ea8fe",
  "#f0b429",
  "#3dd68c",
  "#f07178",
  "#c792ea",
  "#5ad4e6",
  "#ff9f6b",
  "#b5d96c",
  "#f778ba",
  "#8b9dff",
];

export function appColor(name: string) {
  let hash = 0;
  for (let index = 0; index < name.length; index += 1) {
    hash = (hash * 33 + name.charCodeAt(index)) >>> 0;
  }
  return APP_COLORS[hash % APP_COLORS.length] ?? APP_COLORS[0];
}

/** Доля каждого приложения на полосе: amount / total, не больше занятого объёма. */
export function shareSlices(
  rows: { name: string; amount: number }[],
  used: number,
  total: number,
) {
  if (!(total > 0) || !(used > 0)) return [];
  const visible = rows.filter((row) => row.amount > 0);
  const sum = visible.reduce((acc, row) => acc + row.amount, 0);
  const scale = sum > used ? used / sum : 1;
  return visible.map((row) => ({
    name: row.name,
    share: ((row.amount * scale) / total) * 100,
  }));
}

export function TopRows({
  items,
  busy,
  onClose,
  colors,
  reserveRow = false,
  emptyLabel = "Тихо",
}: {
  items: { name: string; value: string }[];
  busy?: string | null;
  onClose?: (name: string) => void;
  colors?: boolean;
  reserveRow?: boolean;
  emptyLabel?: string;
}) {
  const listRef = useRef<HTMLUListElement>(null);
  const scrollable = items.length > VISIBLE_COLS;

  useEffect(() => {
    const el = listRef.current;
    if (!el) return;
    if (!scrollable) {
      el.scrollLeft = 0;
      return;
    }
    const onWheel = (event: WheelEvent) => {
      if (el.scrollWidth <= el.clientWidth) return;
      if (Math.abs(event.deltaY) <= Math.abs(event.deltaX)) return;
      const max = el.scrollWidth - el.clientWidth;
      if ((el.scrollLeft <= 0 && event.deltaY < 0) || (el.scrollLeft >= max - 1 && event.deltaY > 0)) {
        return;
      }
      event.preventDefault();
      el.scrollLeft = Math.max(0, Math.min(max, el.scrollLeft + event.deltaY));
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      el.removeEventListener("wheel", onWheel);
    };
  }, [scrollable]);

  if (items.length === 0 && !reserveRow) return null;

  return (
    <div className="mt-2 border-t border-line pt-1.5">
      {items.length === 0 ? (
        <div className="flex h-[46px] items-start">
          <span className="flex h-[34px] items-center pl-1.5 text-[11px] text-faint">{emptyLabel}</span>
        </div>
      ) : (
        <ul
          ref={listRef}
          className={
            scrollable
              ? "m-0 grid h-[46px] list-none grid-flow-col auto-cols-[calc((100%_-_1.5rem)/4)] items-start gap-x-2 overflow-x-auto overflow-y-hidden p-0 [&>li]:min-w-0"
              : "m-0 grid h-[46px] list-none grid-cols-4 items-start gap-x-2 overflow-hidden p-0 [&>li]:min-w-0"
          }
        >
          {items.map((item) => {
            const locked = item.name === "Lumen" || item.name === "Рабочий стол";
            const closable = onClose != null && !locked;
            return (
              <li key={item.name}>
                <div className="flex min-w-0 items-center gap-1 rounded-lg py-0.5 pr-0.5 pl-1.5">
                  <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <span className="flex min-w-0 items-center gap-[5px] text-[11px] leading-[14px] text-ink [&>span]:min-w-0">
                      {colors ? (
                        <i
                          className="size-[7px] shrink-0 rounded-full"
                          style={{ background: appColor(item.name) }}
                          aria-hidden="true"
                        />
                      ) : null}
                      <span className="truncate">{item.name}</span>
                    </span>
                    <span className="truncate font-mono text-[10px] leading-[14px] text-muted tabular-nums">
                      {busy === item.name ? "…" : item.value}
                    </span>
                  </div>
                  {closable ? (
                    <button
                      type="button"
                      className="inline-flex size-4 shrink-0 cursor-pointer items-center justify-center rounded border-0 bg-transparent p-0 text-faint enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink [&_svg]:block"
                      aria-label={`Закрыть ${item.name}`}
                      disabled={busy != null}
                      onClick={() => onClose?.(item.name)}
                    >
                      <CloseMark />
                    </button>
                  ) : onClose ? (
                    <span className="inline-flex size-4 shrink-0 invisible pointer-events-none" aria-hidden="true" />
                  ) : null}
                </div>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

function CloseMark() {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
      <path
        d="M2.2 2.2l5.6 5.6M7.8 2.2L2.2 7.8"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinecap="round"
      />
    </svg>
  );
}

export function cpuItems(rows: LoadHit[]) {
  return rows.flatMap((row) => {
    if (row.cpu < 1) return [];
    return [{ name: row.name, value: `${Math.round(row.cpu)}%` }];
  });
}

export function memItems(rows: LoadHit[]) {
  return rows.map((row) => ({
    name: row.name,
    value: formatBytes(row.memory),
  }));
}

export function gpuItems(rows: LoadHit[]) {
  return rows.flatMap((row) => {
    const parts = [
      row.gpu >= 1 ? `${Math.round(row.gpu)}%` : "",
      row.gpuMem > 0 ? formatBytes(row.gpuMem) : "",
    ].filter((part) => part.length > 0);
    if (parts.length === 0) return [];
    return [{ name: row.name, value: parts.join(" · ") }];
  });
}
