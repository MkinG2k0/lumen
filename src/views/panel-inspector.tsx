import { useEffect, useState } from "react";

import {
  cssHex,
  FONTS,
  hexOf,
  normalizeOpts,
  PALETTES,
  SIZE_PRESETS,
  widgetMeta,
  type PanelChrome,
  type PanelLayout,
  type PanelWidget,
  type WidgetOpts,
} from "../panel";
import { patchWidget } from "../lib/layout-edit";

const WEATHER_CITIES = [
  "Москва",
  "Санкт-Петербург",
  "Новосибирск",
  "Екатеринбург",
  "Казань",
  "Нижний Новгород",
  "Челябинск",
  "Самара",
  "Омск",
  "Ростов-на-Дону",
  "Уфа",
  "Красноярск",
  "Воронеж",
  "Пермь",
  "Волгоград",
  "Краснодар",
  "Саратов",
  "Тюмень",
  "Тольятти",
  "Ижевск",
  "Барнаул",
  "Ульяновск",
  "Иркутск",
  "Хабаровск",
  "Ярославль",
  "Владивосток",
  "Махачкала",
  "Томск",
  "Оренбург",
  "Кемерово",
  "Новокузнецк",
  "Рязань",
  "Астрахань",
  "Пенза",
  "Липецк",
  "Киров",
  "Чебоксары",
  "Калининград",
  "Тула",
  "Курск",
  "Ставрополь",
  "Сочи",
  "Севастополь",
  "Симферополь",
  "Грозный",
  "Владикавказ",
  "Нальчик",
  "Пятигорск",
  "Сургут",
  "Якутск",
  "Мурманск",
  "Архангельск",
  "Петрозаводск",
  "Сыктывкар",
  "Магадан",
  "Южно-Сахалинск",
  "Петропавловск-Камчатский",
] as const;

type Tab = "board" | "page" | "card";

type Props = {
  layout: PanelLayout;
  page: number;
  selected: number | null;
  onLayout: (layout: PanelLayout) => void;
  onRemovePage: () => void;
  onRemoveWidget: () => void;
};

function weatherCities(current: string) {
  const city = current.trim();
  if (!city || (WEATHER_CITIES as readonly string[]).includes(city)) return [...WEATHER_CITIES];
  return [city, ...WEATHER_CITIES];
}

export function PanelInspector({ layout, page, selected, onLayout, onRemovePage, onRemoveWidget }: Props) {
  const current = layout.pages[page] ?? layout.pages[0];
  const widget = selected == null ? undefined : current?.widgets[selected];
  const [tab, setTab] = useState<Tab>("board");

  useEffect(() => {
    if (selected != null) setTab("card");
  }, [selected]);

  if (!current) return null;
  const city = layout.city.trim() || "Москва";

  return (
    <aside className="studio-rail right">
      <div className="seg inspector-tabs">
        <button type="button" aria-pressed={tab === "board"} onClick={() => setTab("board")}>
          Плата
        </button>
        <button type="button" aria-pressed={tab === "page"} onClick={() => setTab("page")}>
          Страница
        </button>
        <button type="button" aria-pressed={tab === "card"} onClick={() => setTab("card")}>
          Карточка
        </button>
      </div>

      {tab === "board" && (
        <div className="inspector-pane">
          <ChromeFields layout={layout} onLayout={onLayout} />
          <ThemeFields layout={layout} onLayout={onLayout} />
          <label className="flex flex-col gap-1">
            <span className="px-1 text-[13px] text-muted">Город для погоды</span>
            <select className="field" value={city} onChange={(event) => onLayout({ ...layout, city: event.target.value })}>
              {weatherCities(city).map((name) => (
                <option key={name} value={name}>
                  {name}
                </option>
              ))}
            </select>
          </label>
        </div>
      )}

      {tab === "page" && (
        <div className="inspector-pane">
          <PageFields layout={layout} page={page} onLayout={onLayout} onRemovePage={onRemovePage} />
        </div>
      )}

      {tab === "card" && (
        <div className="inspector-pane">
          <WidgetFields
            layout={layout}
            page={page}
            widget={widget}
            index={selected}
            onLayout={onLayout}
            onRemoveWidget={onRemoveWidget}
          />
        </div>
      )}
    </aside>
  );
}

