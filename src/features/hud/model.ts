import { formatCompactNumber, formatSensorValue } from "@features/sensors/model";
import type {
  HudConfig,
  HudFpsOptions,
  HudGraphOptions,
  HudHardwareCategory,
  HudHardwareOptions,
  HudScene,
  HudSensorItem,
  HudStyle,
  HudSystemOptions,
  HudWidget,
  HudWidgetKind,
  HwMonSnapshot,
  HwNode,
  HwSensor,
} from "@shared/model/types";

export const HUD_GRID_STEP = 8;

export const AUTO_ROLE_OPTIONS: { id: string; label: string; category: HudHardwareCategory }[] = [
  { id: "cpu_temp", label: "CPU · Температура", category: "cpu" },
  { id: "cpu_load", label: "CPU · Загрузка %", category: "cpu" },
  { id: "cpu_clock", label: "CPU · Частота MHz", category: "cpu" },
  { id: "cpu_power", label: "CPU · Мощность W", category: "cpu" },
  { id: "cpu_fan", label: "CPU · Вентилятор RPM", category: "cpu" },
  { id: "gpu_temp", label: "GPU · Температура", category: "gpu" },
  { id: "gpu_hotspot", label: "GPU · Hot Spot", category: "gpu" },
  { id: "gpu_load", label: "GPU · Загрузка %", category: "gpu" },
  { id: "gpu_clock", label: "GPU · Частота MHz", category: "gpu" },
  { id: "gpu_power", label: "GPU · Мощность W", category: "gpu" },
  { id: "gpu_fan", label: "GPU · Вентилятор RPM", category: "gpu" },
  { id: "ram_used", label: "RAM · Занято GB", category: "ram" },
  { id: "ram_load", label: "RAM · Загрузка %", category: "ram" },
  { id: "vram_used", label: "VRAM · Занято", category: "gpu" },
  { id: "board_temp", label: "Плата · Температура", category: "board" },
];

export function defaultHudStyle(): HudStyle {
  return {
    scale: 1,
    fontSize: 12,
    bgOpacity: 0.72,
    bgColor: "#0b0b0e",
    borderRadius: 10,
    padding: 10,
    borderOpacity: 0.14,
    textShadow: true,
    accentFps: "#4ade80",
    accentCpu: "#60a5fa",
    accentGpu: "#c084fc",
    accentRam: "#fbbf24",
    accentSys: "#94a3b8",
    thresholds: {
      tempWarn: 75,
      tempCrit: 88,
      loadWarn: 95,
      frametimeSpikeMs: 25,
    },
  };
}

function makeAutoSensor(id: string, autoRole: string, label = ""): HudSensorItem {
  return {
    id,
    sensorId: "",
    autoRole,
    label,
    showUnit: true,
  };
}

