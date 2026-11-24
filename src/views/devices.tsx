import type { CSSProperties } from "react";

import { TrashIcon } from "../icons";
import type { DeviceBattery } from "../types";

export function DevicesView({
  devices,
  busy,
  onRemove,
}: {
  devices: DeviceBattery[];
  busy: boolean;
  onRemove: (id: string) => void;
}) {
  if (busy && devices.length === 0) {
    return <p className="empty">Ищу устройства…</p>;
  }
  if (devices.length === 0) {
    return (
      <div className="view-stack">
        <section className="surface is-quiet">
          <p className="empty-title">Устройств с зарядом не видно</p>
          <p className="empty-copy">
            Подключи MX Master, Logitech или AirPods. Мышь — HID++, PRO X 2 — Centurion; AirPods —
            BLE-реклама как в MagicPods (L / R / кейс).
          </p>
        </section>
      </div>
    );
  }

  return (
    <div className="device-list">
      {devices.map((device, index) => (
        <DeviceRow
          key={device.id}
          device={device}
          onRemove={onRemove}
          style={{ animationDelay: `${index * 40}ms` }}
        />
      ))}
    </div>
  );
}

function DeviceRow({
  device,
  onRemove,
  style,
}: {
  device: DeviceBattery;
  onRemove: (id: string) => void;
  style?: CSSProperties;
}) {
  const percent = device.percent;
  const offline = !device.connected;
  const parts = earParts(device);
  const low = !offline && percent != null && percent <= 15;
  const tone = offline ? "offline" : low ? "low" : percent != null && percent <= 30 ? "mid" : "ok";

  return (
    <section
      className={`device-row${offline ? " is-offline" : ""}${low ? " is-low" : ""}`}
      style={style}
    >
      <div className="device-head">
        <div className={`device-glyph tone-${tone}`} aria-hidden="true">
          <KindIcon kind={device.kind} />
        </div>
        <div className="device-copy min-w-0 flex-1">
          <p className="device-name truncate">{device.name}</p>
          <p className="device-meta">
            <span>{kindLabel(device.kind)}</span>
            {device.charging && <span className="device-chip is-charge">зарядка</span>}
            {offline ? (
              <span className="device-chip is-off">отключено</span>
            ) : (
              <span className="text-faint">{sourceLabel(device.source)}</span>
            )}
            {low && <span className="device-chip is-warn">низкий заряд</span>}
          </p>
        </div>
        <div className="device-aside">
          {!parts && (
            <p className={`device-pct tone-${tone}`}>
              {percent == null ? "—" : percent}
              {percent != null && <span>%</span>}
            </p>
          )}
          <div className="device-action">
            {offline && (
              <button
                type="button"
                className="icon-btn"
                title="Удалить"
                aria-label="Удалить"
                onClick={() => onRemove(device.id)}
              >
                <TrashIcon />
              </button>
            )}
          </div>
        </div>
      </div>

      {parts ? (
        <div className="device-parts">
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
              <div key={part.label} className="device-part">
                <div className="device-part-top">
                  <span className="device-part-label">{part.label}</span>
                  <span className={`device-part-pct tone-${partTone}`}>
                    {part.percent == null ? "—" : `${part.percent}%`}
                  </span>
                </div>
                <div className="meter device-meter">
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
      ) : (
        percent != null && (
          <div className="meter device-meter">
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

function KindIcon({ kind }: { kind: string }) {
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