function Toggle({
  label,
  hint,
  on,
  onChange,
}: {
  label: string;
  hint?: string;
  on: boolean;
  onChange: (value: boolean) => void;
}) {
  return (
    <button type="button" className="row" aria-pressed={on} onClick={() => onChange(!on)}>
      <span className="min-w-0">
        <span className="block text-[13px] text-ink">{label}</span>
        {hint ? <span className="mt-0.5 block text-[11px] leading-relaxed text-faint">{hint}</span> : null}
      </span>
      <span className="shrink-0 font-mono text-[11px] text-muted">{on ? "вкл" : "выкл"}</span>
    </button>
  );
}

function ChromeFields({ layout, onLayout }: { layout: PanelLayout; onLayout: (layout: PanelLayout) => void }) {
  const chrome = layout.chrome;
  const paint = (patch: Partial<PanelChrome>) => onLayout({ ...layout, chrome: { ...chrome, ...patch } });
  return (
    <div className="flex flex-col gap-1">
      <span className="px-1 text-[13px] text-muted">Шапка</span>
      <Toggle
        label="Верхний тулбар"
        hint="Шапка с названием, точками и часами"
        on={chrome.header}
        onChange={(header) => paint({ header })}
      />
      {chrome.header && (
        <>
          <Toggle label="Заголовок страницы" on={chrome.title} onChange={(title) => paint({ title })} />
          <Toggle label="Точки страниц" on={chrome.dots} onChange={(dots) => paint({ dots })} />
          <Toggle label="Часы в шапке" on={chrome.clock} onChange={(clock) => paint({ clock })} />
        </>
      )}
    </div>
  );
}

function PageFields({
  layout,
  page,
  onLayout,
  onRemovePage,
}: {
  layout: PanelLayout;
  page: number;
  onLayout: (layout: PanelLayout) => void;
  onRemovePage: () => void;
}) {
  const current = layout.pages[page];
  return (
    <div className="flex flex-col gap-2">
      <span className="px-1 text-[13px] text-muted">Название</span>
      <input
        className="field"
        value={current?.title ?? ""}
        maxLength={18}
        onChange={(event) =>
          onLayout({
            ...layout,
            pages: layout.pages.map((item, index) => (index === page ? { ...item, title: event.target.value } : item)),
          })
        }
      />
      <p className="px-1 text-[12px] text-faint">Плиток: {current?.widgets.length ?? 0}</p>
      <button type="button" className="danger self-start" disabled={layout.pages.length < 2} onClick={onRemovePage}>
        Удалить страницу
      </button>
    </div>
  );
}

