import type { HwMonSnapshot, HwNode, HwSensor } from "@shared/model/types";

export type DockLoadMetricId = "cpu" | "ram" | "disk" | "net" | "gpu";

export type DockLoadMetric = {
  id: DockLoadMetricId;
  label: string;
  accent: string;
  /** Optional hardware name (e.g. "Intel Core i7-14700KF") */
  deviceName?: string;
  /** Primary display text (e.g. "46%", "27.5 GB", "4.9 MB/s") */
  primary: string;
  /** Optional unit suffix rendered slightly smaller */
  unit?: string;
  /** Compact subline (e.g. "28° · 104W", "87%", "↓16K ↑15K") */
  subline: string;
  /** Detailed breakdown rows for the click flyout */
  details: Array<{ label: string; value: string }>;
  /** Full tooltip text for hover */
  tooltip: string;
  /** Numeric value for sparkline history */
  graphValue: number;
  /** Fixed max for percent metrics (100), or null for auto-scaled throughput */
  graphMax: number | null;
  /** Whether real sensor data was found in the snapshot */
  available: boolean;
};

export type DockLoadHistory = Record<DockLoadMetricId, number[]>;

const MAX_HISTORY_POINTS = 28;

export const EMPTY_DOCK_LOAD_HISTORY: DockLoadHistory = {
  cpu: [],
  ram: [],
  disk: [],
  net: [],
  gpu: [],
};

function finite(value: number | null | undefined): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function findSensor(
  nodes: HwNode[],
  sensorType: string,
  predicates: Array<(name: string, sensor: HwSensor) => boolean>,
): HwSensor | null {
  const candidates: HwSensor[] = [];
  for (const node of nodes) {
    for (const sensor of node.sensors) {
      if (sensor.sensorType === sensorType && finite(sensor.value) !== null) {
        candidates.push(sensor);
      }
    }
  }
  if (candidates.length === 0) return null;
  for (const match of predicates) {
    const hit = candidates.find((s) => match(s.name.toLowerCase(), s));
    if (hit) return hit;
  }
  return null;
}

function formatRate(bytesPerSec: number): { value: string; unit: string; compact: string } {
  const v = Math.max(0, bytesPerSec);
  if (v >= 1_048_576 * 100) {
    const num = (v / 1_048_576).toFixed(0);
    return { value: num, unit: "MB/s", compact: `${num}M` };
  }
  if (v >= 1_048_576) {
    const num = (v / 1_048_576).toFixed(1);
    return { value: num, unit: "MB/s", compact: `${num}M` };
  }
  if (v >= 1024) {
    const num = (v / 1024).toFixed(0);
    return { value: num, unit: "KB/s", compact: `${num}K` };
  }
  const num = String(Math.round(v));
  return { value: num, unit: "B/s", compact: `${num}B` };
}

