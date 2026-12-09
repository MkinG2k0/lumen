import { formatHotkey } from "@shared/lib/hotkeys";
import type {
  ActionSpec,
  ButtonBinding,
  MouseProfile,
  PeripheralInfo,
  ThumbWheelMode,
} from "@shared/model/peripherals";

export type MouseVisualKind = "mx-master-4" | "g304" | "generic";

export type GestureSpec = Extract<ActionSpec, { kind: "gesture" }>;

export type MouseButtonDescriptor = {
  cid: number;
  label: string;
  shortLabel: string;
  hint: string;
  defaultLabel: string;
  isHapticPad?: boolean;
  supportsGesture?: boolean;
};

export type ActionOption = {
  id: string;
  label: string;
  shortLabel: string;
  group: string;
  build: () => ActionSpec;
};

export const DEFAULT_GESTURE_THRESHOLD = 180;
export const MIN_GESTURE_THRESHOLD = 40;
export const MAX_GESTURE_THRESHOLD = 600;

const hk = (keys: string): ActionSpec => ({ kind: "hotkey", keys });

export function defaultGestureSpec(): GestureSpec {
  return {
    kind: "gesture",
    click: { kind: "system", command: "showDesktop" },
    left: hk("super+arrowleft"),
    right: hk("super+arrowright"),
    up: hk("super+pageup"),
    down: hk("super+pagedown"),
    threshold: DEFAULT_GESTURE_THRESHOLD,
    continuous: true,
    haptic: true,
  };
}

export const GESTURE_PRESETS: { id: string; label: string; spec: () => Omit<GestureSpec, "kind" | "threshold" | "continuous" | "haptic"> }[] = [
  {
    id: "zones",
    label: "Зоны Lumen",
    spec: () => ({
      click: { kind: "system", command: "showDesktop" },
      left: hk("super+arrowleft"),
      right: hk("super+arrowright"),
      up: hk("super+pageup"),
      down: hk("super+pagedown"),
    }),
  },
  {
    id: "desktops",
    label: "Рабочие столы",
    spec: () => ({
      click: { kind: "system", command: "taskView" },
      left: { kind: "system", command: "switchDesktopLeft" },
      right: { kind: "system", command: "switchDesktopRight" },
      up: { kind: "system", command: "taskView" },
      down: { kind: "system", command: "showDesktop" },
    }),
  },
  {
    id: "tabsMedia",
    label: "Вкладки и медиа",
    spec: () => ({
      click: { kind: "media", command: "playPause" },
      left: hk("ctrl+shift+tab"),
      right: hk("ctrl+tab"),
      up: { kind: "media", command: "volumeUp" },
      down: { kind: "media", command: "volumeDown" },
    }),
  },
];

