import type { HwMonSnapshot, HwNode, HwSensor } from "@shared/model/types";

export type SensorViewMode = "simple" | "detailed" | "advanced" | "all";
export type SensorTypeFilter =
  | "all"
  | "Temperature"
  | "Fan"
  | "Control"
  | "Power"
  | "Clock"
  | "Voltage"
  | "Load";

export const VIEW_MODES: { id: SensorViewMode; label: string; hint: string }[] = [
  { id: "simple", label: "Простой", hint: "Ключевые температуры, обороты и мощность" },
  { id: "detailed", label: "Сложный", hint: "Ядра, частоты, напряжения и память без шума" },
  { id: "advanced", label: "Продвинутый", hint: "Таблица как в HWiNFO: Текущее / Мин / Макс / Среднее" },
  { id: "all", label: "Все", hint: "Все необработанные датчики и скрытые каналы" },
];

export const SENSOR_TYPE_FILTERS: { id: SensorTypeFilter; label: string }[] = [
  { id: "all", label: "Все" },
  { id: "Temperature", label: "°C" },
  { id: "Fan", label: "RPM" },
  { id: "Control", label: "PWM %" },
  { id: "Power", label: "Вт" },
  { id: "Clock", label: "МГц" },
  { id: "Voltage", label: "В" },
  { id: "Load", label: "%" },
];

export const HARDWARE_TYPE_LABELS: Record<string, string> = {
  Cpu: "Процессор",
  Motherboard: "Материнская плата",
  SuperIO: "Материнская плата",
  EmbeddedController: "EC платы",
  GpuNvidia: "Видеокарта NVIDIA",
  GpuAmd: "Видеокарта AMD",
  GpuIntel: "Видеокарта Intel",
  Memory: "Оперативная память",
  Storage: "Накопитель",
  Network: "Сеть",
  Cooler: "Охлаждение",
  Psu: "Блок питания",
  Battery: "Батарея",
};

export function hardwareDisplayName(node: HwNode, allNodes: HwNode[]): string {
  if (node.hardwareType === "SuperIO") {
    const parent = node.parentId
      ? allNodes.find((item) => item.id === node.parentId)
      : undefined;
    const parentName = parent?.name?.trim();
    if (parentName && parentName.toLowerCase() !== "unknown") {
      return `${parentName} (${node.name})`;
    }
    return `Материнская плата · ${node.name}`;
  }
  return node.name;
}

export const SENSOR_TYPE_LABELS: Record<string, string> = {
  Temperature: "Температуры",
  Fan: "Вентиляторы",
  Control: "Управление (PWM)",
  Power: "Мощность",
  Clock: "Частоты",
  Voltage: "Напряжения",
  Load: "Загрузка",
  Data: "Данные",
  SmallData: "Память",
  Throughput: "Трафик",
  Level: "Уровень",
  Factor: "Коэффициент",
  Current: "Ток",
  Flow: "Поток",
  Energy: "Энергия",
};

export function hardwareTypeLabel(type: string): string {
  return HARDWARE_TYPE_LABELS[type] ?? type;
}

export function sensorTypeLabel(type: string): string {
  return SENSOR_TYPE_LABELS[type] ?? type;
}

export function formatSensorValue(
  value: number | null | undefined,
  sensorType: string,
  unit: string,
): string {
  if (value == null || !Number.isFinite(value)) return "—";
  switch (sensorType) {
    case "Temperature":
      return `${value.toFixed(1)} °C`;
    case "Fan":
      return `${Math.round(value)} RPM`;
    case "Voltage":
      return `${value.toFixed(3)} V`;
    case "Power":
      return `${value.toFixed(1)} W`;
    case "Clock":
      return `${Math.round(value)} MHz`;
    case "Load":
    case "Control":
    case "Level":
      return `${value.toFixed(value % 1 === 0 ? 0 : 1)} %`;
    case "Throughput": {
      if (value >= 1_048_576) return `${(value / 1_048_576).toFixed(1)} MB/s`;
      if (value >= 1024) return `${(value / 1024).toFixed(0)} KB/s`;
      return `${Math.round(value)} B/s`;
    }
    case "SmallData":
      return value >= 1024 ? `${(value / 1024).toFixed(1)} GB` : `${Math.round(value)} MB`;
    case "Data":
      return `${value.toFixed(1)} GB`;
    default:
      return unit ? `${Number(value.toFixed(2))} ${unit}` : `${Number(value.toFixed(2))}`;
  }
}

