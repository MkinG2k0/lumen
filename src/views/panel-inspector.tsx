import {
  columnsOf,
  cssHex,
  FONTS,
  hexOf,
  PALETTES,
  widgetMeta,
  type PanelLayout,
  type PanelWidget,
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
  if (!current) return null;
  const city = layout.city.trim() || "Москва";
  return (
    <aside className="studio-rail right">
      <PageFields layout={layout} page={page} onLayout={onLayout} onRemovePage={onRemovePage} />
      <WidgetFields layout={layout} page={page} widget={widget} index={selected} onLayout={onLayout} onRemoveWidget={onRemoveWidget} />
      <ThemeFields layout={layout} onLayout={onLayout} />
      <label className="flex flex-col gap-1">
        <span className="px-1 text-[12px] text-faint">Город для погоды</span>
        <select className="field" value={city} onChange={(event) => onLayout({ ...layout, city: event.target.value })}>
          {weatherCities(city).map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </select>
      </label>
    </aside>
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
      <span className="px-1 text-[12px] text-faint">Страница</span>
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
      <button type="button" className="quiet self-start" disabled={layout.pages.length < 2} onClick={onRemovePage}>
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
    return <p className="px-1 text-[12px] leading-relaxed text-faint">Выберите виджет на стекле или перетащите новый из списка.</p>;
  }
  const columns = columnsOf(current);
  return (
    <div className="flex flex-col gap-2">
      <span className="px-1 text-[12px] text-faint">Виджет</span>
      <span className="px-1 text-[13px]">{widgetMeta(widget.kind).label}</span>
      {columns === 2 && (
        <div className="seg">
          <button type="button" aria-pressed={widget.span === "half"} onClick={() => onLayout(patchWidget(layout, page, index, { span: "half" }))}>
            половина
          </button>
          <button type="button" aria-pressed={widget.span === "full"} onClick={() => onLayout(patchWidget(layout, page, index, { span: "full" }))}>
            вся ширина
          </button>
        </div>
      )}
      {widget.kind === "text" && (
        <input
          className="field"
          maxLength={28}
          placeholder="Текст надписи"
          value={widget.label}
          onChange={(event) => onLayout(patchWidget(layout, page, index, { label: event.target.value }))}
        />
      )}
      <button type="button" className="quiet self-start" disabled={current.widgets.length < 2} onClick={onRemoveWidget}>
        Убрать виджет
      </button>
    </div>
  );
}

function ThemeFields({ layout, onLayout }: { layout: PanelLayout; onLayout: (layout: PanelLayout) => void }) {
  const theme = layout.theme;
  const paint = (patch: Partial<typeof theme>) => onLayout({ ...layout, theme: { ...theme, ...patch } });
  return (
    <div className="flex flex-col gap-3">
      <span className="px-1 text-[12px] text-faint">Шрифт</span>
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
      <span className="px-1 text-[12px] text-faint">Палитра</span>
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