export const ACTION_OPTIONS: ActionOption[] = [
  { id: "default", label: "Штатно (по умолчанию)", shortLabel: "Штатно", group: "Базовые", build: () => ({ kind: "default" }) },
  { id: "none", label: "Отключено", shortLabel: "Выкл", group: "Базовые", build: () => ({ kind: "none" }) },

  { id: "mouse:back", label: "Назад", shortLabel: "Назад", group: "Навигация и вкладки", build: () => ({ kind: "mouseButton", button: "back" }) },
  { id: "mouse:forward", label: "Вперёд", shortLabel: "Вперёд", group: "Навигация и вкладки", build: () => ({ kind: "mouseButton", button: "forward" }) },
  { id: "hotkey:ctrl+tab", label: "Следующая вкладка (Ctrl+Tab)", shortLabel: "След. вкладка", group: "Навигация и вкладки", build: () => hk("ctrl+tab") },
  { id: "hotkey:ctrl+shift+tab", label: "Предыдущая вкладка (Ctrl+Shift+Tab)", shortLabel: "Пред. вкладка", group: "Навигация и вкладки", build: () => hk("ctrl+shift+tab") },
  { id: "hotkey:ctrl+w", label: "Закрыть вкладку (Ctrl+W)", shortLabel: "Закрыть вкладку", group: "Навигация и вкладки", build: () => hk("ctrl+w") },
  { id: "hotkey:ctrl+shift+t", label: "Вернуть вкладку (Ctrl+Shift+T)", shortLabel: "Вернуть вкладку", group: "Навигация и вкладки", build: () => hk("ctrl+shift+t") },
  { id: "mouse:middle", label: "Средняя кнопка", shortLabel: "Средняя", group: "Навигация и вкладки", build: () => ({ kind: "mouseButton", button: "middle" }) },

  { id: "media:playPause", label: "Воспроизведение / пауза", shortLabel: "Старт / пауза", group: "Медиа и звук", build: () => ({ kind: "media", command: "playPause" }) },
  { id: "media:nextTrack", label: "Следующий трек", shortLabel: "След. трек", group: "Медиа и звук", build: () => ({ kind: "media", command: "nextTrack" }) },
  { id: "media:prevTrack", label: "Предыдущий трек", shortLabel: "Пред. трек", group: "Медиа и звук", build: () => ({ kind: "media", command: "prevTrack" }) },
  { id: "media:volumeUp", label: "Громкость +", shortLabel: "Громкость +", group: "Медиа и звук", build: () => ({ kind: "media", command: "volumeUp" }) },
  { id: "media:volumeDown", label: "Громкость −", shortLabel: "Громкость −", group: "Медиа и звук", build: () => ({ kind: "media", command: "volumeDown" }) },
  { id: "media:mute", label: "Без звука (Mute)", shortLabel: "Mute", group: "Медиа и звук", build: () => ({ kind: "media", command: "mute" }) },

  { id: "system:showDesktop", label: "Рабочий стол (Win+D)", shortLabel: "Раб. стол", group: "Окна и система", build: () => ({ kind: "system", command: "showDesktop" }) },
  { id: "system:taskView", label: "Представление задач (Win+Tab)", shortLabel: "Все окна", group: "Окна и система", build: () => ({ kind: "system", command: "taskView" }) },
  { id: "system:switchDesktopLeft", label: "Рабочий стол влево", shortLabel: "Стол ←", group: "Окна и система", build: () => ({ kind: "system", command: "switchDesktopLeft" }) },
  { id: "system:switchDesktopRight", label: "Рабочий стол вправо", shortLabel: "Стол →", group: "Окна и система", build: () => ({ kind: "system", command: "switchDesktopRight" }) },
  { id: "hotkey:super+arrowleft", label: "Зона влево (Win+←)", shortLabel: "Зона ←", group: "Окна и система", build: () => hk("super+arrowleft") },
  { id: "hotkey:super+arrowright", label: "Зона вправо (Win+→)", shortLabel: "Зона →", group: "Окна и система", build: () => hk("super+arrowright") },
  { id: "hotkey:super+pageup", label: "Окно выше в зоне (Win+PgUp)", shortLabel: "Окно ↑", group: "Окна и система", build: () => hk("super+pageup") },
  { id: "hotkey:super+pagedown", label: "Окно ниже в зоне (Win+PgDn)", shortLabel: "Окно ↓", group: "Окна и система", build: () => hk("super+pagedown") },
  { id: "system:lockScreen", label: "Заблокировать экран", shortLabel: "Блок экрана", group: "Окна и система", build: () => ({ kind: "system", command: "lockScreen" }) },

  { id: "hotkey:ctrl+c", label: "Копировать (Ctrl+C)", shortLabel: "Копировать", group: "Правка", build: () => hk("ctrl+c") },
  { id: "hotkey:ctrl+v", label: "Вставить (Ctrl+V)", shortLabel: "Вставить", group: "Правка", build: () => hk("ctrl+v") },
  { id: "hotkey:ctrl+z", label: "Отменить (Ctrl+Z)", shortLabel: "Отменить", group: "Правка", build: () => hk("ctrl+z") },

  { id: "lumen:panel.toggle", label: "Lumen: показать / скрыть", shortLabel: "Lumen", group: "Lumen", build: () => ({ kind: "lumen", action: "panel.toggle" }) },
  { id: "lumen:clipboard.open", label: "Lumen: буфер обмена", shortLabel: "Буфер", group: "Lumen", build: () => ({ kind: "lumen", action: "clipboard.open" }) },
  { id: "lumen:audio.open", label: "Lumen: аудио", shortLabel: "Аудио", group: "Lumen", build: () => ({ kind: "lumen", action: "audio.open" }) },
  { id: "lumen:capture.region", label: "Lumen: скриншот области", shortLabel: "Скриншот", group: "Lumen", build: () => ({ kind: "lumen", action: "capture.region" }) },
  { id: "lumen:translate.overlay", label: "Lumen: перевод области", shortLabel: "Перевод", group: "Lumen", build: () => ({ kind: "lumen", action: "translate.overlay" }) },

  { id: "dpiCycle", label: "Смена DPI по кругу", shortLabel: "Смена DPI", group: "DPI", build: () => ({ kind: "dpiCycle" }) },
  { id: "dpiUp", label: "DPI выше", shortLabel: "DPI +", group: "DPI", build: () => ({ kind: "dpiUp" }) },
  { id: "dpiDown", label: "DPI ниже", shortLabel: "DPI −", group: "DPI", build: () => ({ kind: "dpiDown" }) },
];

