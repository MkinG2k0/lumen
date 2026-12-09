import { useEffect, useState, type CSSProperties } from "react";

import { TrashIcon } from "@shared/ui";
import { batteryCaption, readBatterySamples, subscribeBatterySamples, type BatterySample } from "@shared/lib/battery-forecast";
import type { DeviceBattery } from "@shared/model/types";

export function DevicesView({
  devices,
  busy,
  onRemove,
  onSelect,
}: {
  devices: DeviceBattery[];
  busy: boolean;
  onRemove: (id: string) => void;
  onSelect?: (id: string) => void;
}) {
  const samples = useBatterySamples();
  if (busy && devices.length === 0) {
    return <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">Ищу устройства…</p>;
  }
  if (devices.length === 0) {
    return (
      <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
        <section className="rounded-[14px] border border-line bg-[color-mix(in_srgb,var(--color-void)_70%,var(--color-surface))] p-3">
          <p className="m-0 mb-1.5 text-[13px] text-ink">Устройств с зарядом не видно</p>
          <p className="m-0 text-[12px] leading-[1.55] text-faint">
            Подключи беспроводную мышь, гарнитуру Logitech или AirPods. Для мышей и гарнитур
            читается HID++/Centurion, для AirPods — BLE-реклама (L / R / кейс).
          </p>
        </section>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      {devices.map((device, index) => (
        <DeviceRow
          key={device.id}
          device={device}
          samples={samples}
          onRemove={onRemove}
          onSelect={onSelect}
          style={{ animationDelay: `${index * 40}ms` }}
        />
      ))}
    </div>
  );
}

function DeviceRow({
  device,
  samples,
  onRemove,
  onSelect,
  style,
}: {
  device: DeviceBattery;
  samples: BatterySample[];
  onRemove: (id: string) => void;
  onSelect?: (id: string) => void;
  style?: CSSProperties;
}) {
  const percent = device.percent;
  const caption = device.kind === "ups" ? null : batteryCaption(device, samples);
  const offline = !device.connected;
  const parts = earParts(device);
  const low = !offline && (device.source === "low" || (percent != null && percent <= 15));
  const tone = offline ? "offline" : low ? "low" : percent != null && percent <= 30 ? "mid" : "ok";

  return (
    <section
      className={[
        "animate-[device-in_280ms_cubic-bezier(0.16,1,0.3,1)_both] rounded-[14px] border px-3 pt-3 pb-[11px]",
        onSelect ? "cursor-pointer" : "",
        offline
          ? "bg-[color-mix(in_srgb,var(--color-void)_70%,var(--color-surface))]"
          : "bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)]",
        low ? "border-[color-mix(in_srgb,var(--color-warn)_28%,transparent)]" : "border-line",
      ]
        .filter(Boolean)
        .join(" ")}
      style={style}
      onClick={() => onSelect?.(device.id)}
    >
      <div className="flex items-start gap-2.5">
        <div className={["inline-flex size-[34px] shrink-0 items-center justify-center rounded-[10px] border bg-gradient-to-b from-soft-btn to-glyph shadow-[inset_0_1px_0_var(--color-sheen)]", tone === "low" ? "border-[color-mix(in_srgb,var(--color-warn)_35%,transparent)] text-warn-soft" : tone === "mid" ? "border-glyph-edge text-mid" : tone === "offline" ? "border-glyph-edge text-faint opacity-[0.85]" : "border-glyph-edge text-muted"].join(" ")} aria-hidden="true">
          <KindIcon kind={device.kind} />
        </div>
        <div className="min-w-0 flex-1">
          <p className="m-0 text-[13.5px] leading-[1.25] font-[520] tracking-[-0.01em] text-ink truncate">{device.name}</p>
          <p className="mt-1 flex flex-wrap items-center gap-1.5 text-[11px] leading-[1.3] text-faint">
            <span>{kindLabel(device.kind)}</span>
            {device.charging && <span className="inline-flex items-center rounded-full bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] px-[7px] py-px text-[10px] tracking-[0.01em] text-signal">зарядка</span>}
            {offline ? (
              <span className="inline-flex items-center rounded-full bg-[var(--color-hover)] px-[7px] py-px text-[10px] tracking-[0.01em] text-muted">отключено</span>
            ) : (
              <span className="text-faint">{sourceLabel(device.source)}</span>
            )}
            {low && <span className="inline-flex items-center rounded-full bg-[color-mix(in_srgb,var(--color-warn)_12%,transparent)] px-[7px] py-px text-[10px] tracking-[0.01em] text-warn-soft">низкий заряд</span>}
          </p>
        </div>
        <div className="flex min-h-7 shrink-0 items-start gap-0.5">
          {!parts && (
            <div className="flex min-w-[3.1rem] flex-col items-end gap-1">
              <p className={["m-0 text-right font-mono text-[22px] font-[420] leading-none tracking-[-0.04em] tabular-nums", tone === "low" ? "text-warn" : tone === "mid" ? "text-mid" : tone === "offline" ? "text-muted" : "text-ink"].join(" ")}>
                {percent == null ? "—" : percent}
                {percent != null && <span className="ml-[0.5em] text-[11px] font-[450] tracking-normal text-faint">%</span>}
              </p>
              <ForecastNote text={caption} />
            </div>
          )}
          <div className="flex size-[26px] items-center justify-center">
            {offline && (
              <button
                type="button"
                className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
                title="Удалить"
                aria-label="Удалить"
                onClick={(event) => {
                  event.stopPropagation();
                  onRemove(device.id);
                }}
              >
                <TrashIcon />
              </button>
            )}
          </div>
        </div>
      </div>

      {parts ? (
        <div className="mt-[11px] flex flex-col gap-1.5">
          <div className="grid grid-cols-3 gap-2">
          {parts.map((part) => {
            const partTone =
              offline || part.percent == null
                ? "offline"
                : part.percent <= 15
                  ? "low"
                  : part.percent <= 30
                    ? "mid"
                    : "ok";
            return (
              <div key={part.label} className="min-w-0">
                <div className="mb-[5px] flex items-baseline justify-between gap-1">
                  <span className="text-[10px] tracking-[0.02em] text-faint uppercase">{part.label}</span>
                  <span className={["font-mono text-[11px] tabular-nums", partTone === "low" ? "text-warn" : partTone === "mid" ? "text-mid" : partTone === "offline" ? "text-muted" : "text-ink"].join(" ")}>
                    {part.percent == null ? "—" : `${part.percent}\u00a0%`}
                  </span>
                </div>
                <div className="meter">
                  <i
                    style={{
                      width:
                        part.percent == null
                          ? "0%"
                          : `max(6px, ${part.percent}%)`,
                      background: meterFill(part.percent, offline),
                    }}
                  />
                </div>
              </div>
            );
          })}
          </div>
          <ForecastNote text={caption} />
        </div>
      ) : (
        percent != null && (
          <div className="meter mt-[11px]">
            <i
              style={{
                width: `max(6px, ${percent}%)`,
                background: meterFill(percent, offline),
              }}
            />
          </div>
        )
      )}
    </section>
  );
}

function ForecastNote({ text }: { text: string | null }) {
  if (!text) return null;
  return (
    <p className="m-0 text-right font-mono text-[10px] leading-none font-[450] tracking-normal whitespace-nowrap text-faint tabular-nums">
      {text}
    </p>
  );
}

function useBatterySamples() {
  const [samples, setSamples] = useState(readBatterySamples);
  useEffect(() => {
    setSamples(readBatterySamples());
    return subscribeBatterySamples(() => setSamples(readBatterySamples()));
  }, []);
  return samples;
}

function KindIcon({ kind }: { kind: string }) {
  if (kind === "ups") {
    return (
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round">
        <rect x="7" y="7" width="10" height="14" rx="2" />
        <path d="M10 7V4h4v3" />
        <path d="M12 11v4" />
        <path d="M10 13h4" />
      </svg>
    );
  }
  if (kind === "mouse") {
    return (
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round">
        <rect x="7" y="3" width="10" height="18" rx="5" />
        <path d="M12 3v6" />
        <path d="M7 9h10" />
      </svg>
    );
  }
  if (kind === "headset") {
    return (
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round">
        <path d="M4 13a8 8 0 0 1 16 0" />
        <path d="M4 13v4a2 2 0 0 0 2 2h1v-7H6a2 2 0 0 0-2 2z" />
        <path d="M20 13v4a2 2 0 0 1-2 2h-1v-7h1a2 2 0 0 1 2 2z" />
      </svg>
    );
  }
  if (kind === "earbuds") {
    return (
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round">
        <path d="M7 10a3 3 0 1 0 0-6 3 3 0 0 0 0 6z" />
        <path d="M7 10v8" />
        <path d="M17 10a3 3 0 1 0 0-6 3 3 0 0 0 0 6z" />
        <path d="M17 10v5a2 2 0 0 1-2 2h-1" />
      </svg>
    );
  }
  if (kind === "keyboard") {
    return (
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round">
        <rect x="2" y="6" width="20" height="12" rx="2" />
        <path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M8 14h8" />
      </svg>
    );
  }
  if (kind === "gamepad") {
    return (
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round">
        <path d="M6 11h4M8 9v4" />
        <path d="M15 12h.01M17.5 10h.01" />
        <path d="M2 12c0-2.5 1.5-5 5-5h10c3.5 0 5 2.5 5 5s-1 5-3.5 5c-1.2 0-1.8-.6-2.7-1.5L14 14H10l-1.8 1.5C7.3 16.4 6.7 17 5.5 17 3 17 2 14.5 2 12z" />
      </svg>
    );
  }
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round">
      <rect x="6" y="7" width="12" height="12" rx="2" />
      <path d="M10 7V5a2 2 0 0 1 4 0v2" />
      <path d="M10 12h4" />
    </svg>
  );
}

