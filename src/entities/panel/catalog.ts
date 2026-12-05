import type { DigitFace, PanelFont, SizePreset, WidgetKind } from "./types";

export const WIDGETS = [
  { kind: "clock", label: "Время", hint: "крупные часы" },
  { kind: "date", label: "Дата", hint: "число и день" },
  { kind: "weather", label: "Погода", hint: "город, температура, ощущ., ветер, UV" },
  { kind: "prayer", label: "Намаз", hint: "следующий намаз и все пять" },
  { kind: "print", label: "Печать", hint: "прогресс Bambu Lab" },
  { kind: "devices", label: "Устройства", hint: "заряд мыши и наушников" },
  { kind: "cpu", label: "Процессор", hint: "загрузка" },
  { kind: "gpu", label: "Видеокарта", hint: "загрузка" },
  { kind: "ram", label: "Память", hint: "полоса" },
  { kind: "vram", label: "Видеопамять", hint: "полоса" },
  { kind: "disk", label: "Диски", hint: "сколько занято" },
  { kind: "cores", label: "Ядра", hint: "сетка" },
  { kind: "top", label: "Топ процесс", hint: "кто жрёт CPU" },
  { kind: "uptime", label: "Включён", hint: "сколько включён" },
  { kind: "host", label: "Компьютер", hint: "имя машины" },
  { kind: "cursor", label: "Лимит Cursor", hint: "период, Auto, API" },
  { kind: "grok", label: "Лимит Grok", hint: "недельный процент" },
  { kind: "text", label: "Надпись", hint: "свой текст" },
  { kind: "board", label: "Плата", hint: "температура и память" },
] as const satisfies ReadonlyArray<{ kind: WidgetKind; label: string; hint: string }>;

export const SIZE_PRESETS: SizePreset[] = [
  { id: "1x1", label: "1×1", w: 1, h: 1 },
  { id: "2x1", label: "2×1", w: 2, h: 1 },
  { id: "1x2", label: "1×2", w: 1, h: 2 },
  { id: "2x2", label: "2×2", w: 2, h: 2 },
  { id: "4x1", label: "4×1", w: 4, h: 1 },
  { id: "4x2", label: "4×2", w: 4, h: 2 },
  { id: "4x4", label: "4×4", w: 4, h: 4 },
];

export const DIGIT_FACES = [
  { id: "consola", label: "Consolas", css: "Consolas, ui-monospace, monospace" },
  { id: "segoe", label: "Segoe", css: '"Segoe UI", sans-serif' },
  { id: "bahn", label: "Bahnschrift", css: "Bahnschrift, sans-serif" },
] as const satisfies ReadonlyArray<{ id: DigitFace; label: string; css: string }>;

export const PALETTES = [
  { id: "night", label: "Ночь", ink: "F4F4F5", bg: "09090B", card: "101012", accent: "D5DDD0" },
  { id: "paper", label: "Бумага", ink: "1C1917", bg: "F4F1EA", card: "FFFDF8", accent: "9A3412" },
  { id: "amber", label: "Янтарь", ink: "F6E7C1", bg: "140E08", card: "1C140C", accent: "E8A317" },
  { id: "sea", label: "Море", ink: "E7F2F6", bg: "071018", card: "0C1822", accent: "7EC8C3" },
  { id: "forest", label: "Лес", ink: "E7F0E4", bg: "0C100E", card: "141A16", accent: "8FBF7A" },
] as const;

export const CATEGORIES = [
  { id: "time", label: "Время", kinds: ["clock", "date", "uptime", "prayer"] },
  { id: "print", label: "Печать", kinds: ["print"] },
  { id: "place", label: "Место", kinds: ["weather"] },
  { id: "load", label: "Нагрузка", kinds: ["cpu", "gpu", "ram", "vram", "cores", "top"] },
  { id: "machine", label: "Машина", kinds: ["disk", "host", "board", "devices"] },
  { id: "limits", label: "Лимиты", kinds: ["cursor", "grok"] },
  { id: "own", label: "Своё", kinds: ["text"] },
] as const;

export const WEATHER_LANGS = [
  { id: "ru", label: "Русский" },
  { id: "en", label: "English" },
  { id: "uk", label: "Українська" },
  { id: "de", label: "Deutsch" },
  { id: "fr", label: "Français" },
  { id: "es", label: "Español" },
  { id: "tr", label: "Türkçe" },
  { id: "ar", label: "العربية" },
] as const;

export const PRAYER_METHODS = [
  { id: 14, label: "ДУМ РФ (Россия)" },
  { id: 3, label: "Muslim World League (MWL)" },
  { id: 2, label: "ISNA (Северная Америка)" },
  { id: 4, label: "Umm Al-Qura (Мекка)" },
  { id: 5, label: "Egyptian General Authority" },
  { id: 13, label: "Diyanet (Турция)" },
  { id: 12, label: "UOIF (Франция)" },
  { id: 1, label: "Карачи (University of Islamic Sciences)" },
  { id: 0, label: "Jafari (Shia Ithna-Ashari)" },
  { id: 7, label: "Тегеран (Institute of Geophysics)" },
  { id: 8, label: "Gulf Region" },
  { id: 9, label: "Кувейт" },
  { id: 10, label: "Катар" },
  { id: 11, label: "MUIS (Сингапур)" },
  { id: 15, label: "Moonsighting Committee" },
  { id: 16, label: "Дубай" },
  { id: 17, label: "JAKIM (Малайзия)" },
  { id: 18, label: "Тунис" },
  { id: 19, label: "Алжир" },
  { id: 20, label: "KEMENAG (Индонезия)" },
  { id: 21, label: "Марокко" },
  { id: 22, label: "Лиссабон" },
  { id: 23, label: "Иордания" },
] as const;

export const PRAYER_SCHOOLS = [
  { id: 0, label: "Шафиитский (стандарт)" },
  { id: 1, label: "Ханафитский" },
] as const;

export function widgetMeta(kind: WidgetKind) {
  return WIDGETS.find((item) => item.kind === kind) ?? WIDGETS[0];
}

export function isWidgetKind(value: string): value is WidgetKind {
  return WIDGETS.some((item) => item.kind === value);
}

export function isDigitFace(value: string): value is DigitFace {
  return DIGIT_FACES.some((item) => item.id === value);
}

export function digitFaceCss(face: DigitFace) {
  return DIGIT_FACES.find((item) => item.id === face)?.css ?? DIGIT_FACES[0].css;
}

export function resolvedFont(theme: PanelFont, font: string | undefined): DigitFace {
  if (font && isDigitFace(font)) return font;
  return isDigitFace(theme) ? theme : "consola";
}

export function isPanelFont(value: string): value is PanelFont {
  return isDigitFace(value);
}