const OPTION_BY_ID = new Map(ACTION_OPTIONS.map((o) => [o.id, o]));

export function actionToOptionId(spec: ActionSpec): string {
  switch (spec.kind) {
    case "default":
      return "default";
    case "none":
      return "none";
    case "gesture":
      return "gesture";
    case "dpiCycle":
      return "dpiCycle";
    case "dpiUp":
      return "dpiUp";
    case "dpiDown":
      return "dpiDown";
    case "media":
      return `media:${spec.command}`;
    case "mouseButton":
      return `mouse:${spec.button}`;
    case "system":
      return `system:${spec.command}`;
    case "lumen":
      return `lumen:${spec.action}`;
    case "hotkey": {
      const normalized = `hotkey:${spec.keys.trim().toLowerCase()}`;
      return OPTION_BY_ID.has(normalized) ? normalized : "hotkey:custom";
    }
    default:
      return "default";
  }
}

export function optionIdToAction(id: string, prev?: ActionSpec): ActionSpec {
  if (id === "gesture") {
    return prev?.kind === "gesture" ? prev : defaultGestureSpec();
  }
  if (id === "hotkey:custom") {
    return prev?.kind === "hotkey" ? prev : { kind: "hotkey", keys: "" };
  }
  return OPTION_BY_ID.get(id)?.build() ?? { kind: "default" };
}

export function actionShortLabel(spec: ActionSpec | undefined, defaultLabel = "Штатно"): string {
  if (!spec || spec.kind === "default") return defaultLabel;
  if (spec.kind === "gesture") return "Жесты";
  if (spec.kind === "hotkey") {
    const preset = OPTION_BY_ID.get(`hotkey:${spec.keys.trim().toLowerCase()}`);
    if (preset) return preset.shortLabel;
    return spec.keys ? formatHotkey(spec.keys) : "Хоткей…";
  }
  const opt = OPTION_BY_ID.get(actionToOptionId(spec));
  return opt?.shortLabel ?? defaultLabel;
}

export function detectMouseVisual(info: PeripheralInfo): MouseVisualKind {
  const lower = info.name.toLowerCase();
  if (lower.includes("mx master") || lower.includes("master 4") || (info.capabilities.haptics && info.capabilities.thumbWheel)) {
    return "mx-master-4";
  }
  if (
    lower.includes("g304") ||
    lower.includes("g305") ||
    lower.includes("g pro") ||
    lower.includes("superlight") ||
    (info.capabilities.onboardProfiles && !info.capabilities.thumbWheel)
  ) {
    return "g304";
  }
  return "generic";
}

export function mxMaster4Buttons(): MouseButtonDescriptor[] {
  return [
    {
      cid: 0x00c3,
      label: "Передняя боковая (Жесты)",
      shortLabel: "Жесты",
      hint: "Боковая кнопка ближе всего к переду мыши — поддерживает 4-сторонние жесты и клик.",
      defaultLabel: "Жесты",
      supportsGesture: true,
    },
    {
      cid: 0x0053,
      label: "Средняя боковая",
      shortLabel: "Назад",
      hint: "Верхняя из пары боковых кнопок — удобно для навигации назад или переключения вкладок.",
      defaultLabel: "Назад",
      supportsGesture: true,
    },
    {
      cid: 0x0056,
      label: "Нижняя боковая",
      shortLabel: "Вперёд",
      hint: "Нижняя из пары боковых кнопок — навигация вперёд или переключение вкладок.",
      defaultLabel: "Вперёд",
      supportsGesture: true,
    },
    {
      cid: 0x01a0,
      label: "Вибро-кнопка (под пальцем)",
      shortLabel: "Вибро-кнопка",
      hint: "Тактильная панель под большим пальцем MX Master 4S (Actions Ring) — можно повесить любое действие или хоткей.",
      defaultLabel: "Actions Ring",
      isHapticPad: true,
      supportsGesture: true,
    },
    {
      cid: 0x00c4,
      label: "Верхняя кнопка у скролла",
      shortLabel: "У скролла",
      hint: "Кнопка за колесом прокрутки — по умолчанию Старт / пауза медиа.",
      defaultLabel: "Режим колеса",
      supportsGesture: true,
    },
    {
      cid: 0x0052,
      label: "Средняя кнопка (колесо)",
      shortLabel: "Средняя",
      hint: "Нажатие на основное колесо прокрутки.",
      defaultLabel: "Средняя кнопка",
      supportsGesture: true,
    },
  ];
}