export function createBuiltinScenes(): HudScene[] {
  const base = defaultHudStyle();

  const compact: HudScene = {
    id: "preset-compact",
    name: "Компактная строка",
    preset: "compact",
    style: {
      ...base,
      fontSize: 12,
      bgOpacity: 0.72,
      borderRadius: 8,
      padding: 8,
    },
    widgets: [
      {
        id: "w-compact-fps",
        kind: "fps",
        title: "FPS",
        x: 0,
        y: 0,
        w: 224,
        h: 36,
        fps: {
          showFps: true,
          showAvg: false,
          showMin: false,
          showMax: false,
          showLow1: true,
          showLow01: false,
          showFrametime: true,
          showApi: false,
          showProcess: false,
          graphMode: "none",
          compactRow: true,
        },
      },
      {
        id: "w-compact-cpu",
        kind: "hardware",
        title: "CPU",
        x: 232,
        y: 0,
        w: 152,
        h: 36,
        hardware: {
          category: "cpu",
          layout: "row",
          items: [
            makeAutoSensor("s-cpu-t", "cpu_temp"),
            makeAutoSensor("s-cpu-l", "cpu_load"),
          ],
        },
      },
      {
        id: "w-compact-gpu",
        kind: "hardware",
        title: "GPU",
        x: 392,
        y: 0,
        w: 152,
        h: 36,
        hardware: {
          category: "gpu",
          layout: "row",
          items: [
            makeAutoSensor("s-gpu-t", "gpu_temp"),
            makeAutoSensor("s-gpu-l", "gpu_load"),
          ],
        },
      },
      {
        id: "w-compact-ram",
        kind: "hardware",
        title: "RAM",
        x: 552,
        y: 0,
        w: 112,
        h: 36,
        hardware: {
          category: "ram",
          layout: "row",
          items: [makeAutoSensor("s-ram-u", "ram_used")],
        },
      },
    ],
  };

  const classic: HudScene = {
    id: "preset-classic",
    name: "Классический FPS Monitor",
    preset: "classic",
    style: { ...base },
    widgets: [
      {
        id: "w-classic-fps",
        kind: "fps",
        title: "FPS",
        x: 0,
        y: 0,
        w: 256,
        h: 104,
        fps: {
          showFps: true,
          showAvg: true,
          showMin: false,
          showMax: false,
          showLow1: true,
          showLow01: false,
          showFrametime: true,
          showApi: true,
          showProcess: true,
          graphMode: "line",
          compactRow: false,
        },
      },
      {
        id: "w-classic-cpu",
        kind: "hardware",
        title: "CPU",
        x: 0,
        y: 112,
        w: 256,
        h: 48,
        hardware: {
          category: "cpu",
          layout: "row",
          items: [
            makeAutoSensor("c-cpu-t", "cpu_temp"),
            makeAutoSensor("c-cpu-l", "cpu_load"),
            makeAutoSensor("c-cpu-p", "cpu_power"),
          ],
        },
      },
      {
        id: "w-classic-gpu",
        kind: "hardware",
        title: "GPU",
        x: 0,
        y: 168,
        w: 256,
        h: 48,
        hardware: {
          category: "gpu",
          layout: "row",
          items: [
            makeAutoSensor("c-gpu-t", "gpu_temp"),
            makeAutoSensor("c-gpu-l", "gpu_load"),
            makeAutoSensor("c-gpu-p", "gpu_power"),
          ],
        },
      },
      {
        id: "w-classic-mem",
        kind: "hardware",
        title: "RAM / VRAM",
        x: 0,
        y: 224,
        w: 256,
        h: 48,
        hardware: {
          category: "ram",
          layout: "row",
          items: [
            makeAutoSensor("c-ram-u", "ram_used", "RAM"),
            makeAutoSensor("c-vram-u", "vram_used", "VRAM"),
          ],
        },
      },
    ],
  };

  const full: HudScene = {
    id: "preset-full",
    name: "Полный разбор",
    preset: "full",
    style: {
      ...base,
      fontSize: 11.5,
      bgOpacity: 0.78,
    },
    widgets: [
      {
        id: "w-full-fps",
        kind: "fps",
        title: "Производительность",
        x: 0,
        y: 0,
        w: 312,
        h: 136,
        fps: {
          showFps: true,
          showAvg: true,
          showMin: true,
          showMax: true,
          showLow1: true,
          showLow01: true,
          showFrametime: true,
          showApi: true,
          showProcess: true,
          graphMode: "bars",
          compactRow: false,
        },
      },
      {
        id: "w-full-cpu",
        kind: "hardware",
        title: "CPU",
        x: 0,
        y: 144,
        w: 312,
        h: 56,
        hardware: {
          category: "cpu",
          layout: "grid",
          items: [
            makeAutoSensor("f-cpu-t", "cpu_temp"),
            makeAutoSensor("f-cpu-l", "cpu_load"),
            makeAutoSensor("f-cpu-c", "cpu_clock"),
            makeAutoSensor("f-cpu-p", "cpu_power"),
            makeAutoSensor("f-cpu-fan", "cpu_fan"),
          ],
        },
      },
      {
        id: "w-full-gpu",
        kind: "hardware",
        title: "GPU",
        x: 0,
        y: 208,
        w: 312,
        h: 56,
        hardware: {
          category: "gpu",
          layout: "grid",
          items: [
            makeAutoSensor("f-gpu-t", "gpu_temp"),
            makeAutoSensor("f-gpu-l", "gpu_load"),
            makeAutoSensor("f-gpu-c", "gpu_clock"),
            makeAutoSensor("f-gpu-p", "gpu_power"),
            makeAutoSensor("f-gpu-fan", "gpu_fan"),
          ],
        },
      },
      {
        id: "w-full-ram",
        kind: "hardware",
        title: "Память",
        x: 0,
        y: 272,
        w: 312,
        h: 48,
        hardware: {
          category: "ram",
          layout: "row",
          items: [
            makeAutoSensor("f-ram-u", "ram_used", "RAM"),
            makeAutoSensor("f-ram-l", "ram_load"),
            makeAutoSensor("f-vram-u", "vram_used", "VRAM"),
          ],
        },
      },
      {
        id: "w-full-sys",
        kind: "system",
        title: "Сессия",
        x: 0,
        y: 328,
        w: 312,
        h: 36,
        system: {
          showClock: true,
          showSessionTimer: true,
          showProcess: true,
          showApi: true,
        },
      },
    ],
  };

  return [compact, classic, full];
}