function earParts(device: DeviceBattery) {
  const hasParts =
    device.leftPercent != null || device.rightPercent != null || device.casePercent != null;
  if (!hasParts) return null;
  return [
    { label: "L", percent: device.leftPercent ?? null },
    { label: "R", percent: device.rightPercent ?? null },
    { label: "кейс", percent: device.casePercent ?? null },
  ];
}

function kindLabel(kind: string) {
  switch (kind) {
    case "ups":
      return "ИБП";
    case "mouse":
      return "мышь";
    case "headset":
      return "наушники";
    case "earbuds":
      return "вкладыши";
    case "keyboard":
      return "клавиатура";
    case "gamepad":
      return "геймпад";
    default:
      return "устройство";
  }
}

function sourceLabel(source: string) {
  if (source === "mains") return "от сети";
  if (source === "battery" || source === "low") return "от батареи";
  if (source === "logitech") return "Logitech";
  if (source === "airpods") return "AirPods BLE";
  return "Bluetooth";
}

function meterFill(percent: number | null, offline: boolean) {
  if (offline || percent == null) {
    return "color-mix(in srgb, var(--color-faint) 55%, var(--color-meter))";
  }
  if (percent <= 15) return "var(--color-warn)";
  if (percent <= 30) return "var(--color-mid)";
  return "linear-gradient(90deg, color-mix(in srgb, var(--color-meter-fill) 72%, var(--color-muted)), var(--color-meter-fill))";
}