export function formatCompactNumber(value: number | null | undefined, sensorType: string): string {
  if (value == null || !Number.isFinite(value)) return "—";
  switch (sensorType) {
    case "Temperature":
      return `${value.toFixed(1)}°`;
    case "Fan":
      return `${Math.round(value)}`;
    case "Voltage":
      return `${value.toFixed(3)}`;
    case "Power":
      return `${value.toFixed(1)}`;
    case "Clock":
      return `${Math.round(value)}`;
    case "Load":
    case "Control":
    case "Level":
      return `${value.toFixed(0)}%`;
    case "Throughput":
      if (value >= 1_048_576) return `${(value / 1_048_576).toFixed(1)}M`;
      if (value >= 1024) return `${(value / 1024).toFixed(0)}K`;
      return `${Math.round(value)}`;
    default:
      return `${Number(value.toFixed(1))}`;
  }
}

export function tempToneClass(temp: number | null | undefined): string {
  if (temp == null) return "text-ink";
  if (temp >= 85) return "text-warn";
  if (temp >= 70) return "text-mid";
  return "text-ink";
}

function pickSimpleSensorsForNode(node: HwNode): HwSensor[] {
  const valid = node.sensors.filter((s) => !s.defaultHidden);

  if (node.hardwareType === "SuperIO" || node.hardwareType === "Motherboard") {
    const temps = valid.filter((s) => {
      if (s.sensorType !== "Temperature") return false;
      const v = s.value;
      if (v != null && (v < 18 || v > 115)) return false;
      const n = s.name.toLowerCase();
      if (n.includes("cpu") || n.includes("pcie") || n.includes("m2") || n.includes("aux")) {
        return false;
      }
      return true;
    });
    const priority = ["system", "motherboard", "vrm", "pch", "chipset", "mos"];
    const prioritized = [...temps].sort((a, b) => {
      const ia = priority.findIndex((p) => a.name.toLowerCase().includes(p));
      const ib = priority.findIndex((p) => b.name.toLowerCase().includes(p));
      const sa = ia === -1 ? 99 : ia;
      const sb = ib === -1 ? 99 : ib;
      return sa !== sb ? sa - sb : a.index - b.index;
    });
    return prioritized.slice(0, 3);
  }

  if (node.hardwareType === "Cpu") {
    const temps = valid.filter((s) => s.sensorType === "Temperature");
    const mainTemp =
      temps.find((s) => s.name.toLowerCase().includes("package")) ??
      temps.find((s) => s.name.toLowerCase().includes("tctl")) ??
      temps.find((s) => s.name.toLowerCase().includes("core max")) ??
      temps.find((s) => s.name.toLowerCase().includes("core average"));
    const power = valid.find(
      (s) => s.sensorType === "Power" && s.name.toLowerCase().includes("package"),
    );
    const load = valid.find(
      (s) => s.sensorType === "Load" && s.name.toLowerCase() === "cpu total",
    );
    return [mainTemp, load, power].filter((s): s is HwSensor => Boolean(s));
  }

  if (node.hardwareType.startsWith("Gpu")) {
    const coreTemp = valid.find(
      (s) => s.sensorType === "Temperature" && s.name.toLowerCase().includes("gpu core"),
    );
    const hotSpot = valid.find(
      (s) => s.sensorType === "Temperature" && s.name.toLowerCase().includes("hot spot"),
    );
    const load = valid.find(
      (s) => s.sensorType === "Load" && s.name.toLowerCase() === "gpu core",
    );
    const power = valid.find(
      (s) =>
        s.sensorType === "Power" &&
        (s.name.toLowerCase().includes("package") ||
          s.name.toLowerCase().includes("total") ||
          s.name.toLowerCase().includes("board")),
    );
    return [coreTemp, hotSpot, load, power].filter((s): s is HwSensor => Boolean(s));
  }

  if (node.hardwareType === "Storage") {
    const temp = valid.find((s) => s.sensorType === "Temperature");
    return temp ? [temp] : [];
  }

  if (node.hardwareType === "Memory") {
    const load = valid.find(
      (s) => s.sensorType === "Load" && s.name.toLowerCase() === "memory",
    );
    return load ? [load] : [];
  }

  return [];
}

