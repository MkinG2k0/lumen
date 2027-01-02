import type { PhonePanelTelemetry, PhonePanelTheme, PhonePanelWidget } from "@shared/model/types";

function fmtRate(bps: number): string {
  if (bps >= 1024 * 1024) return `${(bps / (1024 * 1024)).toFixed(1)} МБ/с`;
  if (bps >= 1024) return `${Math.round(bps / 1024)} КБ/с`;
  return `${Math.round(bps)} Б/с`;
}

function Spark({
  points,
  color,
  fixedMax,
  minPeak,
  compact = false,
}: {
  points: readonly number[];
  color: string;
  fixedMax?: number;
  minPeak?: number;
  compact?: boolean;
}) {
  const arr = points.length >= 2 ? points : points.length === 1 ? [points[0], points[0]] : [0, 0];
  const w = 160;
  const h = 40;
  const pad = 3;
  const peak = Math.max(0, ...arr);
  const maxVal =
    fixedMax && minPeak
      ? Math.min(fixedMax, Math.max(minPeak, peak * 1.25))
      : fixedMax ?? Math.max(minPeak ?? 1, peak * 1.15);
  const coords = arr
    .map((v, i) => {
      const x = (i / (arr.length - 1)) * w;
      const y = h - pad - (Math.max(0, Math.min(maxVal, v)) / maxVal) * (h - pad * 2);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
  return (
    <svg
      className={compact ? "h-3.5 w-full shrink-0" : "h-6 w-full shrink-0"}
      viewBox={`0 0 ${w} ${h}`}
      preserveAspectRatio="none"
    >
      <line x1="0" y1={h - 1} x2={w} y2={h - 1} stroke="rgba(255,255,255,0.08)" strokeWidth={1} />
      <polygon points={`0,${h} ${coords} ${w},${h}`} fill={color} fillOpacity={0.16} />
      <polyline
        points={coords}
        fill="none"
        stroke={color}
        strokeWidth={2}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function PhoneWidgetPreview({
  widget,
  theme,
  telemetry,
  compact = false,
}: {
  widget: PhonePanelWidget;
  theme: PhonePanelTheme;
  telemetry: PhonePanelTelemetry;
  compact?: boolean;
}) {
  const accent = widget.accent || theme.accent || "#22d3ee";
  const opts = widget.opts;
  const sys = telemetry.system;
  const fps = telemetry.fps;
  const med = telemetry.media;
  const aud = telemetry.audio;

  const headText = widget.title || widget.kind.toUpperCase();

  const header = opts.showLabel ? (
    <div
      className="flex items-center justify-between gap-1 text-[9px] font-semibold uppercase tracking-[0.06em]"
      style={{ color: theme.muted }}
    >
      <span className="truncate">{headText}</span>
      {widget.kind === "fps" && fps.process ? (
        <span
          className="max-w-[60%] truncate rounded-full px-1.5 py-px text-[8px] font-medium normal-case tracking-normal"
          style={{ background: "rgba(255,255,255,0.07)", color: theme.ink }}
        >
          {fps.process}
        </span>
      ) : null}
    </div>
  ) : null;

  const valClass = compact
    ? "font-bold leading-none tracking-tight text-[15px] tabular-nums"
    : "font-bold leading-none tracking-tight text-[22px] tabular-nums";

  const subClass = "truncate text-[9.5px] tabular-nums";

  switch (widget.kind) {
    case "fps": {
      const val = Math.round(fps.fps || 0);
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-1">
          {header}
          <div className={compact ? "text-[20px] font-bold leading-none tabular-nums" : "text-[34px] font-bold leading-none tracking-tight tabular-nums"} style={{ color: accent }}>
            {val > 0 ? val : "—"}
            <span className="ml-1 text-[0.38em] font-medium" style={{ color: theme.muted }}>
              FPS
            </span>
          </div>
          {opts.showGraph ? (
            <Spark
              points={fps.frametimeHistory.length > 2 ? fps.frametimeHistory : fps.fpsHistory}
              color={accent}
              compact={compact}
            />
          ) : null}
          <div className={subClass} style={{ color: theme.muted }}>
            AVG <strong style={{ color: theme.ink }}>{Math.round(fps.avgFps)}</strong>
            {opts.showLows ? (
              <>
                {" · "}1% <strong style={{ color: theme.ink }}>{Math.round(fps.low1Fps)}</strong>
                {" · "}
                {fps.frametimeMs.toFixed(1)}ms
              </>
            ) : null}
          </div>
        </div>
      );
    }

    case "cpu": {
      const pct = Math.round(sys.cpu || 0);
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-1">
          {header}
          <div className={valClass} style={{ color: theme.ink }}>
            {pct}
            <span className="ml-0.5 text-[0.45em]" style={{ color: theme.muted }}>
              %
            </span>
          </div>
          {opts.showGraph ? (
            <Spark points={sys.cpuHistory} color={accent} fixedMax={100} minPeak={25} compact={compact} />
          ) : null}
          {!compact && opts.showCores && sys.cores.length > 0 ? (
            <div className={`grid items-end gap-[2px] ${opts.showGraph ? "h-2.5" : "h-5"}`} style={{ gridTemplateColumns: `repeat(${Math.min(16, sys.cores.length)}, minmax(0, 1fr))` }}>
              {sys.cores.slice(0, 16).map((c, idx) => (
                <div key={idx} className="flex h-full items-end overflow-hidden rounded-[2px] bg-white/10">
                  <div className="w-full rounded-[2px]" style={{ height: `${Math.max(8, Math.min(100, Math.round(c)))}%`, background: accent }} />
                </div>
              ))}
            </div>
          ) : null}
          {!opts.showGraph && !opts.showCores ? (
            <div className="h-1 w-full overflow-hidden rounded-full bg-white/10">
              <div className="h-full rounded-full" style={{ width: `${pct}%`, background: accent }} />
            </div>
          ) : null}
          {opts.showSub ? (
            <div className={subClass} style={{ color: theme.muted }}>
              {opts.showTemp && sys.cpuTemp != null ? `${Math.round(sys.cpuTemp)}°C` : ""}
              {opts.showWatts && sys.cpuWatts != null ? ` · ${Math.round(sys.cpuWatts)}W` : ""}
            </div>
          ) : null}
        </div>
      );
    }

    case "gpu": {
      const pct = sys.gpuLoad != null ? Math.round(sys.gpuLoad) : null;
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-1">
          {header}
          <div className={valClass} style={{ color: theme.ink }}>
            {pct != null ? pct : "—"}
            <span className="ml-0.5 text-[0.45em]" style={{ color: theme.muted }}>
              %
            </span>
          </div>
          {opts.showGraph ? (
            <Spark points={sys.gpuHistory} color={accent} fixedMax={100} minPeak={25} compact={compact} />
          ) : (
            <div className="h-1 w-full overflow-hidden rounded-full bg-white/10">
              <div className="h-full rounded-full" style={{ width: `${pct ?? 0}%`, background: accent }} />
            </div>
          )}
          {opts.showSub ? (
            <div className={subClass} style={{ color: theme.muted }}>
              {opts.showTemp && sys.gpuTemp != null ? `${Math.round(sys.gpuTemp)}°C` : ""}
              {opts.showWatts && sys.gpuWatts != null ? ` · ${Math.round(sys.gpuWatts)}W` : ""}
            </div>
          ) : null}
        </div>
      );
    }

    case "ram": {
      const pct = Math.round(sys.memPct || 0);
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-1">
          {header}
          <div className={valClass} style={{ color: theme.ink }}>
            {pct}
            <span className="ml-0.5 text-[0.45em]" style={{ color: theme.muted }}>
              %
            </span>
          </div>
          {opts.showGraph ? (
            <Spark points={sys.ramHistory} color={accent} fixedMax={100} minPeak={25} compact={compact} />
          ) : (
            <div className="h-1 w-full overflow-hidden rounded-full bg-white/10">
              <div className="h-full rounded-full" style={{ width: `${pct}%`, background: accent }} />
            </div>
          )}
          {opts.showSub ? (
            <div className={subClass} style={{ color: theme.muted }}>
              {sys.memUsedGb.toFixed(1)} / {sys.memTotalGb.toFixed(0)} ГБ
            </div>
          ) : null}
        </div>
      );
    }

    case "vram": {
      const pct = Math.round(sys.vramPct || 0);
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-1">
          {header}
          <div className={valClass} style={{ color: theme.ink }}>
            {pct}
            <span className="ml-0.5 text-[0.45em]" style={{ color: theme.muted }}>
              %
            </span>
          </div>
          <div className="h-1 w-full overflow-hidden rounded-full bg-white/10">
            <div className="h-full rounded-full" style={{ width: `${pct}%`, background: accent }} />
          </div>
          <div className={subClass} style={{ color: theme.muted }}>
            {sys.vramUsedGb.toFixed(1)} / {sys.vramTotalGb.toFixed(0)} ГБ
          </div>
        </div>
      );
    }

    case "network":
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-1">
          {header}
          <div className="flex flex-wrap items-baseline gap-2 text-[12px] font-semibold tabular-nums" style={{ color: theme.ink }}>
            <span>↓ {fmtRate(sys.netRxBps)}</span>
            <span style={{ color: theme.muted }}>↑ {fmtRate(sys.netTxBps)}</span>
          </div>
          {opts.showGraph ? <Spark points={sys.netHistory} color={accent} compact={compact} /> : null}
        </div>
      );

    case "media":
      return (
        <div className="flex h-full min-h-0 items-center gap-2.5">
          {opts.showArt ? (
            <div
              className="flex aspect-square h-full max-h-[48px] shrink-0 items-center justify-center overflow-hidden rounded-lg text-[14px]"
              style={{ background: "rgba(255,255,255,0.07)", color: theme.muted }}
            >
              {med.thumbnail ? (
                <img src={med.thumbnail} alt="" className="size-full object-cover" />
              ) : (
                "♪"
              )}
            </div>
          ) : null}
          <div className="flex min-w-0 flex-1 flex-col justify-center gap-0.5">
            <div className="truncate text-[8.5px] uppercase tracking-[0.06em]" style={{ color: theme.muted }}>
              {med.appName || widget.title || "Медиа"}
            </div>
            <div className="truncate text-[12px] font-semibold" style={{ color: theme.ink }}>
              {med.active ? med.title || "Без названия" : "Ничего не играет"}
            </div>
            <div className="truncate text-[10px]" style={{ color: theme.muted }}>
              {med.active ? med.artist || "—" : "Плеер ПК"}
            </div>
          </div>
          {opts.showControls && !compact ? (
            <div className="flex shrink-0 items-center gap-1">
              <span className="inline-flex size-6 items-center justify-center rounded-full bg-white/10 text-[10px]">
                ⏮
              </span>
              <span
                className="inline-flex size-7 items-center justify-center rounded-full text-[11px] font-bold text-black"
                style={{ background: accent }}
              >
                {med.status === "playing" ? "❚❚" : "▶"}
              </span>
              <span className="inline-flex size-6 items-center justify-center rounded-full bg-white/10 text-[10px]">
                ⏭
              </span>
            </div>
          ) : null}
        </div>
      );

    case "volume":
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-1">
          {header}
          <div className="flex items-center justify-between gap-1">
            <span className={valClass} style={{ color: theme.ink }}>
              {aud.masterMuted ? "MUTE" : `${aud.masterVolume}%`}
            </span>
            <span className="rounded-md bg-white/10 px-1.5 py-0.5 text-[9px]">
              {aud.micMuted ? "🎙✕" : "🔊"}
            </span>
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/10">
            <div
              className="h-full rounded-full"
              style={{ width: `${aud.masterMuted ? 0 : aud.masterVolume}%`, background: accent }}
            />
          </div>
        </div>
      );

    case "clock": {
      const now = new Date();
      const hh = String(now.getHours()).padStart(2, "0");
      const mm = String(now.getMinutes()).padStart(2, "0");
      const ss = String(now.getSeconds()).padStart(2, "0");
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-0.5">
          {header}
          <div className={compact ? "text-[18px] font-bold leading-none tabular-nums" : "text-[28px] font-bold leading-none tabular-nums"} style={{ color: theme.ink }}>
            {hh}:{mm}
            {opts.showSeconds ? (
              <span className="text-[0.45em]" style={{ color: theme.muted }}>
                :{ss}
              </span>
            ) : null}
          </div>
          {opts.showDate ? (
            <div className={subClass} style={{ color: theme.muted }}>
              {now.toLocaleDateString("ru-RU", { weekday: "short", day: "numeric", month: "short" })}
            </div>
          ) : null}
        </div>
      );
    }

    case "weather":
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-1">
          {header}
          <div className={valClass} style={{ color: theme.ink }}>
            {telemetry.weather.temp != null ? `${Math.round(telemetry.weather.temp)}°` : "—"}
          </div>
          <div className={subClass} style={{ color: theme.muted }}>
            {telemetry.weather.available
              ? `${telemetry.weather.city} · ${telemetry.weather.condition}`
              : "Погода"}
          </div>
        </div>
      );

    case "disks":
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-1">
          {header}
          <div className="flex flex-col gap-1 overflow-hidden">
            {(sys.disks.length ? sys.disks : [{ mount: "C:", name: "SSD", pct: 45, usedGb: 400, totalGb: 900 }])
              .slice(0, 2)
              .map((d) => (
                <div key={d.mount}>
                  <div className="flex justify-between text-[9px]" style={{ color: theme.ink }}>
                    <span>{d.mount}</span>
                    <span style={{ color: theme.muted }}>{Math.round(d.pct)}%</span>
                  </div>
                  <div className="mt-0.5 h-1 rounded-full bg-white/10">
                    <div className="h-full rounded-full" style={{ width: `${d.pct}%`, background: accent }} />
                  </div>
                </div>
              ))}
          </div>
        </div>
      );

    case "top_procs":
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-1">
          {header}
          <div className="flex flex-col gap-0.5 overflow-hidden text-[9.5px]">
            {(sys.topProcs.length ? sys.topProcs : [{ name: "Lumen.exe", cpu: 3, memMb: 120 }])
              .slice(0, 3)
              .map((p) => (
                <div key={p.name} className="flex justify-between gap-1">
                  <span className="truncate" style={{ color: theme.ink }}>
                    {p.name}
                  </span>
                  <span className="shrink-0 tabular-nums" style={{ color: theme.muted }}>
                    {p.cpu.toFixed(0)}%
                  </span>
                </div>
              ))}
          </div>
        </div>
      );

    case "devices":
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-1">
          {header}
          <div className="flex flex-col gap-1 overflow-hidden text-[9.5px]">
            {(telemetry.devices.length ? telemetry.devices : [{ name: "Мышь", level: 80, charging: false }])
              .slice(0, 2)
              .map((d) => (
                <div key={d.name} className="flex justify-between gap-1">
                  <span className="truncate" style={{ color: theme.ink }}>
                    {d.name}
                  </span>
                  <span className="shrink-0 tabular-nums" style={{ color: accent }}>
                    {d.level}%
                  </span>
                </div>
              ))}
          </div>
        </div>
      );

    case "prayer":
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-1">
          {header}
          <div className={valClass} style={{ color: theme.ink }}>
            {telemetry.prayer.nextTime || "—"}
          </div>
          <div className={subClass} style={{ color: theme.muted }}>
            {telemetry.prayer.nextName || "Намаз"} · {telemetry.prayer.remaining}
          </div>
        </div>
      );

    case "ups":
      return (
        <div className="flex h-full min-h-0 flex-col justify-between gap-1">
          {header}
          <div className={valClass} style={{ color: theme.ink }}>
            {telemetry.ups.battery != null ? `${Math.round(telemetry.ups.battery)}%` : "—"}
          </div>
          <div className={subClass} style={{ color: theme.muted }}>
            {telemetry.ups.status || "ИБП"}
          </div>
        </div>
      );

    case "text":
    default:
      return (
        <div className="flex h-full min-h-0 flex-col justify-center">
          {header}
          <div className="truncate text-[13px] font-semibold" style={{ color: theme.ink }}>
            {opts.customText || widget.title || "Lumen"}
          </div>
        </div>
      );
  }
}