function WidgetFields({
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
    return <p className="px-1 text-[12px] leading-relaxed text-faint">Выберите плитку на превью или перетащите виджет из списка слева.</p>;
  }
  const opts = normalizeOpts(widget.kind, widget.opts);
  const setOpts = (patch: Partial<WidgetOpts>) =>
    onLayout(patchWidget(layout, page, index, { opts: { ...opts, ...patch } }));

  return (
    <div className="flex flex-col gap-2">
      <span className="px-1 text-[13px] text-muted">{widgetMeta(widget.kind).label}</span>

      <span className="px-1 text-[12px] text-faint">Размер</span>
      <div className="size-presets">
        {SIZE_PRESETS.map((preset) => {
          const on = widget.w === preset.w && widget.h === preset.h;
          return (
            <button
              key={preset.id}
              type="button"
              className="chip"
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
            className="field"
            type="number"
            min={1}
            max={4}
            value={widget.w}
            onChange={(event) => onLayout(patchWidget(layout, page, index, { w: Number(event.target.value) || 1 }))}
          />
        </label>
        <label className="flex min-w-0 flex-1 flex-col gap-1">
          <span className="px-1 text-[11px] text-faint">H</span>
          <input
            className="field"
            type="number"
            min={1}
            max={6}
            value={widget.h}
            onChange={(event) => onLayout(patchWidget(layout, page, index, { h: Number(event.target.value) || 1 }))}
          />
        </label>
      </div>

      {widget.kind === "text" && (
        <input
          className="field"
          maxLength={28}
          placeholder="Текст надписи"
          value={widget.label}
          onChange={(event) => onLayout(patchWidget(layout, page, index, { label: event.target.value }))}
        />
      )}

      <div className="flex flex-col gap-1 pt-1">
        <span className="px-1 text-[12px] text-faint">Содержимое</span>
        {widget.kind !== "text" && (
          <Toggle label="Подпись карточки" hint="Слово сверху: погода, процессор…" on={opts.showLabel} onChange={(showLabel) => setOpts({ showLabel })} />
        )}
        {widget.kind === "clock" && <Toggle label="Секунды" on={opts.seconds} onChange={(seconds) => setOpts({ seconds })} />}
        {widget.kind === "date" && <Toggle label="День недели" on={opts.weekday} onChange={(weekday) => setOpts({ weekday })} />}
        {widget.kind === "weather" && (
          <>
            <Toggle label="Город" on={opts.place} onChange={(place) => setOpts({ place })} />
            <Toggle label="Условие" hint="ясно / дождь / снег" on={opts.condition} onChange={(condition) => setOpts({ condition })} />
            <Toggle label="Влажность" on={opts.humidity} onChange={(humidity) => setOpts({ humidity })} />
          </>
        )}
        {(widget.kind === "cpu" || widget.kind === "gpu") && (
          <>
            <Toggle
              label={widget.kind === "cpu" ? "Частота" : "Имя карты"}
              on={opts.detail}
              onChange={(detail) => setOpts({ detail })}
            />
            <Toggle label="Температура" on={opts.temp} onChange={(temp) => setOpts({ temp })} />
            <Toggle label="Мощность" on={opts.watts} onChange={(watts) => setOpts({ watts })} />
          </>
        )}
        {(widget.kind === "ram" || widget.kind === "vram" || widget.kind === "disk") && (
          <>
            <Toggle label="Полоса" on={opts.bar} onChange={(bar) => setOpts({ bar })} />
            <Toggle label="Объём used / total" on={opts.bytes} onChange={(bytes) => setOpts({ bytes })} />
          </>
        )}
        {(widget.kind === "cursor" || widget.kind === "grok") && (
          <Toggle label="Полоса лимита" on={opts.bar} onChange={(bar) => setOpts({ bar })} />
        )}
      </div>

      <button type="button" className="danger self-start" disabled={current.widgets.length < 2} onClick={onRemoveWidget}>
        Удалить виджет
      </button>
    </div>
  );
}

function ThemeFields({ layout, onLayout }: { layout: PanelLayout; onLayout: (layout: PanelLayout) => void }) {
  const theme = layout.theme;
  const paint = (patch: Partial<typeof theme>) => onLayout({ ...layout, theme: { ...theme, ...patch } });
  return (
    <div className="flex flex-col gap-3">
      <span className="px-1 text-[13px] text-muted">Шрифт платы</span>
      <div className="font-row">
        {FONTS.map((item) => (
          <button key={item.id} type="button" className="font-choice" aria-pressed={theme.font === item.id} onClick={() => paint({ font: item.id })}>
            <span className="font-mono leading-none" style={{ fontSize: item.sample, color: cssHex(theme.ink), background: cssHex(theme.bg) }}>
              12
            </span>
            <span>{item.label}</span>
          </button>
        ))}
      </div>
      <span className="px-1 text-[13px] text-muted">Палитра платы</span>
      <div className="flex flex-wrap gap-2 px-1">
        {PALETTES.map((item) => {
          const on = theme.ink === item.ink && theme.bg === item.bg && theme.card === item.card && theme.accent === item.accent;
          return (
            <button
              key={item.id}
              type="button"
              className="palette-dot"
              aria-pressed={on}
              onClick={() => paint({ ink: item.ink, bg: item.bg, card: item.card, accent: item.accent })}
            >
              <i style={{ background: cssHex(item.bg), boxShadow: `inset 0 0 0 5px ${cssHex(item.card)}` }} />
              {item.label}
            </button>
          );
        })}
      </div>
      <div className="wells">
        <Well label="Фон" value={theme.bg} onChange={(bg) => paint({ bg })} />
        <Well label="Карточка" value={theme.card} onChange={(card) => paint({ card })} />
        <Well label="Текст" value={theme.ink} onChange={(ink) => paint({ ink })} />
        <Well label="Акцент" value={theme.accent} onChange={(accent) => paint({ accent })} />
      </div>
    </div>
  );
}

function Well({ label, value, onChange }: { label: string; value: string; onChange: (value: string) => void }) {
  return (
    <label className="well">
      <input type="color" value={cssHex(value)} onChange={(event) => onChange(hexOf(event.target.value, value))} />
      <span>{label}</span>
    </label>
  );
}
