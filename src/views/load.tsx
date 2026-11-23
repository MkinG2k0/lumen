import { formatBytes, percent } from "../lib/format";
import type { MachineStats } from "../types";

export function LoadView({ stats }: { stats: MachineStats }) {
  if (stats.memTotal === 0) {
    return <p className="px-1 pt-6 text-[13px] text-muted">Считаю нагрузку…</p>;
  }
  const hours = Math.floor(stats.uptimeSecs / 3600);
  const minutes = Math.floor((stats.uptimeSecs % 3600) / 60);
  return (
    <div className="flex flex-col gap-5 px-1 pt-1">
      <section>
        <p className="text-[12px] text-faint">Процессор</p>
        <p className="stat mt-1">
          {Math.round(stats.cpu)}
          <span>%</span>
        </p>
        <div className="mt-3 grid grid-cols-3 gap-2">
          <Cell label="температура" value={degrees(stats.cpuTemp)} />
          <Cell label="мощность" value={watts(stats.cpuWatts)} />
          <Cell label="частота" value={gigahertz(stats.cpuMhz)} />
        </div>
        {stats.cores.length > 0 && (
          <div className="mt-3">
            <p className="mb-1.5 text-[11px] text-faint">Занятость логических процессоров</p>
            <div className="flex flex-wrap gap-1">
              {stats.cores.map((load, index) => (
                <div
                  key={index}
                  title={`${index}: ${Math.round(load)}%`}
                  className="flex h-7 w-2.5 items-end overflow-hidden rounded-sm bg-[#222226]"
                >
                  <i className="block w-full bg-[#e4e4e7]" style={{ height: `${Math.max(4, Math.min(100, load))}%` }} />
                </div>
              ))}
            </div>
          </div>
        )}
      </section>

      <section>
        <Meter
          label="Память"
          value={percent(stats.memUsed, stats.memTotal)}
          text={`${formatBytes(stats.memUsed)} из ${formatBytes(stats.memTotal)}`}
        />
      </section>

      <section>
        <p className="text-[12px] text-faint">Видеокарта</p>
        <p className="mt-1 truncate text-[14px]">{stats.gpuName || "Не найдена"}</p>
        {stats.gpuLoad != null && (
          <>
            <p className="stat mt-2 text-[40px]">
              {Math.round(stats.gpuLoad)}
              <span>%</span>
            </p>
            <div className="mt-3 grid grid-cols-3 gap-2">
              <Cell label="температура" value={degrees(stats.gpuTemp)} />
              <Cell label="мощность" value={watts(stats.gpuWatts)} />
              <Cell label="частота" value={megahertz(stats.gpuMhz)} />
            </div>
            <div className="mt-3">
              <Meter
                label="Память видеокарты"
                value={percent(stats.gpuMemUsed, stats.gpuMemTotal)}
                text={`${formatBytes(stats.gpuMemUsed)} из ${formatBytes(stats.gpuMemTotal)}`}
              />
            </div>
          </>
        )}
      </section>

      <p className="text-[12px] text-faint">
        Система работает {hours} ч {minutes} мин
      </p>
    </div>
  );
}

function Meter({ label, value, text }: { label: string; value: number; text: string }) {
  return (
    <div>
      <div className="mb-1.5 flex justify-between gap-3 text-[12px]">
        <span>{label}</span>
        <span className="truncate font-mono text-muted">{text}</span>
      </div>
      <div className="meter">
        <i style={{ width: `${value}%` }} />
      </div>
    </div>
  );
}

function Cell({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-xl border border-line px-2 py-2">
      <div className="text-[11px] text-faint">{label}</div>
      <div className="mt-1 font-mono text-[12px] text-ink">{value}</div>
    </div>
  );
}

function degrees(value: number | null) {
  return value == null ? "—" : `${Math.round(value)} °C`;
}

function watts(value: number | null) {
  return value == null ? "—" : `${value.toFixed(1).replace(".", ",")} Вт`;
}

function gigahertz(mhz: number) {
  if (mhz <= 0) return "—";
  return `${(mhz / 1000).toFixed(2).replace(".", ",")} ГГц`;
}

function megahertz(mhz: number) {
  if (mhz <= 0) return "—";
  return `${mhz} МГц`;
}