export function g304Buttons(info: PeripheralInfo): MouseButtonDescriptor[] {
  const controls = info.capabilities.buttons?.controls ?? [];
  const hasReprog = controls.some((c) => c.cid === 0x0053 || c.cid === 0x0056 || c.cid === 0x00fd);
  const backCid = hasReprog ? 0x0053 : 0x0104;
  const fwdCid = hasReprog ? 0x0056 : 0x0105;
  const dpiCid = hasReprog ? (controls.find((c) => c.cid === 0x00fd || c.cid === 0x00c4)?.cid ?? 0x00fd) : 0x0106;
  const midCid = hasReprog ? 0x0052 : 0x0103;
  const supportsGesture = !!info.capabilities.buttons?.supportsGestures;

  return [
    {
      cid: dpiCid,
      label: "Верхняя кнопка (DPI)",
      shortLabel: "DPI / Медиа",
      hint: "Кнопка за колесом прокрутки — по умолчанию Старт / пауза медиа (или переключение DPI).",
      defaultLabel: "Смена DPI",
      supportsGesture,
    },
    {
      cid: fwdCid,
      label: "Боковая Вперёд",
      shortLabel: "Вперёд",
      hint: "Передняя боковая кнопка под большим пальцем.",
      defaultLabel: "Вперёд",
      supportsGesture,
    },
    {
      cid: backCid,
      label: "Боковая Назад",
      shortLabel: "Назад",
      hint: "Задняя боковая кнопка под большим пальцем.",
      defaultLabel: "Назад",
      supportsGesture,
    },
    {
      cid: midCid,
      label: "Средняя кнопка (колесо)",
      shortLabel: "Средняя",
      hint: "Нажатие на колесо прокрутки.",
      defaultLabel: "Средняя кнопка",
      supportsGesture,
    },
  ];
}

const KNOWN_CID_LABELS: Record<number, { label: string; shortLabel: string; defaultLabel: string }> = {
  0x0052: { label: "Средняя кнопка", shortLabel: "Средняя", defaultLabel: "Средняя кнопка" },
  0x0053: { label: "Боковая Назад", shortLabel: "Назад", defaultLabel: "Назад" },
  0x0056: { label: "Боковая Вперёд", shortLabel: "Вперёд", defaultLabel: "Вперёд" },
  0x00c3: { label: "Кнопка жестов", shortLabel: "Жесты", defaultLabel: "Жесты" },
  0x00c4: { label: "Верхняя кнопка у скролла", shortLabel: "У скролла", defaultLabel: "Режим колеса" },
  0x00fd: { label: "Верхняя кнопка (DPI)", shortLabel: "DPI", defaultLabel: "Смена DPI" },
  0x01a0: { label: "Вибро-кнопка", shortLabel: "Вибро-кнопка", defaultLabel: "Actions Ring" },
  0x0103: { label: "Средняя кнопка", shortLabel: "Средняя", defaultLabel: "Средняя кнопка" },
  0x0104: { label: "Боковая Назад", shortLabel: "Назад", defaultLabel: "Назад" },
  0x0105: { label: "Боковая Вперёд", shortLabel: "Вперёд", defaultLabel: "Вперёд" },
  0x0106: { label: "Верхняя кнопка (DPI)", shortLabel: "DPI", defaultLabel: "Смена DPI" },
};

export function buttonsForMouse(info: PeripheralInfo): MouseButtonDescriptor[] {
  const visual = detectMouseVisual(info);
  const base =
    visual === "mx-master-4"
      ? mxMaster4Buttons()
      : visual === "g304"
        ? g304Buttons(info)
        : [];

  const knownCids = new Set(base.map((b) => b.cid));
  const extra: MouseButtonDescriptor[] = [];
  for (const ctrl of info.capabilities.buttons?.controls ?? []) {
    if (!ctrl.divertable) continue;
    // Не даём случайно сломать ЛКМ / ПКМ.
    if (ctrl.cid === 0x0050 || ctrl.cid === 0x0051 || ctrl.cid === 0x0101 || ctrl.cid === 0x0102) continue;
    if (knownCids.has(ctrl.cid)) continue;
    knownCids.add(ctrl.cid);
    const meta = KNOWN_CID_LABELS[ctrl.cid];
    extra.push({
      cid: ctrl.cid,
      label: meta?.label ?? `Кнопка 0x${ctrl.cid.toString(16).toUpperCase().padStart(4, "0")}`,
      shortLabel: meta?.shortLabel ?? `0x${ctrl.cid.toString(16).toUpperCase()}`,
      hint: "Дополнительная переназначаемая кнопка мыши.",
      defaultLabel: meta?.defaultLabel ?? "Штатно",
      supportsGesture: ctrl.rawXy,
    });
  }
  return [...base, ...extra];
}

