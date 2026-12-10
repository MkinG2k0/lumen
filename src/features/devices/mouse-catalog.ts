import { formatHotkey } from "@shared/lib/hotkeys";
import type {
  ActionSpec,
  ButtonBinding,
  HapticAlertsConfig,
  HapticEdgesConfig,
  HapticsConfig,
  MouseProfile,
  PeripheralInfo,
  RadialSlot,
  ThumbWheelMode,
} from "@shared/model/peripherals";

export type MouseVisualKind = "mx-master-4" | "g304" | "generic";

export type GestureSpec = Extract<ActionSpec, { kind: "gesture" }>;
export type RadialMenuSpec = Extract<ActionSpec, { kind: "radialMenu" }>;

export const HAPTIC_WAVEFORMS = [
  { id: 0, name: "Sharp State Change" },
  { id: 1, name: "Damp State Change" },
  { id: 2, name: "Sharp Collision" },
  { id: 3, name: "Damp Collision" },
  { id: 4, name: "Subtle Collision" },
  { id: 5, name: "Happy Alert" },
  { id: 6, name: "Angry Alert" },
  { id: 7, name: "Completed" },
  { id: 8, name: "Square" },
  { id: 9, name: "Wave" },
  { id: 10, name: "Firework" },
  { id: 11, name: "Mad" },
  { id: 12, name: "Knock" },
  { id: 13, name: "Jingle" },
  { id: 14, name: "Ringing" },
] as const;

export const DEFAULT_ALERTS_CONFIG: HapticAlertsConfig = {
  onUpsBattery: false,
  upsWaveform: 12,
  onLowMouseBattery: false,
  lowMouseBatteryPercent: 15,
  lowBatteryWaveform: 6,
};

export const DEFAULT_EDGES_CONFIG: HapticEdgesConfig = {
  volumeBounds: false,
  volumeBoundsWaveform: 2,
  screenZonesBounds: false,
  screenZonesWaveform: 3,
};

export function normalizeHapticsConfig(h?: HapticsConfig | null): HapticsConfig {
  return {
    enabled: h?.enabled ?? true,
    level: h?.level ?? 45,
    powerSave: h?.powerSave ?? true,
    onGesture: h?.onGesture ?? true,
    gestureWaveform: h?.gestureWaveform ?? 4,
    alerts: { ...DEFAULT_ALERTS_CONFIG, ...(h?.alerts ?? {}) },
    edges: { ...DEFAULT_EDGES_CONFIG, ...(h?.edges ?? {}) },
  };
}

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
export const DEFAULT_RADIAL_DEADZONE = 90;
export const MIN_RADIAL_DEADZONE = 30;
export const MAX_RADIAL_DEADZONE = 220;
export const DEFAULT_RADIAL_RADIUS = 140;
export const MIN_RADIAL_RADIUS = 100;
export const MAX_RADIAL_RADIUS = 220;

const hk = (keys: string): ActionSpec => ({ kind: "hotkey", keys });

const DEFAULT_RADIAL_PRESET_SLOTS: RadialSlot[] = [
  { label: "OCR", action: { kind: "lumen", action: "translate.copy" } },
  { label: "Перевод", action: { kind: "lumen", action: "translate.overlay" } },
  { label: "AI чат", action: { kind: "lumen", action: "chat.open" } },
  { label: "Буфер", action: { kind: "lumen", action: "clipboard.open" } },
  { label: "Пуск", action: { kind: "lumen", action: "startMenu.toggle" } },
  { label: "Скрин", action: { kind: "lumen", action: "capture.region" } },
  { label: "Зона ←", action: { kind: "lumen", action: "zones.prev" } },
  { label: "Зона →", action: { kind: "lumen", action: "zones.next" } },
];

export function defaultRadialMenuSpec(count: 4 | 6 | 8 = 6): RadialMenuSpec {
  return {
    kind: "radialMenu",
    slots: DEFAULT_RADIAL_PRESET_SLOTS.slice(0, count).map((s) => ({ ...s })),
    centerAction: { kind: "none" },
    deadzone: DEFAULT_RADIAL_DEADZONE,
    radius: DEFAULT_RADIAL_RADIUS,
    haptic: true,
    sectorWaveform: 0,
  };
}

export function resizeRadialSlots(current: RadialSlot[], count: 4 | 6 | 8): RadialSlot[] {
  const out: RadialSlot[] = [];
  for (let i = 0; i < count; i++) {
    if (i < current.length) {
      out.push(current[i]);
    } else {
      const fallback = DEFAULT_RADIAL_PRESET_SLOTS[i] ?? { label: "", action: { kind: "none" } };
      out.push({ label: fallback.label, action: fallback.action });
    }
  }
  return out;
}