export function createDefaultHudConfig(): HudConfig {
  const scenes = createBuiltinScenes();
  return {
    version: 1,
    visible: false,
    editMode: false,
    activeSceneId: scenes[0]!.id,
    monitor: "primary",
    anchor: "top-left",
    offsetX: 16,
    offsetY: 16,
    targetMode: "auto",
    pinnedProcess: null,
    ignoredProcesses: [],
    scenes,
  };
}

export function normalizeLpcSensorId(rawId: string): string {
  if (!rawId.toLowerCase().startsWith("/lpc/")) return rawId;
  const parts = rawId.split("/").filter((p) => p.length > 0);
  if (parts.length >= 3 && parts[0]?.toLowerCase() === "lpc" && parts[2] === "0") {
    return "/" + parts.filter((_, idx) => idx !== 2).join("/");
  }
  return rawId;
}

export function resolveAutoRoleSensor(
  role: string,
  hardware: HwNode[],
): HwSensor | null {
  const cpuNodes = hardware.filter((n) => n.hardwareType === "Cpu");
  const gpuNodes = hardware.filter((n) => n.hardwareType.startsWith("Gpu"));
  const memNodes = hardware.filter((n) => n.hardwareType === "Memory");
  const boardNodes = hardware.filter(
    (n) => n.hardwareType === "SuperIO" || n.hardwareType === "Motherboard",
  );

  const cpuSensors = cpuNodes.flatMap((n) => n.sensors);
  const gpuSensors = gpuNodes.flatMap((n) => n.sensors);
  const memSensors = memNodes.flatMap((n) => n.sensors);
  const boardSensors = boardNodes.flatMap((n) => n.sensors);

  switch (role) {
    case "cpu_temp": {
      const temps = cpuSensors.filter((s) => s.sensorType === "Temperature");
      return (
        temps.find((s) => s.name.toLowerCase().includes("package")) ??
        temps.find((s) => s.name.toLowerCase().includes("tctl")) ??
        temps.find((s) => s.name.toLowerCase().includes("core max")) ??
        temps.find((s) => s.name.toLowerCase().includes("core average")) ??
        temps[0] ??
        null
      );
    }
    case "cpu_load":
      return (
        cpuSensors.find(
          (s) => s.sensorType === "Load" && s.name.toLowerCase() === "cpu total",
        ) ??
        cpuSensors.find((s) => s.sensorType === "Load") ??
        null
      );
    case "cpu_clock": {
      const clocks = cpuSensors.filter((s) => s.sensorType === "Clock");
      return (
        clocks.find((s) => s.name.toLowerCase().includes("core #1")) ??
        clocks.find((s) => !s.name.toLowerCase().includes("bus")) ??
        clocks[0] ??
        null
      );
    }
    case "cpu_power":
      return (
        cpuSensors.find(
          (s) => s.sensorType === "Power" && s.name.toLowerCase().includes("package"),
        ) ??
        cpuSensors.find((s) => s.sensorType === "Power") ??
        null
      );
    case "cpu_fan": {
      const fans = boardSensors.filter((s) => s.sensorType === "Fan");
      return (
        fans.find((s) => s.name.toLowerCase().includes("cpu")) ??
        fans.find((s) => (s.value ?? 0) > 0) ??
        fans[0] ??
        null
      );
    }
    case "gpu_temp":
      return (
        gpuSensors.find(
          (s) => s.sensorType === "Temperature" && s.name.toLowerCase().includes("gpu core"),
        ) ??
        gpuSensors.find((s) => s.sensorType === "Temperature") ??
        null
      );
    case "gpu_hotspot":
      return (
        gpuSensors.find(
          (s) => s.sensorType === "Temperature" && s.name.toLowerCase().includes("hot spot"),
        ) ?? null
      );
    case "gpu_load":
      return (
        gpuSensors.find(
          (s) => s.sensorType === "Load" && s.name.toLowerCase() === "gpu core",
        ) ??
        gpuSensors.find((s) => s.sensorType === "Load") ??
        null
      );
    case "gpu_clock":
      return (
        gpuSensors.find(
          (s) => s.sensorType === "Clock" && s.name.toLowerCase().includes("gpu core"),
        ) ??
        gpuSensors.find((s) => s.sensorType === "Clock") ??
        null
      );
    case "gpu_power":
      return (
        gpuSensors.find(
          (s) =>
            s.sensorType === "Power" &&
            (s.name.toLowerCase().includes("package") ||
              s.name.toLowerCase().includes("total") ||
              s.name.toLowerCase().includes("board")),
        ) ??
        gpuSensors.find((s) => s.sensorType === "Power") ??
        null
      );
    case "gpu_fan":
      return gpuSensors.find((s) => s.sensorType === "Fan") ?? null;
    case "ram_used":
      return (
        memSensors.find(
          (s) => s.sensorType === "Data" && s.name.toLowerCase().includes("used"),
        ) ??
        memSensors.find((s) => s.sensorType === "Data") ??
        null
      );
    case "ram_load":
      return (
        memSensors.find(
          (s) => s.sensorType === "Load" && s.name.toLowerCase() === "memory",
        ) ??
        memSensors.find((s) => s.sensorType === "Load") ??
        null
      );
    case "vram_used":
      return (
        gpuSensors.find(
          (s) =>
            (s.sensorType === "SmallData" || s.sensorType === "Data") &&
            s.name.toLowerCase().includes("memory used"),
        ) ??
        gpuSensors.find(
          (s) => s.sensorType === "SmallData" && s.name.toLowerCase().includes("used"),
        ) ??
        null
      );
    case "board_temp":
      return (
        boardSensors.find(
          (s) =>
            s.sensorType === "Temperature" &&
            (s.name.toLowerCase().includes("system") ||
              s.name.toLowerCase().includes("motherboard") ||
              s.name.toLowerCase().includes("vrm")),
        ) ??
        boardSensors.find((s) => s.sensorType === "Temperature") ??
        null
      );
    default:
      return null;
  }
}