function extractCpu(hardware: HwNode[]): DockLoadMetric {
  const cpuNodes = hardware.filter((n) => n.hardwareType === "Cpu");
  const load = findSensor(cpuNodes, "Load", [
    (n) => n === "cpu total",
    (n) => n.includes("total"),
    () => true,
  ]);
  const temp = findSensor(cpuNodes, "Temperature", [
    (n) => n.includes("package"),
    (n) => n.includes("tctl") || n.includes("tdie"),
    (n) => n.includes("core max") || n.includes("core average"),
    () => true,
  ]);
  const power = findSensor(cpuNodes, "Power", [
    (n) => n.includes("package"),
    (n) => n.includes("total") || n.includes("cores"),
    () => true,
  ]);
  const clockSensors = cpuNodes
    .flatMap((n) => n.sensors)
    .filter(
      (s) =>
        s.sensorType === "Clock" &&
        finite(s.value) !== null &&
        !s.name.toLowerCase().includes("bus"),
    );
  const maxClockMhz =
    clockSensors.length > 0
      ? Math.max(...clockSensors.map((s) => finite(s.value) ?? 0))
      : null;

  const loadVal = finite(load?.value);
  const tempVal = finite(temp?.value);
  const powerVal = finite(power?.value);
  const available = loadVal !== null || tempVal !== null || powerVal !== null;

  const subParts: string[] = [];
  if (tempVal !== null) subParts.push(`${Math.round(tempVal)}°`);
  if (powerVal !== null) subParts.push(`${Math.round(powerVal)}W`);
  if (subParts.length === 0 && maxClockMhz && maxClockMhz > 0) {
    subParts.push(`${(maxClockMhz / 1000).toFixed(1)}G`);
  }

  const tipParts: string[] = [];
  const details: Array<{ label: string; value: string }> = [];
  if (loadVal !== null) {
    tipParts.push(`Загрузка ${Math.round(loadVal)}%`);
    details.push({ label: "Загрузка", value: `${Math.round(loadVal)} %` });
  }
  if (maxClockMhz && maxClockMhz > 0) {
    const ghz = `${(maxClockMhz / 1000).toFixed(2)} GHz`;
    tipParts.push(ghz);
    details.push({ label: "Частота", value: ghz });
  }
  if (tempVal !== null) {
    const t = `${tempVal.toFixed(1)} °C`;
    tipParts.push(t);
    details.push({ label: "Температура", value: t });
  }
  if (powerVal !== null) {
    const p = `${powerVal.toFixed(1)} W`;
    tipParts.push(p);
    details.push({ label: "Мощность", value: p });
  }

  return {
    id: "cpu",
    label: "CPU",
    accent: "#22d3ee",
    deviceName: cpuNodes[0]?.name,
    primary: loadVal !== null ? `${Math.round(loadVal)}` : tempVal !== null ? `${Math.round(tempVal)}` : "—",
    unit: loadVal !== null ? "%" : tempVal !== null ? "°C" : undefined,
    subline: subParts.join(" · "),
    details,
    tooltip: tipParts.length > 0 ? `CPU: ${tipParts.join(" · ")}` : "CPU: нет данных датчиков",
    graphValue: loadVal ?? tempVal ?? 0,
    graphMax: 100,
    available,
  };
}

function extractRam(hardware: HwNode[]): DockLoadMetric {
  const memNodes = hardware.filter((n) => n.hardwareType === "Memory");
  const load = findSensor(memNodes, "Load", [
    (n) => n === "memory",
    (n) => !n.includes("virtual"),
    () => true,
  ]);
  const used = findSensor(memNodes, "Data", [
    (n) => n === "memory used",
    (n) => n.includes("used") && !n.includes("virtual"),
  ]);
  const avail = findSensor(memNodes, "Data", [
    (n) => n === "memory available",
    (n) => n.includes("available") && !n.includes("virtual"),
  ]);

  const loadVal = finite(load?.value);
  const usedGb = finite(used?.value);
  const availGb = finite(avail?.value);
  const totalGb = usedGb !== null && availGb !== null ? usedGb + availGb : null;
  const pct =
    loadVal !== null
      ? loadVal
      : usedGb !== null && totalGb && totalGb > 0
        ? (usedGb / totalGb) * 100
        : null;

  const available = pct !== null || usedGb !== null;
  const primary =
    usedGb !== null ? usedGb.toFixed(1) : pct !== null ? `${Math.round(pct)}` : "—";
  const unit = usedGb !== null ? "GB" : pct !== null ? "%" : undefined;
  const subline =
    usedGb !== null && pct !== null
      ? `${Math.round(pct)}%`
      : totalGb !== null
        ? `/ ${totalGb.toFixed(0)}G`
        : "";

  const tipParts: string[] = [];
  const details: Array<{ label: string; value: string }> = [];
  if (usedGb !== null && totalGb !== null) {
    tipParts.push(`${usedGb.toFixed(1)} / ${totalGb.toFixed(1)} GB`);
    details.push({ label: "Использовано", value: `${usedGb.toFixed(1)} / ${totalGb.toFixed(1)} GB` });
  } else if (usedGb !== null) {
    tipParts.push(`${usedGb.toFixed(1)} GB`);
    details.push({ label: "Использовано", value: `${usedGb.toFixed(1)} GB` });
  }
  if (availGb !== null) {
    details.push({ label: "Свободно", value: `${availGb.toFixed(1)} GB` });
  }
  if (pct !== null) {
    tipParts.push(`${Math.round(pct)}%`);
    details.push({ label: "Заполнение", value: `${Math.round(pct)} %` });
  }

  return {
    id: "ram",
    label: "ОЗУ",
    accent: "#a78bfa",
    deviceName: memNodes[0]?.name,
    primary,
    unit,
    subline,
    details,
    tooltip: tipParts.length > 0 ? `Память: ${tipParts.join(" · ")}` : "Память: нет данных датчиков",
    graphValue: pct ?? 0,
    graphMax: 100,
    available,
  };
}