function simpleSortOrder(type: string): number {
  if (type === "Cpu") return 0;
  if (type.startsWith("Gpu")) return 1;
  if (type === "SuperIO" || type === "Motherboard") return 2;
  if (type === "Storage") return 3;
  if (type === "Memory") return 4;
  return 5;
}

function isDetailedSensor(sensor: HwSensor): boolean {
  if (sensor.defaultHidden) return false;
  const name = sensor.name.toLowerCase();
  if (name.startsWith("d3d ")) return false;
  if (sensor.hardwareType === "Network") {
    return sensor.sensorType === "Throughput" && ((sensor.value ?? 0) > 0 || (sensor.max ?? 0) > 0);
  }
  if (sensor.sensorType === "Fan") {
    return (sensor.value ?? 0) > 0 || (sensor.max ?? 0) > 0 || sensor.hardwareType.startsWith("Gpu");
  }
  return (
    sensor.sensorType === "Temperature" ||
    sensor.sensorType === "Fan" ||
    sensor.sensorType === "Control" ||
    sensor.sensorType === "Power" ||
    sensor.sensorType === "Clock" ||
    sensor.sensorType === "Voltage" ||
    sensor.sensorType === "Load" ||
    sensor.sensorType === "SmallData" ||
    sensor.sensorType === "Data" ||
    sensor.sensorType === "Throughput"
  );
}

function isAdvancedSensor(sensor: HwSensor): boolean {
  if (sensor.defaultHidden) return false;
  if (sensor.hardwareType === "Network") {
    return (sensor.max ?? 0) > 0 || (sensor.value ?? 0) > 0;
  }
  return true;
}

export function filterHardwareForView(
  hardware: HwNode[],
  mode: SensorViewMode,
  query: string,
  typeFilter: SensorTypeFilter,
): HwNode[] {
  const q = query.trim().toLowerCase();
  const out: HwNode[] = [];

  for (const node of hardware) {
    const nodeMatchesQuery =
      q.length > 0 &&
      (node.name.toLowerCase().includes(q) ||
        node.id.toLowerCase().includes(q) ||
        hardwareTypeLabel(node.hardwareType).toLowerCase().includes(q));

    const sensors =
      q.length === 0 && mode === "simple" && typeFilter === "all"
        ? pickSimpleSensorsForNode(node)
        : node.sensors.filter((sensor) => {
            if (typeFilter !== "all" && sensor.sensorType !== typeFilter) return false;
            if (q.length > 0) {
              const hit =
                nodeMatchesQuery ||
                sensor.name.toLowerCase().includes(q) ||
                sensor.id.toLowerCase().includes(q) ||
                sensor.sensorType.toLowerCase().includes(q);
              if (!hit) return false;
              // When explicitly searching, allow advanced sensors even in simple mode
              return mode === "all"
                ? true
                : !sensor.defaultHidden || sensor.id.toLowerCase().includes(q);
            }
            switch (mode) {
              case "simple":
                return pickSimpleSensorsForNode({ ...node, sensors: [sensor] }).length > 0;
              case "detailed":
                return isDetailedSensor(sensor);
              case "advanced":
                return isAdvancedSensor(sensor);
              case "all":
                return true;
            }
          });

    if (sensors.length > 0) {
      out.push({ ...node, sensors });
    }
  }
  if (mode === "simple" && q.length === 0) {
    out.sort((a, b) => simpleSortOrder(a.hardwareType) - simpleSortOrder(b.hardwareType));
  }
  return out;
}

export function flattenSensors(snapshot: HwMonSnapshot): HwSensor[] {
  return snapshot.hardware.flatMap((hw) => hw.sensors);
}

