import type { HwMonSnapshot, HwNode, HwSensor } from "@shared/model/types";

export type DockLoadMetricId = "cpu" | "ram" | "disk" | "net" | "gpu";

export type DockLoadStatTile = {
  label: string;
  value: string;
  sub?: string;
  tone?: "normal" | "warn" | "hot";
};

export type DockLoadBar = {
  label: string;
  value: string;
  percent: number;
  accent?: string;
};

export type DockLoadRange = {
  min: string;
  avg?: string;
  max: string;
};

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
  /** Rich stat tiles for the expanded flyout */
  stats?: DockLoadStatTile[];
  /** Visual progress bars (e.g. RAM / VRAM / Disk usage) */
  bars?: DockLoadBar[];
  /** Per-core load percentages (CPU) */
  cores?: number[];
  /** Min/Avg/Max of the primary metric over the session */
  sessionRange?: DockLoadRange;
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

/** 15 минут при шаге hwmon-tick 1с. */
export const MAX_HISTORY_POINTS = 15 * 60;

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

function formatDataGb(gb: number): string {
  const v = Math.max(0, gb);
  if (v >= 100) return `${v.toFixed(0)} GB`;
  if (v >= 1) return `${v.toFixed(1)} GB`;
  return `${Math.round(v * 1024)} MB`;
}

function sensorGb(sensor: HwSensor | null): number | null {
  const val = finite(sensor?.value);
  if (val === null || !sensor) return null;
  if (sensor.sensorType === "SmallData" || sensor.unit.toLowerCase() === "mb") {
    return val / 1024;
  }
  return val;
}

function buildRange(sensor: HwSensor | null, fmt: (v: number) => string): DockLoadRange | undefined {
  if (!sensor) return undefined;
  const minV = finite(sensor.min);
  const maxV = finite(sensor.max);
  if (minV === null || maxV === null) return undefined;
  const avgV = finite(sensor.avg);
  return {
    min: fmt(minV),
    avg: avgV !== null ? fmt(avgV) : undefined,
    max: fmt(maxV),
  };
}