function extractDisk(hardware: HwNode[]): DockLoadMetric {
  const storageNodes = hardware.filter((n) => n.hardwareType === "Storage");
  let totalThroughput = 0;
  let hasThroughput = false;
  let maxActivity: number | null = null;
  let maxTemp: number | null = null;

  for (const node of storageNodes) {
    for (const s of node.sensors) {
      const val = finite(s.value);
      if (val === null) continue;
      const name = s.name.toLowerCase();
      if (s.sensorType === "Throughput") {
        totalThroughput += Math.max(0, val);
        hasThroughput = true;
      } else if (
        s.sensorType === "Load" &&
        (name.includes("total activity") ||
          name.includes("read activity") ||
          name.includes("write activity"))
      ) {
        maxActivity = maxActivity === null ? val : Math.max(maxActivity, val);
      } else if (s.sensorType === "Temperature") {
        maxTemp = maxTemp === null ? val : Math.max(maxTemp, val);
      }
    }
  }

  const available = hasThroughput || maxActivity !== null || maxTemp !== null;
  const rate = formatRate(totalThroughput);
  const primary = hasThroughput
    ? rate.value
    : maxActivity !== null
      ? `${Math.round(maxActivity)}`
      : maxTemp !== null
        ? `${Math.round(maxTemp)}`
        : "—";
  const unit = hasThroughput
    ? rate.unit
    : maxActivity !== null
      ? "%"
      : maxTemp !== null
        ? "°C"
        : undefined;
  const subline =
    hasThroughput && maxActivity !== null
      ? `Акт. ${Math.round(maxActivity)}%`
      : hasThroughput && maxTemp !== null
        ? `${Math.round(maxTemp)}°`
        : "";

  const tipParts: string[] = [];
  const details: Array<{ label: string; value: string }> = [];
  if (hasThroughput) {
    tipParts.push(`${rate.value} ${rate.unit}`);
    details.push({ label: "Скорость", value: `${rate.value} ${rate.unit}` });
  }
  if (maxActivity !== null) {
    tipParts.push(`Активен ${Math.round(maxActivity)}%`);
    details.push({ label: "Активность", value: `${Math.round(maxActivity)} %` });
  }
  if (maxTemp !== null) {
    tipParts.push(`${Math.round(maxTemp)} °C`);
    details.push({ label: "Температура", value: `${Math.round(maxTemp)} °C` });
  }

  return {
    id: "disk",
    label: "Диск",
    accent: "#f59e0b",
    deviceName: storageNodes[0]?.name,
    primary,
    unit,
    subline,
    details,
    tooltip: tipParts.length > 0 ? `Диск: ${tipParts.join(" · ")}` : "Диск: нет данных датчиков",
    graphValue: hasThroughput ? totalThroughput : maxActivity ?? 0,
    graphMax: hasThroughput ? null : 100,
    available,
  };
}