export function resolveHudSensor(
  item: { sensorId?: string; autoRole?: string },
  snapshot: HwMonSnapshot,
): HwSensor | null {
  const rawId = item.sensorId?.trim();
  if (rawId) {
    const lower = rawId.toLowerCase();
    const norm = normalizeLpcSensorId(rawId).toLowerCase();
    for (const hw of snapshot.hardware) {
      for (const s of hw.sensors) {
        if (
          s.id.toLowerCase() === lower ||
          normalizeLpcSensorId(s.id).toLowerCase() === norm ||
          (s.controlId &&
            (s.controlId.toLowerCase() === lower ||
              normalizeLpcSensorId(s.controlId).toLowerCase() === norm))
        ) {
          return s;
        }
      }
    }
  }
  if (item.autoRole) {
    return resolveAutoRoleSensor(item.autoRole, snapshot.hardware);
  }
  return null;
}

export function formatHudSensorValue(sensor: HwSensor | null, showUnit: boolean): string {
  if (!sensor || sensor.value == null || !Number.isFinite(sensor.value)) return "—";
  if (!showUnit) return formatCompactNumber(sensor.value, sensor.sensorType);
  return formatSensorValue(sensor.value, sensor.sensorType, sensor.unit);
}

export function snapCoord(value: number, step = HUD_GRID_STEP): number {
  return Math.max(0, Math.round(value / step) * step);
}