export function radialDirectionLabels(count: number): string[] {
  if (count === 4) {
    return ["↑ Верх", "→ Право", "↓ Низ", "← Лево"];
  }
  if (count === 6) {
    return ["↑ Верх", "↗ Право-верх", "↘ Право-низ", "↓ Низ", "↙ Лево-низ", "↖ Лево-верх"];
  }
  if (count === 8) {
    return [
      "↑ Верх",
      "↗ Право-верх",
      "→ Право",
      "↘ Право-низ",
      "↓ Низ",
      "↙ Лево-низ",
      "← Лево",
      "↖ Лево-верх",
    ];
  }
  return Array.from({ length: count }, (_, i) => `Сектор ${i + 1}`);
}

export function radialSectorForVector(
  accX: number,
  accY: number,
  deadzone: number,
  slotCount: number,
): number | null {
  if (slotCount <= 0) return null;
  if (Math.hypot(accX, accY) < deadzone) return null;
  const tau = Math.PI * 2;
  const theta = ((Math.atan2(accX, -accY) % tau) + tau) % tau;
  const step = tau / slotCount;
  return Math.floor((theta + step * 0.5) / step) % slotCount;
}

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
  { id: "lumen:startMenu.toggle", label: "Lumen: Старт-меню", shortLabel: "Пуск", group: "Lumen", build: () => ({ kind: "lumen", action: "startMenu.toggle" }) },
  { id: "lumen:clipboard.open", label: "Lumen: буфер обмена", shortLabel: "Буфер", group: "Lumen", build: () => ({ kind: "lumen", action: "clipboard.open" }) },
  { id: "lumen:audio.open", label: "Lumen: аудио", shortLabel: "Аудио", group: "Lumen", build: () => ({ kind: "lumen", action: "audio.open" }) },
  { id: "lumen:capture.region", label: "Lumen: скриншот области", shortLabel: "Скриншот", group: "Lumen", build: () => ({ kind: "lumen", action: "capture.region" }) },
  { id: "lumen:translate.overlay", label: "Lumen: перевод экрана", shortLabel: "Перевод", group: "Lumen", build: () => ({ kind: "lumen", action: "translate.overlay" }) },
  { id: "lumen:translate.copy", label: "Lumen: OCR (копия текста)", shortLabel: "OCR", group: "Lumen", build: () => ({ kind: "lumen", action: "translate.copy" }) },
  { id: "lumen:chat.open", label: "Lumen: AI чат", shortLabel: "AI чат", group: "Lumen", build: () => ({ kind: "lumen", action: "chat.open" }) },
  { id: "lumen:zones.prev", label: "Lumen: зона влево", shortLabel: "Зона ←", group: "Lumen", build: () => ({ kind: "lumen", action: "zones.prev" }) },
  { id: "lumen:zones.next", label: "Lumen: зона вправо", shortLabel: "Зона →", group: "Lumen", build: () => ({ kind: "lumen", action: "zones.next" }) },

  { id: "switchHost:0", label: "Switch Host: ПК 1", shortLabel: "ПК 1", group: "Switch Host", build: () => ({ kind: "switchHost", host: 0 }) },
  { id: "switchHost:1", label: "Switch Host: ПК 2", shortLabel: "ПК 2", group: "Switch Host", build: () => ({ kind: "switchHost", host: 1 }) },
  { id: "switchHost:2", label: "Switch Host: ПК 3", shortLabel: "ПК 3", group: "Switch Host", build: () => ({ kind: "switchHost", host: 2 }) },

  { id: "dpiCycle", label: "Смена DPI по кругу", shortLabel: "Смена DPI", group: "DPI", build: () => ({ kind: "dpiCycle" }) },
  { id: "dpiUp", label: "DPI выше", shortLabel: "DPI +", group: "DPI", build: () => ({ kind: "dpiUp" }) },
  { id: "dpiDown", label: "DPI ниже", shortLabel: "DPI −", group: "DPI", build: () => ({ kind: "dpiDown" }) },
];

const OPTION_BY_ID = new Map(ACTION_OPTIONS.map((o) => [o.id, o]));