function extractNet(hardware: HwNode[]): DockLoadMetric {
  const netNodes = hardware.filter((n) => n.hardwareType === "Network");
  let down = 0;
  let up = 0;
  let hasNet = false;

  for (const node of netNodes) {
    for (const s of node.sensors) {
      const val = finite(s.value);
      if (val === null || s.sensorType !== "Throughput") continue;
      const name = s.name.toLowerCase();
      if (name.includes("download")) {
        down += Math.max(0, val);
        hasNet = true;
      } else if (name.includes("upload")) {
        up += Math.max(0, val);
        hasNet = true;
      }
    }
  }

  const total = down + up;
  const totalFmt = formatRate(total);
  const downFmt = formatRate(down);
  const upFmt = formatRate(up);

  const details: Array<{ label: string; value: string }> = hasNet
    ? [
        { label: "Загрузка (↓)", value: `${downFmt.value} ${downFmt.unit}` },
        { label: "Отдача (↑)", value: `${upFmt.value} ${upFmt.unit}` },
      ]
    : [];

  return {
    id: "net",
    label: "Сеть",
    accent: "#34d399",
    deviceName: netNodes[0]?.name,
    primary: hasNet ? totalFmt.value : "—",
    unit: hasNet ? totalFmt.unit : undefined,
    subline: hasNet ? `↓${downFmt.compact} ↑${upFmt.compact}` : "",
    details,
    tooltip: hasNet
      ? `Сеть: ${totalFmt.value} ${totalFmt.unit} (↓ ${downFmt.value} ${downFmt.unit} · ↑ ${upFmt.value} ${upFmt.unit})`
      : "Сеть: нет данных датчиков",
    graphValue: total,
    graphMax: null,
    available: hasNet,
  };
}

function extractGpu(hardware: HwNode[]): DockLoadMetric {
  const gpuNodes = hardware.filter((n) => n.hardwareType.startsWith("Gpu"));
  const load = findSensor(gpuNodes, "Load", [
    (n) => n === "gpu core",
    (n) => n === "d3d 3d",
    (n) => n.includes("core"),
    () => true,
  ]);
  const temp = findSensor(gpuNodes, "Temperature", [
    (n) => n.includes("gpu core"),
    (n) => !n.includes("hot spot"),
    () => true,
  ]);
  const power = findSensor(gpuNodes, "Power", [
    (n) => n.includes("package") || n.includes("total") || n.includes("board"),
    () => true,
  ]);

  const loadVal = finite(load?.value);
  const tempVal = finite(temp?.value);
  const powerVal = finite(power?.value);
  const available = loadVal !== null || tempVal !== null || powerVal !== null;

  const subParts: string[] = [];
  if (tempVal !== null) subParts.push(`${Math.round(tempVal)}°`);
  if (powerVal !== null) subParts.push(`${Math.round(powerVal)}W`);

  const tipParts: string[] = [];
  const details: Array<{ label: string; value: string }> = [];
  if (loadVal !== null) {
    tipParts.push(`Загрузка ${Math.round(loadVal)}%`);
    details.push({ label: "Загрузка", value: `${Math.round(loadVal)} %` });
  }
  if (tempVal !== null) {
    const t = `${tempVal.toFixed(1)} °C`;
    tipParts.push(t);
    details.push({ label: "Температура", value: t });
  }
  if (powerVal !== null) {
    const p = `${powerVal.toFixed(1)} W`;
    tipParts.push(p);
    details.push({ label: "Мощность", value: p });
  }

  return {
    id: "gpu",
    label: "GPU",
    accent: "#f472b6",
    deviceName: gpuNodes[0]?.name,
    primary: loadVal !== null ? `${Math.round(loadVal)}` : tempVal !== null ? `${Math.round(tempVal)}` : "—",
    unit: loadVal !== null ? "%" : tempVal !== null ? "°C" : undefined,
    subline: subParts.join(" · "),
    details,
    tooltip: tipParts.length > 0 ? `GPU: ${tipParts.join(" · ")}` : "GPU: нет данных датчиков",
    graphValue: loadVal ?? tempVal ?? 0,
    graphMax: 100,
    available,
  };
}

export function extractDockLoadSummary(snapshot: HwMonSnapshot): DockLoadMetric[] {
  const all = [
    extractCpu(snapshot.hardware),
    extractRam(snapshot.hardware),
    extractDisk(snapshot.hardware),
    extractNet(snapshot.hardware),
    extractGpu(snapshot.hardware),
  ];
  const present = all.filter((m) => m.available);
  return present.length > 0 ? present : all.slice(0, 3);
}

