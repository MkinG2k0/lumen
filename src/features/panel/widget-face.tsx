import { cardZones, densityOf, type GlassCell, type PanelWidget } from "@entities/panel";
import type { MachineStats } from "@shared/model/types";
import {
  UNIT,
  chipBudget,
  coreCols,
  labelOf,
  numeric,
  optsOf,
  type Shown,
} from "./widget-format";
import { CardIcon } from "./widget-icons";

export { shownOf, type Shown } from "./widget-format";

export function Face({
  widget,
  cell,
  shown,
  stats,
  scale = 1,
  digitFont = "Consolas, ui-monospace, monospace",
  showLabel = false,
}: {
  widget: PanelWidget;
  cell: GlassCell;
  shown: Shown;
  stats: MachineStats;
  scale?: number;
  digitFont?: string;
  showLabel?: boolean;
}) {
  const opts = optsOf(widget);
  const px = (size: number) => Math.round(size * scale);
  const zones = cardZones(cell, opts, showLabel && widget.kind !== "text");
  const density = densityOf(cell.gw, cell.gh);
  // Шрифт по площади ячейки — не больше, чем влезает по ширине/высоте
  const byHeight = Math.max(18, Math.min(72, Math.floor(cell.h * (zones.label ? 0.42 : 0.55))));
  const byWidth = Math.max(18, Math.floor((cell.w / Math.max(2, shown.main.length)) * 1.15));
  const fitted =
    density === "xs"
      ? Math.min(28, byHeight, byWidth)
      : density === "sm"
        ? Math.min(40, byHeight, byWidth)
        : Math.min(byHeight, byWidth);
  const hero = opts.fontSize > 0 ? opts.fontSize : fitted;

  if (widget.kind === "prayer") {
    const slots = (shown.chips ?? []).map((chip) => {
      const [name, time] = chip.split(" ");
      return { name, time };
    });
    const next = slots.findIndex((slot) => slot.name === shown.sub);
    return (
      <div className="flex h-full min-h-0 min-w-0 flex-col gap-2 overflow-hidden">
        {zones.label ? <FaceTitle widget={widget} /> : null}
        <div className="flex flex-col gap-0.5">
          <span className="leading-[1.2] text-muted">{shown.sub || "намаз"}</span>
          <span
            className="block min-w-0 overflow-hidden leading-none tracking-[-0.03em] text-clip whitespace-nowrap"
            style={{ fontSize: px(Math.min(48, hero)), fontFamily: digitFont }}
          >
            {shown.main}
          </span>
        </div>
        {cell.w >= 280 && slots.length === 5 ? (
          <div className="mt-auto grid grid-cols-5 gap-1.5">
            {slots.map((slot, index) => (
              <span
                key={slot.name}
                className={
                  index === next
                    ? "flex min-w-0 flex-col gap-0.5 rounded-lg bg-[color-mix(in_srgb,var(--color-signal)_18%,var(--color-raised))] px-1.5 py-1 text-signal"
                    : "flex min-w-0 flex-col gap-0.5 rounded-lg px-1.5 py-1 text-muted"
                }
              >
                <b className="text-[11px] font-[450]">{slot.name}</b>
                <i
                  className={
                    index === next
                      ? "text-[13px] not-italic text-signal tabular-nums"
                      : "text-[13px] not-italic text-ink tabular-nums"
                  }
                  style={{ fontFamily: digitFont }}
                >
                  {slot.time}
                </i>
              </span>
            ))}
          </div>
        ) : null}
      </div>
    );
  }

  if (widget.kind === "devices") {
    const maxRows = cell.h < 88 ? 1 : cell.h < 130 ? 2 : 3;
    const chips = (shown.chips ?? []).slice(0, maxRows);
    if (!chips.length) {
      return (
        <div className="flex h-full min-h-0 min-w-0 flex-col gap-1.5 overflow-hidden">
          {zones.label ? <FaceTitle widget={widget} /> : null}
          <span className="leading-[1.2] text-muted">нет устройств</span>
        </div>
      );
    }
    if (cell.h < 72 || (cell.gw <= 1 && cell.gh <= 1)) {
      return (
        <div className="flex h-full min-h-0 min-w-0 flex-col gap-1.5 overflow-hidden">
          <span
            className="block min-w-0 overflow-hidden leading-none tracking-[-0.03em] text-clip whitespace-nowrap"
            style={{ fontSize: px(Math.min(28, hero)), fontFamily: digitFont }}
          >
            {shown.main}
            {numeric(shown.main) ? (
              <small className="ml-[0.5em] text-[0.42em] text-faint">%</small>
            ) : null}
          </span>
        </div>
      );
    }
    return (
      <div className="flex h-full min-h-0 min-w-0 flex-col gap-2 overflow-hidden">
        {zones.label ? <FaceTitle widget={widget} /> : null}
        <div className="flex min-h-0 flex-1 flex-col justify-center gap-1.5">
          {chips.map((chip) => {
            const cut = chip.lastIndexOf(" ");
            const name = cut > 0 ? chip.slice(0, cut) : chip;
            const value = cut > 0 ? chip.slice(cut + 1) : "";
            return (
              <div key={chip} className="flex min-w-0 items-baseline justify-between gap-2.5">
                <span className="min-w-0 truncate text-[13px] leading-[1.2] text-muted">
                  {name}
                </span>
                <span
                  className="shrink-0 text-[18px] leading-none tracking-[-0.02em] text-ink"
                  style={{ fontFamily: digitFont }}
                >
                  {value}
                  {/^\d+$/.test(value) ? (
                    <small className="ml-[0.5em] text-[0.55em] text-faint">%</small>
                  ) : null}
                </span>
              </div>
            );
          })}
        </div>
      </div>
    );
  }

  if (widget.kind === "clock" && cell.h >= 110 && cell.gw >= 2) {
    const [hh = "--", mm = "--"] = shown.main.split(":");
    const clockSize =
      opts.fontSize > 0
        ? opts.fontSize
        : Math.min(
            density === "xl" ? 84 : 64,
            Math.floor(cell.h * 0.55),
            Math.floor(cell.w * 0.28),
          );
    return (
      <div className="flex h-full min-h-0 min-w-0 flex-col items-center justify-center gap-1.5 overflow-hidden">
        {zones.label ? <FaceTitle widget={widget} /> : null}
        <div
          className="flex items-center gap-3.5 leading-none tracking-[-0.03em]"
          style={{ fontSize: px(clockSize), fontFamily: digitFont }}
        >
          <span>{hh}</span>
          <span className="flex flex-col gap-2.5">
            <i className="block size-1.5 rounded-full bg-ink" />
            <i className="block size-1.5 rounded-full bg-ink" />
          </span>
          <span>{mm}</span>
        </div>
        {zones.caption && opts.seconds && shown.sub ? (
          <span
            className="leading-[1.2] text-muted"
            style={{ fontSize: px(14), fontFamily: digitFont }}
          >
            {shown.sub}
          </span>
        ) : null}
      </div>
    );
  }

  if (widget.kind === "cores") {
    const cores = stats.cores;
    if (!cores.length) {
      return (
        <div className="flex h-full min-h-0 min-w-0 flex-col gap-1.5 overflow-hidden">
          {zones.label ? <FaceTitle widget={widget} /> : null}
          <span className="leading-[1.2] text-muted">нет данных</span>
        </div>
      );
    }
    const cols = coreCols(cores.length);
    const rows = Math.ceil(cores.length / cols);
    const gap = 6;
    const kinds = stats.coreKinds ?? [];
    const split = opts.pe && kinds.some((kind) => kind === 1) && kinds.some((kind) => kind === 2);
    // Без хедера — inset 14 как у боков карточки, сетка сверху а не по центру
    const inset = 14;
    const top = zones.label ? 28 : inset;
    const bottom = zones.label ? 16 : inset;
    const foot = split ? 18 : 0;
    const side = Math.max(
      8,
      Math.floor(
        Math.min(
          (cell.w - inset * 2 - gap * (cols - 1)) / cols,
          (cell.h - top - bottom - foot - gap * (rows - 1)) / rows,
        ),
      ),
    );
    return (
      <div className="flex h-full min-h-0 min-w-0 flex-col gap-1.5 overflow-hidden">
        {zones.label ? <FaceTitle widget={widget} /> : null}
        <div
          className={
            showLabel
              ? "grid min-h-0 flex-1 content-center justify-center"
              : "grid min-h-0 flex-1 content-start justify-start"
          }
          style={{ gridTemplateColumns: `repeat(${cols}, ${side}px)`, gap }}
        >
          {cores.map((load, index) => {
            const kind = split ? kinds[index] : 0;
            const hue = kind === 2 ? "#6e9ae0" : "var(--color-signal)";
            const amount = split
              ? Math.round(22 + Math.max(0, Math.min(100, load)) * 0.78)
              : Math.max(0, Math.min(100, Math.round(load)));
            return (
              <i
                key={index}
                className="block rounded-md shadow-[inset_0_1px_0_rgb(255_255_255/0.14)]"
                style={{
                  width: side,
                  height: side,
                  background: `color-mix(in srgb, ${hue} ${amount}%, var(--color-raised))`,
                }}
              />
            );
          })}
        </div>
        {split ? (
          <span className="flex items-center justify-center gap-1.5 text-[11px] leading-none text-faint">
            <i className="size-2 rounded-[2px] bg-signal" />
            P
            <b className="size-2 rounded-[2px] bg-[#6e9ae0]" />
            E
          </span>
        ) : null}
      </div>
    );
  }

  const unit = UNIT[widget.kind] ?? "";
  const budget = chipBudget(cell.gw, cell.gh, cell.h);
  const chips = (shown.chips ?? []).filter(Boolean).slice(0, budget);
  const shape = opts.shape === "donut" || opts.shape === "value" ? opts.shape : "bar";
  const showBar = shape === "bar" && zones.bar && shown.bar != null;
  const showDonut = shape === "donut" && shown.bar != null && cell.w >= 150 && cell.h >= 110;
  const showMeta = (zones.meta || zones.split) && chips.length > 0;
  const showCaption = zones.caption && !showMeta && Boolean(shown.sub);
  const heroSize =
    widget.kind === "top" && cell.w < 220
      ? Math.min(hero, Math.floor(cell.h * (zones.label ? 0.34 : 0.42)))
      : hero;

  if (zones.split && chips.length) {
    return (
      <div className="flex h-full min-h-0 min-w-0 flex-col gap-1.5 overflow-hidden">
        {zones.label ? <FaceTitle widget={widget} /> : null}
        <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1.1fr)_minmax(0,1fr)] items-center gap-3">
          <span className="flex min-w-0 items-center justify-between gap-2">
            <span
              className="block min-w-0 overflow-hidden leading-none tracking-[-0.03em] text-clip whitespace-nowrap"
              style={{ fontSize: px(heroSize), fontFamily: digitFont }}
            >
              {shown.main}
              {unit && numeric(shown.main) ? (
                <small className="ml-[0.5em] text-[0.42em] text-faint">{unit}</small>
              ) : null}
            </span>
            {showDonut ? <Donut value={shown.bar ?? 0} /> : null}
          </span>
          <div className="flex min-w-0 flex-col gap-1">
            {chips.map((chip) => (
              <span
                key={chip}
                className="max-w-full truncate rounded-md bg-raised px-[7px] py-[3px] text-[11px] leading-[1.2] text-muted"
              >
                {chip}
              </span>
            ))}
          </div>
        </div>
        {showBar ? (
          <span className="block h-2 overflow-hidden rounded-full bg-raised">
            <b
              className="block h-full bg-signal"
              style={{ width: `${Math.max(0, Math.min(100, shown.bar ?? 0))}%` }}
            />
          </span>
        ) : null}
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-col gap-1.5 overflow-hidden">
      {zones.label ? <FaceTitle widget={widget} /> : null}
      <span className="flex min-w-0 items-center justify-between gap-2">
        <span
          className="block min-w-0 overflow-hidden leading-none tracking-[-0.03em] text-clip whitespace-nowrap"
          style={{ fontSize: px(heroSize), fontFamily: digitFont }}
        >
          {shown.main}
          {unit && numeric(shown.main) ? (
            <small className="ml-[0.5em] text-[0.42em] text-faint">{unit}</small>
          ) : null}
        </span>
        {showDonut ? <Donut value={shown.bar ?? 0} /> : null}
      </span>
      <div className="mt-auto flex min-w-0 flex-col gap-1.5">
        {showBar ? (
          <span className="block h-2 overflow-hidden rounded-full bg-raised">
            <b
              className="block h-full bg-signal"
              style={{ width: `${Math.max(0, Math.min(100, shown.bar ?? 0))}%` }}
            />
          </span>
        ) : null}
        {widget.kind === "top" && zones.caption && shown.sub ? (
          <span className="truncate leading-[1.2] text-muted" style={{ fontSize: px(13) }}>
            {shown.sub}
          </span>
        ) : null}
        {showMeta ? (
          <div className="flex min-w-0 flex-row flex-wrap gap-1.5">
            {chips.slice(0, Math.min(3, budget)).map((chip) => (
              <span
                key={chip}
                className="max-w-full truncate rounded-md bg-raised px-[7px] py-[3px] text-[11px] leading-[1.2] text-muted"
              >
                {chip}
              </span>
            ))}
          </div>
        ) : null}
        {showCaption && widget.kind !== "top" ? (
          <span className="truncate leading-[1.2] text-muted" style={{ fontSize: px(13) }}>
            {shown.sub}
          </span>
        ) : null}
      </div>
    </div>
  );
}

function FaceTitle({ widget }: { widget: PanelWidget }) {
  const text = labelOf(widget);
  if (!text) return null;
  return (
    <span className="inline-flex min-w-0 max-w-full items-center gap-1.5 text-faint [&>svg]:block [&>svg]:shrink-0">
      <CardIcon kind={widget.kind} />
      <span className="shrink-0 text-[12px] leading-[14px]">{text}</span>
    </span>
  );
}

function Donut({ value }: { value: number }) {
  const turn = Math.max(0, Math.min(100, value)) * 3.6;
  return (
    <span
      className="grid size-[52px] shrink-0 place-items-center rounded-full"
      style={{
        background: `conic-gradient(var(--color-signal) ${turn}deg, var(--color-raised) 0deg)`,
      }}
    >
      <i className="size-9 rounded-full bg-panel" />
    </span>
  );
}
