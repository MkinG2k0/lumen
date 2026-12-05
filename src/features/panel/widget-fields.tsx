import {
  DIGIT_FACES,
  SIZE_PRESETS,
  cssHex,
  digitFaceCss,
  normalizeOpts,
  resolvedFont,
  widgetMeta,
  type CardShape,
  type PanelLayout,
  type PanelWidget,
  type WidgetOpts,
} from "@entities/panel";
import { patchWidget } from "@shared/lib/layout-edit";
import { PrintLink } from "./bambu-form";
import { DigitPick, Toggle } from "./theme-fields";

const METER_KINDS = new Set(["cpu", "gpu", "ram", "vram", "disk", "cursor", "grok", "print"]);

export function WidgetFields({
  layout,
  page,
  widget,
  index,
  onLayout,
  onRemoveWidget,
}: {
  layout: PanelLayout;
  page: number;
  widget: PanelWidget | undefined;
  index: number | null;
  onLayout: (layout: PanelLayout) => void;
  onRemoveWidget: () => void;
}) {
  const current = layout.pages[page];
  if (!widget || index == null || !current) {
    return (
      <p className="px-1 text-[12px] leading-relaxed text-faint">
        Выберите плитку на превью или перетащите виджет из списка слева.
      </p>
    );
  }
  const opts = normalizeOpts(widget.kind, widget.opts);
  const setOpts = (patch: Partial<WidgetOpts>) =>
    onLayout(patchWidget(layout, page, index, { opts: { ...opts, ...patch } }));

  return (
    <div className="flex flex-col gap-2">
      <span className="px-1 text-[13px] text-muted">{widgetMeta(widget.kind).label}</span>

      {widget.kind === "cores" && (
        <Toggle
          label="P и E ядра"
          hint="Разный цвет, если процессор гибридный. P — акцент, E — холодный"
          on={opts.pe}
          onChange={(pe) => setOpts({ pe })}
        />
      )}

      {widget.kind !== "text" && (
        <Toggle
          label="Хедер"
          hint="Иконка и название сверху карточки"
          on={opts.showLabel}
          onChange={(showLabel) => setOpts({ showLabel })}
        />
      )}

      <span className="px-1 text-[12px] text-faint">Размер</span>
      <div className="flex flex-wrap gap-1.5">
        {SIZE_PRESETS.map((preset) => {
          const on = widget.w === preset.w && widget.h === preset.h;
          return (
            <button
              key={preset.id}
              type="button"
              className="group-data-[dragging]:cursor-grabbing max-w-[200px] cursor-grab truncate rounded-full border-0 bg-transparent px-3 py-[7px] text-[13px] text-muted hover:bg-white/[0.06] hover:text-ink aria-selected:bg-white/[0.06] aria-selected:text-ink"
              aria-pressed={on}
              onClick={() => onLayout(patchWidget(layout, page, index, { w: preset.w, h: preset.h }))}
            >
              {preset.label}
            </button>
          );
        })}
      </div>
      <div className="flex gap-2">
        <label className="flex min-w-0 flex-1 flex-col gap-1">
          <span className="px-1 text-[11px] text-faint">W</span>
          <input
            className="w-full rounded-xl border border-line bg-surface px-[13px] py-[11px] text-[14px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
            type="number"
            min={1}
            max={4}
            value={widget.w}
            onChange={(event) =>
              onLayout(patchWidget(layout, page, index, { w: Number(event.target.value) || 1 }))
            }
          />
        </label>
        <label className="flex min-w-0 flex-1 flex-col gap-1">
          <span className="px-1 text-[11px] text-faint">H</span>
          <input
            className="w-full rounded-xl border border-line bg-surface px-[13px] py-[11px] text-[14px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
            type="number"
            min={1}
            max={6}
            value={widget.h}
            onChange={(event) =>
              onLayout(patchWidget(layout, page, index, { h: Number(event.target.value) || 1 }))
            }
          />
        </label>
      </div>

      {widget.kind === "text" && (
        <input
          className="w-full rounded-xl border border-line bg-surface px-[13px] py-[11px] text-[14px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
          maxLength={28}
          placeholder="Текст надписи"
          value={widget.label}
          onChange={(event) => onLayout(patchWidget(layout, page, index, { label: event.target.value }))}
        />
      )}

      <span className="px-1 text-[12px] text-faint">Шрифт цифр</span>
      <div className="grid grid-cols-4 gap-1.5">
        <DigitPick
          pressed={opts.font === "inherit"}
          family={digitFaceCss(resolvedFont(layout.theme.font, "inherit"))}
          label="как на плате"
          ink={cssHex(layout.theme.ink)}
          bg={cssHex(layout.theme.bg)}
          onClick={() => setOpts({ font: "inherit" })}
        />
        {DIGIT_FACES.map((item) => (
          <DigitPick
            key={item.id}
            pressed={opts.font === item.id}
            family={item.css}
            label={item.label}
            ink={cssHex(layout.theme.ink)}
            bg={cssHex(layout.theme.bg)}
            onClick={() => setOpts({ font: item.id })}
          />
        ))}
      </div>
      <label className="flex min-w-0 flex-col gap-1">
        <span className="px-1 text-[11px] text-faint">Размер, px · 0 — авто</span>
        <input
          className="w-full rounded-xl border border-line bg-surface px-[13px] py-[11px] text-[14px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
          type="number"
          min={0}
          max={96}
          step={1}
          value={opts.fontSize}
          onChange={(event) => {
            const raw = Number(event.target.value);
            setOpts({ fontSize: Number.isFinite(raw) ? Math.max(0, Math.min(96, Math.round(raw))) : 0 });
          }}
        />
      </label>

      {METER_KINDS.has(widget.kind) && (
        <>
          <span className="px-1 text-[12px] text-faint">Вид</span>
          <div className="flex flex-wrap gap-1.5">
            {(
              [
                ["bar", "загрузка"],
                ["donut", "донат"],
                ["value", "число"],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                className="group-data-[dragging]:cursor-grabbing max-w-[200px] cursor-grab truncate rounded-full border-0 bg-transparent px-3 py-[7px] text-[13px] text-muted hover:bg-white/[0.06] hover:text-ink aria-selected:bg-white/[0.06] aria-selected:text-ink"
                aria-pressed={opts.shape === id}
                onClick={() => setOpts({ shape: id satisfies CardShape, bar: id === "bar" })}
              >
                {label}
              </button>
            ))}
          </div>
        </>
      )}

      <div className="flex flex-col gap-1 pt-1">
        <span className="px-1 text-[12px] text-faint">Содержимое</span>
        {widget.kind === "clock" && (
          <Toggle label="Секунды" on={opts.seconds} onChange={(seconds) => setOpts({ seconds })} />
        )}
        {widget.kind === "print" && <PrintLink />}
        {widget.kind === "prayer" && (
          <p className="px-1 text-[11px] leading-relaxed text-faint">
            Фаджр, зухр, аср, магриб и иша. Город, метод расчёта и мазхаб настраиваются во вкладке
            «Плата».
          </p>
        )}
        {widget.kind === "date" && (
          <Toggle
            label="День недели"
            on={opts.weekday}
            onChange={(weekday) => setOpts({ weekday })}
          />
        )}
        {widget.kind === "weather" && (
          <>
            <Toggle label="Город" on={opts.place} onChange={(place) => setOpts({ place })} />
            <Toggle
              label="Условие"
              hint="ясно / дождь / снег"
              on={opts.condition}
              onChange={(condition) => setOpts({ condition })}
            />
            <Toggle
              label="Влажность"
              on={opts.humidity}
              onChange={(humidity) => setOpts({ humidity })}
            />
            <Toggle
              label="Ощущается"
              on={opts.feels}
              onChange={(feels) => setOpts({ feels })}
            />
            <Toggle label="Ветер" on={opts.wind} onChange={(wind) => setOpts({ wind })} />
            <Toggle label="UV" on={opts.uv} onChange={(uv) => setOpts({ uv })} />
          </>
        )}
        {widget.kind === "top" && (
          <Toggle
            label="Топ GPU"
            hint="вторая строка"
            on={opts.detail}
            onChange={(detail) => setOpts({ detail })}
          />
        )}
        {widget.kind === "devices" && (
          <p className="px-1 text-[11px] leading-relaxed text-faint">
            До трёх устройств: сначала подключённые с низким зарядом. AirPods — L / R / кейс.
          </p>
        )}
        {(widget.kind === "cpu" || widget.kind === "gpu") && (
          <>
            <Toggle
              label={widget.kind === "cpu" ? "Частота" : "Имя карты"}
              on={opts.detail}
              onChange={(detail) => setOpts({ detail })}
            />
            <Toggle
              label="Температура"
              on={opts.temp}
              onChange={(temp) => setOpts({ temp })}
            />
            <Toggle
              label="Мощность"
              on={opts.watts}
              onChange={(watts) => setOpts({ watts })}
            />
          </>
        )}
        {(widget.kind === "ram" || widget.kind === "vram" || widget.kind === "disk") && (
          <Toggle
            label="Объём used / total"
            on={opts.bytes}
            onChange={(bytes) => setOpts({ bytes })}
          />
        )}
      </div>

      <button
        type="button"
        className="rounded-lg border border-[color-mix(in_srgb,#c45c5c_55%,var(--color-line))] bg-[color-mix(in_srgb,#c45c5c_14%,var(--color-raised))] px-3 py-2 text-[13px] text-[color-mix(in_srgb,#e8a0a0_70%,var(--color-ink))] transition-[background-color,border-color] duration-150 enabled:hover:border-[color-mix(in_srgb,#c45c5c_75%,var(--color-line))] enabled:hover:bg-[color-mix(in_srgb,#c45c5c_22%,var(--color-raised))] self-start"
        disabled={current.widgets.length < 2}
        onClick={onRemoveWidget}
      >
        Удалить виджет
      </button>
    </div>
  );
}