function tempTone(temp: number, warn = 72, hot = 85): "normal" | "warn" | "hot" {
  if (temp >= hot) return "hot";
  if (temp >= warn) return "warn";
  return "normal";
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
  const voltage = findSensor(cpuNodes, "Voltage", [
    (n) => n.includes("vcore") || n === "core (svi2 tfn)" || n === "cpu core",
    (n) => n.includes("core") && !n.includes("soc") && !n.includes("l2"),
    (n) => n.includes("vid"),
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
  const clockVals = clockSensors.map((s) => finite(s.value) ?? 0).filter((v) => v > 0);
  const maxClockMhz = clockVals.length > 0 ? Math.max(...clockVals) : null;
  const avgClockMhz =
    clockVals.length > 1 ? clockVals.reduce((acc, v) => acc + v, 0) / clockVals.length : null;

  const coreLoadSensors = cpuNodes
    .flatMap((n) => n.sensors)
    .filter((s) => {
      if (s.sensorType !== "Load" || finite(s.value) === null) return false;
      const n = s.name.toLowerCase();
      return (
        (n.includes("core #") || n.includes("p-core") || n.includes("e-core")) &&
        !n.includes("total") &&
        !n.includes("max") &&
        !n.includes("average")
      );
    });
  const cores = coreLoadSensors.map((s) => Math.max(0, Math.min(100, finite(s.value) ?? 0)));
  const busiestCore = cores.length > 0 ? Math.max(...cores) : null;

  const fanNodes = hardware.filter(
    (n) =>
      n.hardwareType === "SuperIO" ||
      n.hardwareType === "Motherboard" ||
      n.hardwareType === "Cooler",
  );
  const cpuFan = findSensor(fanNodes, "Fan", [
    (n) => n.includes("cpu") && !n.includes("opt"),
    (n) => n.includes("cpu"),
    (n) => n.includes("aio") || n.includes("pump"),
  ]);

  const loadVal = finite(load?.value);
  const tempVal = finite(temp?.value);
  const tempMax = finite(temp?.max);
  const powerVal = finite(power?.value);
  const powerMax = finite(power?.max);
  const voltVal = finite(voltage?.value);
  const cpuFanRpm = finite(cpuFan?.value);
  const available = loadVal !== null || tempVal !== null || powerVal !== null;

  const subParts: string[] = [];
  if (tempVal !== null) subParts.push(`${Math.round(tempVal)}°`);
  if (powerVal !== null) subParts.push(`${Math.round(powerVal)}W`);
  if (subParts.length === 0 && maxClockMhz && maxClockMhz > 0) {
    subParts.push(`${(maxClockMhz / 1000).toFixed(1)}G`);
  }

  const tipParts: string[] = [];
  const details: Array<{ label: string; value: string }> = [];
  const stats: DockLoadStatTile[] = [];
  if (loadVal !== null) {
    tipParts.push(`Загрузка ${Math.round(loadVal)}%`);
    details.push({ label: "Загрузка", value: `${Math.round(loadVal)} %` });
  }
  if (tempVal !== null) {
    const t = `${tempVal.toFixed(1)} °C`;
    tipParts.push(t);
    details.push({ label: "Температура", value: t });
    stats.push({
      label: "Температура",
      value: t,
      sub:
        tempMax !== null && tempMax - tempVal >= 1.5 ? `макс ${tempMax.toFixed(0)}°` : undefined,
      tone: tempTone(tempVal, 72, 85),
    });
  }
  if (maxClockMhz && maxClockMhz > 0) {
    const ghz = `${(maxClockMhz / 1000).toFixed(2)} GHz`;
    tipParts.push(ghz);
    details.push({ label: "Частота", value: ghz });
    stats.push({
      label: "Частота",
      value: ghz,
      sub:
        avgClockMhz && Math.abs(maxClockMhz - avgClockMhz) >= 120
          ? `ср. ${(avgClockMhz / 1000).toFixed(2)} GHz`
          : undefined,
    });
  }
  if (powerVal !== null) {
    const p = `${powerVal.toFixed(1)} W`;
    tipParts.push(p);
    details.push({ label: "Мощность", value: p });
    stats.push({
      label: "Мощность",
      value: p,
      sub:
        powerMax !== null && powerMax - powerVal >= 3 ? `макс ${powerMax.toFixed(0)} W` : undefined,
    });
  }
  if (voltVal !== null && voltVal > 0.2 && voltVal < 2.5) {
    stats.push({
      label: "Напряжение",
      value: `${voltVal.toFixed(3)} V`,
    });
  }
  if (busiestCore !== null) {
    stats.push({
      label: "Пик ядра",
      value: `${Math.round(busiestCore)} %`,
      sub: `${cores.length} потоков`,
    });
  }
  if (cpuFanRpm !== null && cpuFanRpm > 0) {
    stats.push({
      label: "Кулер CPU",
      value: `${Math.round(cpuFanRpm)} RPM`,
    });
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
    stats,
    cores: cores.length >= 2 ? cores : undefined,
    sessionRange: buildRange(load, (v) => `${Math.round(v)}%`),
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
  const virtLoad = findSensor(memNodes, "Load", [(n) => n.includes("virtual")]);
  const virtUsed = findSensor(memNodes, "Data", [
    (n) => n.includes("virtual") && n.includes("used"),
  ]);
  const virtAvail = findSensor(memNodes, "Data", [
    (n) => n.includes("virtual") && n.includes("available"),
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

  const virtUsedGb = finite(virtUsed?.value);
  const virtAvailGb = finite(virtAvail?.value);
  const virtTotalGb =
    virtUsedGb !== null && virtAvailGb !== null ? virtUsedGb + virtAvailGb : null;
  const virtPct =
    finite(virtLoad?.value) ??
    (virtUsedGb !== null && virtTotalGb && virtTotalGb > 0
      ? (virtUsedGb / virtTotalGb) * 100
      : null);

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
  const stats: DockLoadStatTile[] = [];
  const bars: DockLoadBar[] = [];

  if (usedGb !== null && totalGb !== null) {
    tipParts.push(`${usedGb.toFixed(1)} / ${totalGb.toFixed(1)} GB`);
    details.push({ label: "Использовано", value: `${usedGb.toFixed(1)} / ${totalGb.toFixed(1)} GB` });
    stats.push({
      label: "Использовано",
      value: `${usedGb.toFixed(1)} GB`,
      sub: `из ${totalGb.toFixed(1)} GB`,
    });
  } else if (usedGb !== null) {
    tipParts.push(`${usedGb.toFixed(1)} GB`);
    details.push({ label: "Использовано", value: `${usedGb.toFixed(1)} GB` });
    stats.push({ label: "Использовано", value: `${usedGb.toFixed(1)} GB` });
  }
  if (availGb !== null) {
    details.push({ label: "Свободно", value: `${availGb.toFixed(1)} GB` });
    stats.push({ label: "Свободно", value: `${availGb.toFixed(1)} GB` });
  }
  if (pct !== null) {
    tipParts.push(`${Math.round(pct)}%`);
    details.push({ label: "Заполнение", value: `${Math.round(pct)} %` });
    stats.push({
      label: "Заполнение",
      value: `${Math.round(pct)} %`,
      tone: pct >= 90 ? "hot" : pct >= 80 ? "warn" : "normal",
    });
    bars.push({
      label: "Физическая ОЗУ",
      value:
        usedGb !== null && totalGb !== null
          ? `${usedGb.toFixed(1)} / ${totalGb.toFixed(1)} GB`
          : `${Math.round(pct)} %`,
      percent: pct,
      accent: "#a78bfa",
    });
  }
  if (totalGb !== null) {
    stats.push({ label: "Объём ОЗУ", value: `${totalGb.toFixed(1)} GB` });
  }
  if (virtUsedGb !== null && virtTotalGb !== null) {
    stats.push({
      label: "Виртуальная",
      value: `${virtUsedGb.toFixed(1)} GB`,
      sub: `из ${virtTotalGb.toFixed(1)} GB`,
    });
    if (virtPct !== null) {
      bars.push({
        label: "Файл подкачки / Вирт.",
        value: `${virtUsedGb.toFixed(1)} / ${virtTotalGb.toFixed(1)} GB`,
        percent: virtPct,
        accent: "#818cf8",
      });
    }
  }
  if (virtAvailGb !== null) {
    stats.push({
      label: "Вирт. свободно",
      value: `${virtAvailGb.toFixed(1)} GB`,
    });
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
    stats,
    bars: bars.length > 0 ? bars : undefined,
    sessionRange: buildRange(load, (v) => `${Math.round(v)}%`),
    tooltip: tipParts.length > 0 ? `Память: ${tipParts.join(" · ")}` : "Память: нет данных датчиков",
    graphValue: pct ?? 0,
    graphMax: 100,
    available,
  };
}

function extractDisk(hardware: HwNode[]): DockLoadMetric {
  const storageNodes = hardware.filter((n) => n.hardwareType === "Storage");
  let totalThroughput = 0;
  let readThroughput = 0;
  let writeThroughput = 0;
  let hasThroughput = false;
  let hasReadWrite = false;
  let maxActivity: number | null = null;
  let maxTemp: number | null = null;
  let maxUsedSpace: number | null = null;
  const bars: DockLoadBar[] = [];

  for (const node of storageNodes) {
    for (const s of node.sensors) {
      const val = finite(s.value);
      if (val === null) continue;
      const name = s.name.toLowerCase();
      if (s.sensorType === "Throughput") {
        const clean = Math.max(0, val);
        totalThroughput += clean;
        hasThroughput = true;
        if (name.includes("read")) {
          readThroughput += clean;
          hasReadWrite = true;
        } else if (name.includes("write")) {
          writeThroughput += clean;
          hasReadWrite = true;
        }
      } else if (
        s.sensorType === "Load" &&
        (name.includes("total activity") ||
          name.includes("read activity") ||
          name.includes("write activity"))
      ) {
        maxActivity = maxActivity === null ? val : Math.max(maxActivity, val);
      } else if (s.sensorType === "Load" && name.includes("used space")) {
        maxUsedSpace = maxUsedSpace === null ? val : Math.max(maxUsedSpace, val);
        if (bars.length < 2) {
          bars.push({
            label: node.name || "Накопитель",
            value: `${Math.round(val)} %`,
            percent: val,
            accent: "#f59e0b",
          });
        }
      } else if (s.sensorType === "Temperature") {
        maxTemp = maxTemp === null ? val : Math.max(maxTemp, val);
      }
    }
  }

  const available =
    hasThroughput || maxActivity !== null || maxTemp !== null || maxUsedSpace !== null;
  const rate = formatRate(totalThroughput);
  const readFmt = formatRate(readThroughput);
  const writeFmt = formatRate(writeThroughput);
  const primary = hasThroughput
    ? rate.value
    : maxActivity !== null
      ? `${Math.round(maxActivity)}`
      : maxUsedSpace !== null
        ? `${Math.round(maxUsedSpace)}`
        : maxTemp !== null
          ? `${Math.round(maxTemp)}`
          : "—";
  const unit = hasThroughput
    ? rate.unit
    : maxActivity !== null || maxUsedSpace !== null
      ? "%"
      : maxTemp !== null
        ? "°C"
        : undefined;
  const subline =
    hasThroughput && maxActivity !== null
      ? `Акт. ${Math.round(maxActivity)}%`
      : hasThroughput && maxTemp !== null
        ? `${Math.round(maxTemp)}°`
        : !hasThroughput && maxActivity === null && maxUsedSpace !== null
          ? maxTemp !== null
            ? `Занято · ${Math.round(maxTemp)}°`
            : "Занято"
          : "";

  const tipParts: string[] = [];
  const details: Array<{ label: string; value: string }> = [];
  const stats: DockLoadStatTile[] = [];
  if (hasThroughput) {
    tipParts.push(`${rate.value} ${rate.unit}`);
    details.push({ label: "Скорость", value: `${rate.value} ${rate.unit}` });
    if (hasReadWrite) {
      stats.push({ label: "Чтение", value: `${readFmt.value} ${readFmt.unit}` });
      stats.push({ label: "Запись", value: `${writeFmt.value} ${writeFmt.unit}` });
    } else {
      stats.push({ label: "Скорость", value: `${rate.value} ${rate.unit}` });
    }
  }
  if (maxActivity !== null) {
    tipParts.push(`Активен ${Math.round(maxActivity)}%`);
    details.push({ label: "Активность", value: `${Math.round(maxActivity)} %` });
    stats.push({
      label: "Активность",
      value: `${Math.round(maxActivity)} %`,
      tone: maxActivity >= 90 ? "warn" : "normal",
    });
  }
  if (maxTemp !== null) {
    tipParts.push(`${Math.round(maxTemp)} °C`);
    details.push({ label: "Температура", value: `${Math.round(maxTemp)} °C` });
    stats.push({
      label: "Температура",
      value: `${Math.round(maxTemp)} °C`,
      tone: tempTone(maxTemp, 58, 70),
    });
  }
  if (maxUsedSpace !== null) {
    tipParts.push(`Занято ${Math.round(maxUsedSpace)}%`);
    details.push({ label: "Занято", value: `${Math.round(maxUsedSpace)} %` });
  }
  if (storageNodes.length > 1) {
    stats.push({ label: "Накопители", value: `${storageNodes.length} шт.` });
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
    stats,
    bars: bars.length > 0 ? bars : undefined,
    tooltip: tipParts.length > 0 ? `Диск: ${tipParts.join(" · ")}` : "Диск: нет данных датчиков",
    graphValue: hasThroughput ? totalThroughput : maxActivity ?? maxUsedSpace ?? 0,
    graphMax: hasThroughput ? null : 100,
    available,
  };
}

function extractNet(hardware: HwNode[]): DockLoadMetric {
  const netNodes = hardware.filter((n) => n.hardwareType === "Network");
  let down = 0;
  let up = 0;
  let dataDownGb = 0;
  let dataUpGb = 0;
  let hasData = false;
  let netUtil: number | null = null;
  let hasNet = false;

  for (const node of netNodes) {
    for (const s of node.sensors) {
      const val = finite(s.value);
      if (val === null) continue;
      const name = s.name.toLowerCase();
      if (s.sensorType === "Throughput") {
        if (name.includes("download")) {
          down += Math.max(0, val);
          hasNet = true;
        } else if (name.includes("upload")) {
          up += Math.max(0, val);
          hasNet = true;
        }
      } else if (s.sensorType === "Data") {
        if (name.includes("downloaded")) {
          dataDownGb += Math.max(0, val);
          hasData = true;
        } else if (name.includes("uploaded")) {
          dataUpGb += Math.max(0, val);
          hasData = true;
        }
      } else if (s.sensorType === "Load" && name.includes("utilization")) {
        netUtil = netUtil === null ? val : Math.max(netUtil, val);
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

  const stats: DockLoadStatTile[] = [];
  if (hasNet) {
    stats.push({ label: "Загрузка ↓", value: `${downFmt.value} ${downFmt.unit}` });
    stats.push({ label: "Отдача ↑", value: `${upFmt.value} ${upFmt.unit}` });
  }
  if (hasData) {
    stats.push({ label: "Скачано", value: formatDataGb(dataDownGb) });
    stats.push({ label: "Отдано", value: formatDataGb(dataUpGb) });
  }
  if (netUtil !== null) {
    stats.push({ label: "Канал", value: `${netUtil.toFixed(1)} %` });
  }

  return {
    id: "net",
    label: "Сеть",
    accent: "#34d399",
    deviceName: netNodes[0]?.name,
    primary: hasNet ? totalFmt.value : "—",
    unit: hasNet ? totalFmt.unit : undefined,
    subline: hasNet ? `↓${downFmt.compact} ↑${upFmt.compact}` : "",
    details,
    stats,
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
  const hotSpot = findSensor(gpuNodes, "Temperature", [(n) => n.includes("hot spot")]);
  const power = findSensor(gpuNodes, "Power", [
    (n) => n.includes("package") || n.includes("total") || n.includes("board"),
    () => true,
  ]);
  const coreClock = findSensor(gpuNodes, "Clock", [
    (n) => n === "gpu core",
    (n) => n.includes("core"),
  ]);
  const memClock = findSensor(gpuNodes, "Clock", [
    (n) => n === "gpu memory",
    (n) => n.includes("memory"),
  ]);
  const fanRpm = findSensor(gpuNodes, "Fan", [
    (n) => n.includes("gpu"),
    () => true,
  ]);
  const fanCtrl = findSensor(gpuNodes, "Control", [
    (n) => n.includes("gpu"),
    () => true,
  ]);
  const vramUsedSensor =
    findSensor(gpuNodes, "SmallData", [
      (n) => n === "gpu memory used",
      (n) => n.includes("memory used") && !n.includes("d3d"),
    ]) ??
    findSensor(gpuNodes, "Data", [
      (n) => n === "gpu memory used",
      (n) => n.includes("memory used") && !n.includes("d3d"),
    ]);
  const vramTotalSensor =
    findSensor(gpuNodes, "SmallData", [
      (n) => n === "gpu memory total",
      (n) => n.includes("memory total"),
    ]) ??
    findSensor(gpuNodes, "Data", [
      (n) => n === "gpu memory total",
      (n) => n.includes("memory total"),
    ]);

  const loadVal = finite(load?.value);
  const tempVal = finite(temp?.value);
  const tempMax = finite(temp?.max);
  const hotSpotVal = finite(hotSpot?.value);
  const powerVal = finite(power?.value);
  const powerMax = finite(power?.max);
  const coreClockVal = finite(coreClock?.value);
  const memClockVal = finite(memClock?.value);
  const fanRpmVal = finite(fanRpm?.value);
  const fanCtrlVal = finite(fanCtrl?.value);
  const vramUsedGb = sensorGb(vramUsedSensor);
  const vramTotalGb = sensorGb(vramTotalSensor);
  const available = loadVal !== null || tempVal !== null || powerVal !== null;

  const subParts: string[] = [];
  if (tempVal !== null) subParts.push(`${Math.round(tempVal)}°`);
  if (powerVal !== null) subParts.push(`${Math.round(powerVal)}W`);

  const tipParts: string[] = [];
  const details: Array<{ label: string; value: string }> = [];
  const stats: DockLoadStatTile[] = [];
  const bars: DockLoadBar[] = [];

  if (loadVal !== null) {
    tipParts.push(`Загрузка ${Math.round(loadVal)}%`);
    details.push({ label: "Загрузка", value: `${Math.round(loadVal)} %` });
  }
  if (tempVal !== null) {
    const t = `${tempVal.toFixed(1)} °C`;
    tipParts.push(t);
    details.push({ label: "Температура", value: t });
    stats.push({
      label: "Температура",
      value: t,
      sub:
        hotSpotVal !== null
          ? `Hot Spot ${hotSpotVal.toFixed(0)}°`
          : tempMax !== null && tempMax - tempVal >= 1.5
            ? `макс ${tempMax.toFixed(0)}°`
            : undefined,
      tone: tempTone(tempVal, 74, 84),
    });
  }
  if (powerVal !== null) {
    const p = `${powerVal.toFixed(1)} W`;
    tipParts.push(p);
    details.push({ label: "Мощность", value: p });
    stats.push({
      label: "Мощность",
      value: p,
      sub:
        powerMax !== null && powerMax - powerVal >= 3 ? `макс ${powerMax.toFixed(0)} W` : undefined,
    });
  }
  if (coreClockVal !== null && coreClockVal > 0) {
    stats.push({
      label: "Частота ядра",
      value: `${Math.round(coreClockVal)} MHz`,
      sub: memClockVal && memClockVal > 0 ? `память ${Math.round(memClockVal)} MHz` : undefined,
    });
  } else if (memClockVal !== null && memClockVal > 0) {
    stats.push({ label: "Частота памяти", value: `${Math.round(memClockVal)} MHz` });
  }
  if (fanRpmVal !== null) {
    stats.push({
      label: "Вентилятор",
      value: fanRpmVal > 0 ? `${Math.round(fanRpmVal)} RPM` : "Пассив",
      sub: fanCtrlVal !== null ? `${Math.round(fanCtrlVal)} %` : undefined,
    });
  } else if (fanCtrlVal !== null) {
    stats.push({ label: "Вентилятор", value: `${Math.round(fanCtrlVal)} %` });
  }
  if (vramUsedGb !== null && vramTotalGb !== null && vramTotalGb > 0) {
    const vramPct = Math.max(0, Math.min(100, (vramUsedGb / vramTotalGb) * 100));
    bars.push({
      label: "Видеопамять (VRAM)",
      value: `${vramUsedGb.toFixed(1)} / ${vramTotalGb.toFixed(1)} GB`,
      percent: vramPct,
      accent: "#f472b6",
    });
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
    stats,
    bars: bars.length > 0 ? bars : undefined,
    sessionRange: buildRange(load, (v) => `${Math.round(v)}%`),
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
    subline: "55° · 104W",
    details: [
      { label: "Загрузка", value: "46 %" },
      { label: "Частота", value: "5.48 GHz" },
      { label: "Температура", value: "55.0 °C" },
      { label: "Мощность", value: "104.0 W" },
    ],
    stats: [
      { label: "Температура", value: "55.0 °C", sub: "макс 68°", tone: "normal" },
      { label: "Частота", value: "5.48 GHz", sub: "ср. 4.82 GHz" },
      { label: "Мощность", value: "104.0 W", sub: "макс 165 W" },
      { label: "Напряжение", value: "1.245 V" },
      { label: "Пик ядра", value: "74 %", sub: "20 потоков" },
      { label: "Кулер CPU", value: "1180 RPM" },
    ],
    cores: [42, 68, 51, 74, 38, 49, 61, 45, 22, 18, 31, 27, 19, 25, 33, 21],
    sessionRange: { min: "8%", avg: "31%", max: "84%" },
    tooltip: "CPU: Загрузка 46% · 5.48 GHz · 55 °C · 104 W",
    graphValue: 46,
    graphMax: 100,
    available: true,
  },
  {
    id: "ram",
    label: "ОЗУ",
    accent: "#a78bfa",
    deviceName: "DDR5 Dual Channel",
    primary: "22.7",
    unit: "GB",
    subline: "71%",
    details: [
      { label: "Использовано", value: "22.7 / 31.8 GB" },
      { label: "Свободно", value: "9.1 GB" },
      { label: "Заполнение", value: "71 %" },
    ],
    stats: [
      { label: "Использовано", value: "22.7 GB", sub: "из 31.8 GB" },
      { label: "Свободно", value: "9.1 GB" },
      { label: "Заполнение", value: "71 %", tone: "normal" },
      { label: "Объём ОЗУ", value: "31.8 GB" },
      { label: "Виртуальная", value: "28.4 GB", sub: "из 47.8 GB" },
      { label: "Вирт. свободно", value: "19.4 GB" },
    ],
    bars: [
      { label: "Физическая ОЗУ", value: "22.7 / 31.8 GB", percent: 71, accent: "#a78bfa" },
      { label: "Файл подкачки / Вирт.", value: "28.4 / 47.8 GB", percent: 59, accent: "#818cf8" },
    ],
    sessionRange: { min: "58%", avg: "69%", max: "76%" },
    tooltip: "Память: 22.7 / 31.8 GB · 71%",
    graphValue: 71,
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
    stats: [
      { label: "Чтение", value: "3.8 MB/s" },
      { label: "Запись", value: "1.1 MB/s" },
      { label: "Активность", value: "1 %", tone: "normal" },
      { label: "Температура", value: "41 °C", tone: "normal" },
    ],
    bars: [{ label: "NVMe SSD", value: "64 %", percent: 64, accent: "#f59e0b" }],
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
    stats: [
      { label: "Загрузка ↓", value: "16 KB/s" },
      { label: "Отдача ↑", value: "15 KB/s" },
      { label: "Скачано", value: "4.2 GB" },
      { label: "Отдано", value: "640 MB" },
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
    primary: "39",
    unit: "%",
    subline: "36° · 64W",
    details: [
      { label: "Загрузка", value: "39 %" },
      { label: "Температура", value: "36.0 °C" },
      { label: "Мощность", value: "64.0 W" },
    ],
    stats: [
      { label: "Температура", value: "36.0 °C", sub: "Hot Spot 45°", tone: "normal" },
      { label: "Мощность", value: "64.0 W", sub: "макс 285 W" },
      { label: "Частота ядра", value: "2565 MHz", sub: "память 11500 MHz" },
      { label: "Вентилятор", value: "Пассив", sub: "0 %" },
    ],
    bars: [{ label: "Видеопамять (VRAM)", value: "5.4 / 16.0 GB", percent: 34, accent: "#f472b6" }],
    sessionRange: { min: "4%", avg: "31%", max: "92%" },
    tooltip: "GPU: Загрузка 39% · 36 °C · 64 W",
    graphValue: 39,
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