/** Дефолтный профиль, соответствующий настройкам Logi Options+ со скриншотов и пожеланиям для каждой мыши. */
export function defaultProfileForMouse(info: PeripheralInfo): MouseProfile {
  const visual = detectMouseVisual(info);
  if (visual === "mx-master-4") {
    return {
      id: "default",
      name: "Как в Options+",
      dpi: { activeDpi: 800, stages: [400, 800, 1200, 1600, 3200] },
      smartShift: { enabled: true, mode: "ratchet", threshold: 83, torque: 75 },
      hiResWheel: { hires: true, invert: false },
      haptics: { enabled: true, level: 45, powerSave: true, onGesture: true, gestureWaveform: 4 },
      thumbWheel: { kind: "volume", stepUnits: 15, invert: false },
      buttons: [
        { cid: 0x00c3, normal: defaultGestureSpec() },
        { cid: 0x00c4, normal: { kind: "media", command: "playPause" } },
        { cid: 0x0053, normal: { kind: "default" } },
        { cid: 0x0056, normal: { kind: "default" } },
        { cid: 0x01a0, normal: { kind: "default" }, haptic: true },
        { cid: 0x0052, normal: { kind: "default" } },
      ],
    };
  }
  if (visual === "g304") {
    const btns = g304Buttons(info);
    const dpiCid = btns[0].cid;
    const fwdCid = btns[1].cid;
    const backCid = btns[2].cid;
    const midCid = btns[3].cid;
    return {
      id: "default",
      name: "Игровой профиль",
      dpi: { activeDpi: info.capabilities.dpi?.currentDpi ?? 800, stages: [400, 800, 1600, 3200] },
      reportRate: info.capabilities.reportRate?.includes(1000)
        ? 1000
        : (info.capabilities.reportRate?.[info.capabilities.reportRate.length - 1] ?? null),
      buttons: [
        { cid: dpiCid, normal: { kind: "media", command: "playPause" } },
        { cid: fwdCid, normal: { kind: "default" } },
        { cid: backCid, normal: { kind: "default" } },
        { cid: midCid, normal: { kind: "default" } },
      ],
    };
  }
  return {
    id: "default",
    name: "По умолчанию",
    dpi: info.capabilities.dpi ? { activeDpi: info.capabilities.dpi.currentDpi ?? 800, stages: [800, 1200, 1600] } : null,
    buttons: [],
  };
}

export function findButtonBinding(profile: MouseProfile | undefined, cid: number): ButtonBinding | undefined {
  return profile?.buttons.find((b) => b.cid === cid);
}

export function upsertButtonBinding(
  buttons: ButtonBinding[],
  cid: number,
  next: ActionSpec,
  haptic?: boolean | null,
): ButtonBinding[] {
  const existing = buttons.find((b) => b.cid === cid);
  const rest = buttons.filter((b) => b.cid !== cid);
  const resolvedHaptic = haptic !== undefined ? haptic : (existing?.haptic ?? null);
  return [...rest, { cid, normal: next, gshift: existing?.gshift ?? null, haptic: resolvedHaptic }];
}

/** Скорость бокового колеса (10..100%, дефолт 50%) ↔ stepUnits (24..6, дефолт 15). */
export function thumbWheelSpeedToStepUnits(speedPct: number): number {
  const clamped = Math.max(0, Math.min(100, Math.round(speedPct)));
  return Math.max(6, Math.min(24, Math.round(24 - (clamped / 100) * 18)));
}

export function stepUnitsToThumbWheelSpeed(stepUnits: number): number {
  const clamped = Math.max(6, Math.min(24, stepUnits));
  return Math.max(10, Math.min(100, Math.round(((24 - clamped) / 18) * 100)));
}

export function thumbWheelShortLabel(mode: ThumbWheelMode | null | undefined): string {
  switch (mode?.kind) {
    case "volume":
      return "Громкость";
    case "tabs":
      return "Вкладки";
    case "horizontalScroll":
      return "Гор. скролл";
    case "custom":
      return "Своё";
    default:
      return "Как есть";
  }
}

export function gestureDistanceMm(threshold: number, dpi: number): string {
  const safeDpi = Math.max(200, dpi || 800);
  const mm = (threshold / safeDpi) * 25.4;
  return `${mm.toFixed(1)} мм`;
}
