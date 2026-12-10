import type {
  FanControlEntry,
  FanControlFile,
  FanCurveConfig,
  FanCustomSensorConfig,
  FanCustomSensorLive,
  FanTempSourceRef,
  HwMonSnapshot,
} from "@shared/model/types";

export type TempSourceOption = {
  id: string;
  label: string;
  group: string;
  temp: number | null;
  refObj: FanTempSourceRef;
};

export function parseCurvePoints(points: string[]): [number, number][] {
  const out: [number, number][] = [];
  for (const row of points) {
    const idx = row.indexOf(",");
    if (idx === -1) continue;
    const t = Number.parseFloat(row.slice(0, idx));
    const p = Number.parseFloat(row.slice(idx + 1));
    if (Number.isFinite(t) && Number.isFinite(p)) {
      out.push([t, Math.max(0, Math.min(100, p))]);
    }
  }
  out.sort((a, b) => a[0] - b[0]);
  return out;
}

export function formatCurvePoints(points: [number, number][]): string[] {
  return [...points]
    .sort((a, b) => a[0] - b[0])
    .map(([t, p]) => `${Number(t.toFixed(2))},${Number(Math.max(0, Math.min(100, p)).toFixed(2))}`);
}

export function evaluateCurveLocal(curve: FanCurveConfig, temp: number): number {
  const pts = parseCurvePoints(curve.Points ?? []);
  let raw = 0;
  if (pts.length > 0) {
    if (temp <= pts[0][0]) {
      raw = pts[0][1];
    } else if (temp >= pts[pts.length - 1][0]) {
      raw = pts[pts.length - 1][1];
    } else {
      raw = pts[0][1];
      for (let i = 0; i < pts.length - 1; i++) {
        const [t0, p0] = pts[i];
        const [t1, p1] = pts[i + 1];
        if (temp >= t0 && temp <= t1) {
          if (curve.CommandMode === 1) {
            raw = p0;
          } else {
            const span = Math.max(t1 - t0, 0.0001);
            const frac = Math.max(0, Math.min(1, (temp - t0) / span));
            raw = p0 + (p1 - p0) * frac;
          }
          break;
        }
      }
    }
  } else {
    const minSpd = curve.MinimumFanSpeed ?? 0;
    const maxSpd = curve.MaximumFanSpeed ?? 100;
    const span = Math.max(curve.MaximumTemperature - curve.MinimumTemperature, 0.0001);
    const frac = Math.max(0, Math.min(1, (temp - curve.MinimumTemperature) / span));
    raw = minSpd + (maxSpd - minSpd) * frac;
  }
  const cap = curve.MaximumCommand ?? 100;
  return Math.max(0, Math.min(cap, raw));
}

export function displayName(entry: { Name: string; NickName?: string | null }): string {
  const nick = entry.NickName?.trim();
  return nick && nick.length > 0 ? nick : entry.Name;
}

export function buildTempSourceOptions(
  hwSnap: HwMonSnapshot,
  customSensors: FanCustomSensorConfig[],
  customLive: FanCustomSensorLive[],
): TempSourceOption[] {
  const out: TempSourceOption[] = [];
  for (const cs of customSensors) {
    const live = customLive.find(
      (l) => l.identifier.toLowerCase() === cs.Identifier.toLowerCase() || l.name === cs.Name,
    );
    out.push({
      id: cs.Identifier || cs.Name,
      label: cs.Name,
      group: "Пользовательские",
      temp: live?.value ?? null,
      refObj: {
        Identifier: cs.Identifier,
        IsHidden: cs.IsHidden,
        Name: cs.Name,
        SelectedTempSource: cs.SelectedTempSource ?? null,
        SelectedTime: cs.SelectedTime ?? null,
      },
    });
  }

  for (const hw of hwSnap.hardware) {
    for (const s of hw.sensors) {
      if (s.sensorType !== "Temperature") continue;
      out.push({
        id: s.id,
        label: `${s.name} · ${hw.name}`,
        group: hw.name,
        temp: s.value,
        refObj: {
          Identifier: s.id,
          IsHidden: s.defaultHidden,
          Name: s.name,
          NickName: s.name,
        },
      });
    }
  }
  return out;
}

export function resolveTempSourceLabel(
  src: FanTempSourceRef | null | undefined,
  options: TempSourceOption[],
): string {
  if (!src) return "Не выбран";
  const found = options.find(
    (opt) =>
      opt.id.toLowerCase() === src.Identifier.toLowerCase() ||
      (src.Identifier.startsWith("NVApiWrapper/") && opt.id === "/gpu-nvidia/0/temperature/0"),
  );
  if (found) {
    const t = found.temp != null ? `${Math.round(found.temp)} °C · ` : "";
    return `${t}${found.label}`;
  }
  return src.NickName || src.Name || src.Identifier;
}

export function makeDefaultCurve(name: string, source?: FanTempSourceRef | null): FanCurveConfig {
  return {
    CommandMode: 0,
    HysteresisConfig: {
      HysteresisValueDown: 2,
      HysteresisValueUp: 2,
      IgnoreHysteresisAtLimits: true,
      ResponseTimeDown: 1,
      ResponseTimeUp: 1,
    },
    IsHidden: false,
    MaximumCommand: 100,
    MaximumTemperature: 85,
    MinimumTemperature: 35,
    Name: name,
    Points: ["35,20", "55,35", "70,60", "85,90"],
    SelectedTempSource: source ?? null,
  };
}

export function makeDefaultTimeAverage(
  name: string,
  source?: FanTempSourceRef | null,
): FanCustomSensorConfig {
  return {
    Identifier: `Time/${name}`,
    IsHidden: false,
    Name: name,
    SelectedTempSource: source ?? null,
    SelectedTime: 10,
  };
}

export function updateControlInConfig(
  cfg: FanControlFile,
  identifier: string,
  updater: (ctrl: FanControlEntry) => FanControlEntry,
): FanControlFile {
  return {
    ...cfg,
    Main: {
      ...cfg.Main,
      Controls: cfg.Main.Controls.map((c) =>
        c.Identifier.toLowerCase() === identifier.toLowerCase() ? updater(c) : c,
      ),
    },
  };
}
