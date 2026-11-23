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
    return <p className="px-1 pt-6 text-[13px] text-muted">Ищу устройства…</p>;
  }
  if (devices.length === 0) {
    return (
      <div className="flex flex-col gap-2 px-1 pt-4">
        <p className="text-[13px] text-ink">Устройств с зарядом не видно</p>
        <p className="text-[12px] leading-relaxed text-faint">
          Подключи MX Master или наушники Logitech. Мышь — HID++, PRO X 2 — Centurion, обычные
          Bluetooth-наушники — как в параметрах Windows.
        </p>
      </div>
    );
  }
  return (
    <div className="flex flex-col gap-4 px-1 pt-1">
      {devices.map((device) => (
        <DeviceRow key={device.id} device={device} onRemove={onRemove} />
      ))}
    </div>
  );
}

function DeviceRow({
  device,
  onRemove,
}: {
  device: DeviceBattery;
  onRemove: (id: string) => void;
}) {
  const percent = device.percent;
  const offline = !device.connected;
  return (
    <section className={`rounded-xl border border-line px-3 py-3${offline ? " opacity-70" : ""}`}>
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <p className="truncate text-[14px] text-ink">{device.name}</p>
          <p className="mt-1 text-[11px] text-faint">
            {kindLabel(device.kind)}
            {device.charging ? " · зарядка" : ""}
            {" · "}
            {offline ? "отключено" : sourceLabel(device.source)}
          </p>
        </div>
        <div className="flex shrink-0 items-start gap-2">
          <p className="font-mono text-[22px] leading-none text-ink">
            {percent == null ? "—" : `${percent}`}
            {percent != null && <span className="text-[12px] text-muted">%</span>}
          </p>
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
      {percent != null && (
        <div className="meter mt-3">
          <i
            style={{
              width: `${percent}%`,
              background: offline ? "#52525b" : percentTone(percent),
            }}
          />
        </div>
      )}
    </section>
  );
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
  return source === "logitech" ? "Logitech" : "Bluetooth";
}

function percentTone(percent: number) {
  if (percent <= 15) return "#f87171";
  if (percent <= 30) return "#fbbf24";
  return "#e4e4e7";
}