export function appendDockLoadHistory(
  prev: DockLoadHistory,
  metrics: DockLoadMetric[],
): DockLoadHistory {
  const next: DockLoadHistory = { ...prev };
  for (const m of metrics) {
    const arr = prev[m.id] ? [...prev[m.id], m.graphValue] : [m.graphValue];
    if (arr.length > MAX_HISTORY_POINTS) {
      arr.splice(0, arr.length - MAX_HISTORY_POINTS);
    }
    next[m.id] = arr;
  }
  return next;
}

export const SAMPLE_DOCK_LOAD_METRICS: DockLoadMetric[] = [
  {
    id: "cpu",
    label: "CPU",
    accent: "#22d3ee",
    deviceName: "Intel Core i7-14700KF",
    primary: "46",
    unit: "%",
    subline: "28° · 104W",
    details: [
      { label: "Загрузка", value: "46 %" },
      { label: "Частота", value: "4.17 GHz" },
      { label: "Температура", value: "28.0 °C" },
      { label: "Мощность", value: "104.0 W" },
    ],
    tooltip: "CPU: Загрузка 46% · 4.17 GHz · 28 °C · 104 W",
    graphValue: 46,
    graphMax: 100,
    available: true,
  },
  {
    id: "ram",
    label: "ОЗУ",
    accent: "#a78bfa",
    deviceName: "Память",
    primary: "27.5",
    unit: "GB",
    subline: "87%",
    details: [
      { label: "Использовано", value: "27.5 / 31.8 GB" },
      { label: "Свободно", value: "4.3 GB" },
      { label: "Заполнение", value: "87 %" },
    ],
    tooltip: "Память: 27.5 / 31.8 GB · 87%",
    graphValue: 87,
    graphMax: 100,
    available: true,
  },
  {
    id: "disk",
    label: "Диск",
    accent: "#f59e0b",
    deviceName: "NVMe SSD",
    primary: "4.9",
    unit: "MB/s",
    subline: "Акт. 1%",
    details: [
      { label: "Скорость", value: "4.9 MB/s" },
      { label: "Активность", value: "1 %" },
    ],
    tooltip: "Диск: 4.9 MB/s · Активен 1%",
    graphValue: 4_900_000,
    graphMax: null,
    available: true,
  },
  {
    id: "net",
    label: "Сеть",
    accent: "#34d399",
    deviceName: "Ethernet",
    primary: "31",
    unit: "KB/s",
    subline: "↓16K ↑15K",
    details: [
      { label: "Загрузка (↓)", value: "16 KB/s" },
      { label: "Отдача (↑)", value: "15 KB/s" },
    ],
    tooltip: "Сеть: 31 KB/s (↓ 16 KB/s · ↑ 15 KB/s)",
    graphValue: 31_744,
    graphMax: null,
    available: true,
  },
  {
    id: "gpu",
    label: "GPU",
    accent: "#f472b6",
    deviceName: "NVIDIA GeForce RTX 4080 SUPER",
    primary: "45",
    unit: "%",
    subline: "36° · 69W",
    details: [
      { label: "Загрузка", value: "45 %" },
      { label: "Температура", value: "36.0 °C" },
      { label: "Мощность", value: "69.0 W" },
    ],
    tooltip: "GPU: Загрузка 45% · 36 °C · 69 W",
    graphValue: 45,
    graphMax: 100,
    available: true,
  },
];

export const SAMPLE_DOCK_LOAD_HISTORY: DockLoadHistory = {
  cpu: [12, 14, 15, 13, 18, 16, 14, 15, 22, 62, 54, 71, 66, 84, 52, 46],
  ram: [82, 82, 83, 83, 83, 84, 84, 84, 85, 85, 85, 86, 86, 86, 87, 87],
  disk: [0, 0, 0, 0.2, 0.4, 0.1, 0, 1.2, 4.1, 3.2, 5.4, 2.8, 6.2, 7.1, 5.8, 4.9].map(
    (v) => v * 1_048_576,
  ),
  net: [4, 6, 12, 5, 42, 8, 6, 14, 7, 18, 9, 12, 24, 16, 22, 31].map((v) => v * 1024),
  gpu: [38, 40, 44, 42, 41, 46, 48, 44, 47, 49, 46, 43, 45, 48, 46, 45],
};