export type CustomProfileSensorItem = {
  sensorId: string;
  alias?: string;
};

export type CustomProfileBlock = {
  id: string;
  title: string;
  subtitle?: string;
  items: CustomProfileSensorItem[];
};

export type CustomSensorProfile = {
  id: string;
  name: string;
  blocks: CustomProfileBlock[];
};

const PROFILES_STORAGE_KEY = "lumen.sensors.profiles";

export function readCustomProfiles(): CustomSensorProfile[] {
  try {
    const raw = window.localStorage.getItem(PROFILES_STORAGE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (item): item is CustomSensorProfile =>
        typeof item === "object" &&
        item !== null &&
        typeof (item as CustomSensorProfile).id === "string" &&
        typeof (item as CustomSensorProfile).name === "string" &&
        Array.isArray((item as CustomSensorProfile).blocks),
    );
  } catch {
    return [];
  }
}

export function writeCustomProfiles(profiles: CustomSensorProfile[]) {
  try {
    window.localStorage.setItem(PROFILES_STORAGE_KEY, JSON.stringify(profiles));
  } catch {
    /* ignore */
  }
}

export function createSeedBlocksFromSimple(allHardware: HwNode[]): CustomProfileBlock[] {
  const simpleNodes = filterHardwareForView(allHardware, "simple", "", "all");
  if (simpleNodes.length === 0) {
    return [
      {
        id: `blk-${Date.now().toString(36)}`,
        title: "Основные датчики",
        items: [],
      },
    ];
  }
  return simpleNodes.map((node, idx) => ({
    id: `blk-${idx}-${node.id.replace(/[^a-z0-9]/gi, "").slice(0, 12)}`,
    title: hardwareDisplayName(node, allHardware),
    subtitle: hardwareTypeLabel(node.hardwareType),
    items: node.sensors.map((s) => ({ sensorId: s.id })),
  }));
}

function normalizeLpcSensorId(rawId: string): string {
  if (!rawId.toLowerCase().startsWith("/lpc/")) return rawId;
  const parts = rawId.split("/").filter((p) => p.length > 0);
  if (parts.length >= 3 && parts[0]?.toLowerCase() === "lpc" && parts[2] === "0") {
    return "/" + parts.filter((_, idx) => idx !== 2).join("/");
  }
  return rawId;
}

export function resolveCustomProfileNodes(
  profile: CustomSensorProfile,
  allHardware: HwNode[],
  query: string,
  typeFilter: SensorTypeFilter,
): HwNode[] {
  const byId = new Map<string, HwSensor>();
  for (const hw of allHardware) {
    for (const s of hw.sensors) {
      byId.set(s.id.toLowerCase(), s);
      byId.set(normalizeLpcSensorId(s.id).toLowerCase(), s);
    }
  }
  const q = query.trim().toLowerCase();
  const nodes: HwNode[] = [];

  for (const block of profile.blocks) {
    const blockMatch = q.length > 0 && block.title.toLowerCase().includes(q);
    const resolvedSensors: HwSensor[] = [];

    for (const item of block.items) {
      const found =
        byId.get(item.sensorId.toLowerCase()) ??
        byId.get(normalizeLpcSensorId(item.sensorId).toLowerCase());
      if (!found) continue;
      if (typeFilter !== "all" && found.sensorType !== typeFilter) continue;
      const displayLabel = item.alias?.trim() ? item.alias.trim() : found.name;
      if (q.length > 0 && !blockMatch) {
        const hit =
          displayLabel.toLowerCase().includes(q) ||
          found.name.toLowerCase().includes(q) ||
          found.id.toLowerCase().includes(q);
        if (!hit) continue;
      }
      resolvedSensors.push({
        ...found,
        name: displayLabel,
      });
    }

    if (resolvedSensors.length > 0 || (q.length === 0 && block.items.length === 0)) {
      nodes.push({
        id: block.id,
        parentId: null,
        name: block.title,
        hardwareType: block.subtitle?.trim() || "Профиль",
        sensors: resolvedSensors,
      });
    }
  }

  return nodes;
}