export function actionToOptionId(spec: ActionSpec | null | undefined): string {
  if (!spec || typeof spec !== "object" || !spec.kind) return "default";
  switch (spec.kind) {
    case "default":
      return "default";
    case "none":
      return "none";
    case "gesture":
      return "gesture";
    case "radialMenu":
      return "radialMenu";
    case "switchHost":
      return `switchHost:${spec.host}`;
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
  if (id === "radialMenu") {
    return prev?.kind === "radialMenu" ? prev : defaultRadialMenuSpec();
  }
  if (id === "hotkey:custom") {
    return prev?.kind === "hotkey" ? prev : { kind: "hotkey", keys: "" };
  }
  return OPTION_BY_ID.get(id)?.build() ?? { kind: "default" };
}

export function actionShortLabel(spec: ActionSpec | undefined, defaultLabel = "Штатно"): string {
  if (!spec || spec.kind === "default") return defaultLabel;
  if (spec.kind === "gesture") return "Жесты";
  if (spec.kind === "radialMenu") return "Actions Ring";
  if (spec.kind === "switchHost") return `ПК ${spec.host + 1}`;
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
      cid: 0x0056,
      label: "Средняя боковая",
      shortLabel: "Вперёд",
      hint: "Верхняя из пары боковых кнопок — навигация вперёд или переключение вкладок.",
      defaultLabel: "Вперёд",
      supportsGesture: true,
    },
    {
      cid: 0x0053,
      label: "Нижняя боковая",
      shortLabel: "Назад",
      hint: "Нижняя из пары боковых кнопок — навигация назад или переключение вкладок.",
      defaultLabel: "Назад",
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
  const fwdCid = hasReprog ? 0x0056 : 0x0104;
  const backCid = hasReprog ? 0x0053 : 0x0105;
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

export function profileHasHostOnlyActions(profile: MouseProfile): boolean {
  return (profile.buttons ?? []).some(
    (b) =>
      b?.normal?.kind === "lumen" ||
      b?.normal?.kind === "gesture" ||
      b?.normal?.kind === "radialMenu" ||
      b?.normal?.kind === "switchHost" ||
      b?.gshift?.kind === "lumen" ||
      b?.gshift?.kind === "gesture" ||
      b?.gshift?.kind === "radialMenu" ||
      b?.gshift?.kind === "switchHost",
  );
}

const KNOWN_CID_LABELS: Record<number, { label: string; shortLabel: string; defaultLabel: string }> = {
  0x0052: { label: "Средняя кнопка", shortLabel: "Средняя", defaultLabel: "Средняя кнопка" },
  0x0053: { label: "Боковая Назад", shortLabel: "Назад", defaultLabel: "Назад" },
  0x0056: { label: "Боковая Вперёд", shortLabel: "Вперёд", defaultLabel: "Вперёд" },
  0x00c3: { label: "Кнопка жестов", shortLabel: "Жесты", defaultLabel: "Жесты" },
  0x00c4: { label: "Верхняя кнопка у скролла", shortLabel: "У скролла", defaultLabel: "Режим колеса" },
  0x00d7: { label: "Easy-Switch (переключение ПК)", shortLabel: "Easy-Switch", defaultLabel: "Easy-Switch" },
  0x00fd: { label: "Верхняя кнопка (DPI)", shortLabel: "DPI", defaultLabel: "Смена DPI" },
  0x01a0: { label: "Вибро-кнопка", shortLabel: "Вибро-кнопка", defaultLabel: "Actions Ring" },
  0x0103: { label: "Средняя кнопка", shortLabel: "Средняя", defaultLabel: "Средняя кнопка" },
  0x0104: { label: "Боковая Вперёд", shortLabel: "Вперёд", defaultLabel: "Вперёд" },
  0x0105: { label: "Боковая Назад", shortLabel: "Назад", defaultLabel: "Назад" },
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
      forceThreshold: info.capabilities.forceSensing?.changeable
        ? (info.capabilities.forceSensing.currentForce || info.capabilities.forceSensing.minForce)
        : null,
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

export function stepUnitsToThumbWheelSpeed(stepUnits: number | undefined | null): number {
  const safe = typeof stepUnits === "number" && Number.isFinite(stepUnits) ? stepUnits : 15;
  const clamped = Math.max(6, Math.min(24, safe));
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

export type ForceSensingCap = NonNullable<PeripheralInfo["capabilities"]["forceSensing"]>;

export function forceThresholdPreset(
  value: number | null | undefined,
  cap: ForceSensingCap,
): "light" | "medium" | "heavy" {
  const lo = Math.min(cap.minForce, cap.maxForce);
  const hi = Math.max(cap.minForce, cap.maxForce);
  const def = Math.max(lo, Math.min(hi, cap.defaultForce || Math.round((lo + hi) / 2)));
  const cur = value ?? cap.currentForce ?? lo;
  if (cur <= Math.round(lo + (def - lo) * 0.45)) return "light";
  if (cur <= Math.round(def + (hi - def) * 0.45)) return "medium";
  return "heavy";
}

export function forceThresholdLabel(value: number | null | undefined, cap: ForceSensingCap): string {
  switch (forceThresholdPreset(value, cap)) {
    case "light":
      return "Лёгкий";
    case "medium":
      return "Средний";
    case "heavy":
      return "Тяжёлый";
  }
}