export function uid(prefix: string): string {
  return `${prefix}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
}

export function createWidget(kind: HudWidgetKind, existing: HudWidget[]): HudWidget {
  const maxBottom = existing.reduce((acc, w) => Math.max(acc, w.y + w.h), 0);
  const y = snapCoord(maxBottom > 0 ? maxBottom + 8 : 0);

  if (kind === "fps") {
    const fps: HudFpsOptions = {
      showFps: true,
      showAvg: true,
      showMin: false,
      showMax: false,
      showLow1: true,
      showLow01: false,
      showFrametime: true,
      showApi: true,
      showProcess: true,
      graphMode: "line",
      compactRow: false,
    };
    return { id: uid("w"), kind, title: "FPS", x: 0, y, w: 256, h: 104, fps };
  }
  if (kind === "hardware") {
    const hardware: HudHardwareOptions = {
      category: "gpu",
      layout: "row",
      items: [
        makeAutoSensor(uid("s"), "gpu_temp"),
        makeAutoSensor(uid("s"), "gpu_load"),
        makeAutoSensor(uid("s"), "gpu_power"),
      ],
    };
    return { id: uid("w"), kind, title: "GPU", x: 0, y, w: 256, h: 48, hardware };
  }
  if (kind === "graph") {
    const graph: HudGraphOptions = {
      source: "frametime",
      mode: "line",
      label: "Frametime (ms)",
    };
    return { id: uid("w"), kind, title: "График", x: 0, y, w: 256, h: 72, graph };
  }
  const system: HudSystemOptions = {
    showClock: true,
    showSessionTimer: true,
    showProcess: true,
    showApi: true,
  };
  return { id: uid("w"), kind, title: "Система", x: 0, y, w: 256, h: 36, system };
}

export function activeSceneOf(config: HudConfig): HudScene {
  return config.scenes.find((s) => s.id === config.activeSceneId) ?? config.scenes[0]!;
}

export function updateActiveScene(
  config: HudConfig,
  updater: (scene: HudScene) => HudScene,
): HudConfig {
  const current = activeSceneOf(config);
  return {
    ...config,
    scenes: config.scenes.map((scene) => (scene.id === current.id ? updater(scene) : scene)),
  };
}

export function addWidgetToScene(config: HudConfig, kind: HudWidgetKind): {
  config: HudConfig;
  widgetId: string;
} {
  const current = activeSceneOf(config);
  const widget = createWidget(kind, current.widgets);
  const next = updateActiveScene(config, (scene) => ({
    ...scene,
    widgets: [...scene.widgets, widget],
  }));
  return { config: next, widgetId: widget.id };
}

export function moveWidgetInScene(
  config: HudConfig,
  widgetId: string,
  x: number,
  y: number,
  snap = true,
): HudConfig {
  const nx = snap ? snapCoord(x) : Math.max(0, Math.round(x));
  const ny = snap ? snapCoord(y) : Math.max(0, Math.round(y));
  return updateActiveScene(config, (scene) => ({
    ...scene,
    widgets: scene.widgets.map((w) => (w.id === widgetId ? { ...w, x: nx, y: ny } : w)),
  }));
}

export function resizeWidgetInScene(
  config: HudConfig,
  widgetId: string,
  w: number,
  h: number,
  snap = true,
): HudConfig {
  const nw = Math.max(96, snap ? snapCoord(w) : Math.round(w));
  const nh = Math.max(28, snap ? snapCoord(h) : Math.round(h));
  return updateActiveScene(config, (scene) => ({
    ...scene,
    widgets: scene.widgets.map((item) => (item.id === widgetId ? { ...item, w: nw, h: nh } : item)),
  }));
}

export function updateWidgetInScene(
  config: HudConfig,
  widgetId: string,
  updater: (widget: HudWidget) => HudWidget,
): HudConfig {
  return updateActiveScene(config, (scene) => ({
    ...scene,
    widgets: scene.widgets.map((w) => (w.id === widgetId ? updater(w) : w)),
  }));
}

export function removeWidgetFromScene(config: HudConfig, widgetId: string): HudConfig {
  return updateActiveScene(config, (scene) => ({
    ...scene,
    widgets: scene.widgets.filter((w) => w.id !== widgetId),
  }));
}

export function createSceneInConfig(config: HudConfig, name: string): HudConfig {
  const id = uid("scene");
  const scene: HudScene = {
    id,
    name: name.trim() || "Новая сцена",
    style: defaultHudStyle(),
    widgets: [createWidget("fps", [])],
  };
  return {
    ...config,
    activeSceneId: id,
    scenes: [...config.scenes, scene],
  };
}

export function duplicateActiveScene(config: HudConfig): HudConfig {
  const current = activeSceneOf(config);
  const copy: HudScene = {
    ...structuredClone(current),
    id: uid("scene"),
    name: `${current.name} (копия)`,
    preset: undefined,
  };
  return {
    ...config,
    activeSceneId: copy.id,
    scenes: [...config.scenes, copy],
  };
}

export function renameActiveScene(config: HudConfig, name: string): HudConfig {
  const trimmed = name.trim();
  if (!trimmed) return config;
  return updateActiveScene(config, (scene) => ({ ...scene, name: trimmed }));
}

export function deleteActiveScene(config: HudConfig): HudConfig {
  if (config.scenes.length <= 1) return config;
  const current = activeSceneOf(config);
  const remaining = config.scenes.filter((s) => s.id !== current.id);
  return {
    ...config,
    activeSceneId: remaining[0]!.id,
    scenes: remaining,
  };
}

export function importSceneJson(config: HudConfig, rawJson: string): HudConfig {
  const parsed: unknown = JSON.parse(rawJson);
  if (!parsed || typeof parsed !== "object") {
    throw new Error("Неверный формат JSON сцены");
  }
  const obj = parsed as Partial<HudScene>;
  if (!Array.isArray(obj.widgets)) {
    throw new Error("В JSON отсутствует массив widgets");
  }
  const imported: HudScene = {
    id: uid("scene"),
    name: typeof obj.name === "string" && obj.name.trim() ? obj.name.trim() : "Импортированная сцена",
    style: { ...defaultHudStyle(), ...(obj.style ?? {}) },
    widgets: obj.widgets,
  };
  return {
    ...config,
    activeSceneId: imported.id,
    scenes: [...config.scenes, imported],
  };
}

export function hexToRgba(hex: string, alpha: number): string {
  const clean = hex.replace("#", "").trim();
  const a = Math.min(1, Math.max(0, alpha));
  if (clean.length === 3) {
    const r = parseInt(clean[0]! + clean[0]!, 16);
    const g = parseInt(clean[1]! + clean[1]!, 16);
    const b = parseInt(clean[2]! + clean[2]!, 16);
    return `rgba(${r}, ${g}, ${b}, ${a})`;
  }
  if (clean.length === 6) {
    const r = parseInt(clean.slice(0, 2), 16);
    const g = parseInt(clean.slice(2, 4), 16);
    const b = parseInt(clean.slice(4, 6), 16);
    if (!Number.isNaN(r) && !Number.isNaN(g) && !Number.isNaN(b)) {
      return `rgba(${r}, ${g}, ${b}, ${a})`;
    }
  }
  return `rgba(11, 11, 14, ${a})`;
}

export function categoryAccent(category: HudHardwareCategory, style: HudStyle): string {
  switch (category) {
    case "cpu":
      return style.accentCpu;
    case "gpu":
      return style.accentGpu;
    case "ram":
      return style.accentRam;
    default:
      return style.accentSys;
  }
}

export function formatSessionTimer(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(rem)}` : `${pad(m)}:${pad(rem)}`;
}
