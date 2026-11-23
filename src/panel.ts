export const WIDGETS = [
  { kind: "clock", label: "Время", hint: "крупные часы" },
  { kind: "date", label: "Дата", hint: "число и день" },
  { kind: "weather", label: "Погода", hint: "город, температура" },
  { kind: "cpu", label: "Процессор", hint: "загрузка" },
  { kind: "gpu", label: "Видеокарта", hint: "загрузка" },
  { kind: "ram", label: "Память", hint: "полоса" },
  { kind: "vram", label: "Видеопамять", hint: "полоса" },
  { kind: "disk", label: "Диски", hint: "сколько занято" },
  { kind: "cores", label: "Ядра", hint: "сетка" },
  { kind: "uptime", label: "Аптайм", hint: "сколько включён" },
  { kind: "host", label: "Компьютер", hint: "имя машины" },
  { kind: "cursor", label: "Лимит Cursor", hint: "период, Auto, API" },
  { kind: "grok", label: "Лимит Grok", hint: "недельный процент" },
  { kind: "text", label: "Надпись", hint: "свой текст" },
  { kind: "board", label: "Плата", hint: "температура и память" },
] as const;

export type WidgetKind = (typeof WIDGETS)[number]["kind"];
export type WidgetSpan = "full" | "half";

export type PanelWidget = {
  kind: WidgetKind;
  span: WidgetSpan;
  label: string;
};

export type PanelPage = {
  title: string;
  widgets: PanelWidget[];
};

export type PanelLayout = {
  city: string;
  pages: PanelPage[];
};

export type PanelLive = {
  temp: number | null;
  condition: string;
  place: string;
  humidity: number | null;
  diskUsed: number;
  diskTotal: number;
  host: string;
  linked: boolean;
};

export function widgetMeta(kind: WidgetKind) {
  return WIDGETS.find((item) => item.kind === kind) ?? WIDGETS[0];
}

export function defaultSpan(kind: WidgetKind): WidgetSpan {
  if (kind === "date" || kind === "cpu" || kind === "gpu" || kind === "ram" || kind === "vram" || kind === "disk" || kind === "uptime" || kind === "host" || kind === "board") {
    return "half";
  }
  return "full";
}

export function defaultLayout(): PanelLayout {
  return {
    city: "Москва",
    pages: [
      {
        title: "Время",
        widgets: [
          { kind: "clock", span: "full", label: "" },
          { kind: "date", span: "half", label: "" },
          { kind: "weather", span: "half", label: "" },
        ],
      },
      {
        title: "Нагрузка",
        widgets: [
          { kind: "cpu", span: "half", label: "" },
          { kind: "gpu", span: "half", label: "" },
          { kind: "ram", span: "half", label: "" },
          { kind: "disk", span: "half", label: "" },
        ],
      },
      {
        title: "Лимиты",
        widgets: [
          { kind: "cursor", span: "full", label: "" },
          { kind: "grok", span: "full", label: "" },
        ],
      },
      { title: "Ядра", widgets: [{ kind: "cores", span: "full", label: "" }] },
    ],
  };
}

export function isWidgetKind(value: string): value is WidgetKind {
  return WIDGETS.some((item) => item.kind === value);
}
