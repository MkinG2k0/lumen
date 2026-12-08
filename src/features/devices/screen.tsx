import { listen } from "@tauri-apps/api/event";
import { useEffect, useMemo, useState } from "react";

import { api, desktop } from "@shared/api";
import { readUpsLive, subscribeUps } from "@shared/lib/ups-history";
import type { DeviceBattery, UpsStatus } from "@shared/model/types";
import type { ConflictingApp, PeripheralInfo } from "@shared/model/peripherals";
import { DeviceDetail } from "./detail";
import { DevicesView } from "./view";

type Tab = "all" | "mouse" | "keyboard" | "headset" | "other";

const TABS: { id: Tab; label: string }[] = [
  { id: "all", label: "Все" },
  { id: "mouse", label: "Мыши" },
  { id: "keyboard", label: "Клавиатуры" },
  { id: "headset", label: "Гарнитуры" },
  { id: "other", label: "Другое" },
];

function tabOf(kind: string): Tab {
  if (kind === "mouse") return "mouse";
  if (kind === "keyboard") return "keyboard";
  if (kind === "headset" || kind === "earbuds") return "headset";
  return "other";
}

export function DevicesScreen({ onToast }: { onToast: (text: string) => void }) {
  const [devices, setDevices] = useState<DeviceBattery[]>([]);
  const [peripherals, setPeripherals] = useState<PeripheralInfo[]>([]);
  const [conflicts, setConflicts] = useState<ConflictingApp[]>([]);
  const [ups, setUps] = useState<DeviceBattery | null>(null);
  const [busy, setBusy] = useState(false);
  const [tab, setTab] = useState<Tab>("all");
  const [selected, setSelected] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    const stops: Array<() => void> = [];
    const load = () => {
      void api
        .devices()
        .then((list) => {
          if (alive) setDevices(list);
        })
        .catch(() => undefined);
      void api
        .peripherals()
        .then((list) => {
          if (alive) setPeripherals(list);
        })
        .catch(() => undefined);
    };
    setBusy(true);
    load();
    void api.peripheralConflicts().then((list) => alive && setConflicts(list)).catch(() => undefined);
    const id = window.setInterval(load, 10_000);
    if (desktop()) {
      const keep = (unlisten: () => void) => {
        if (!alive) unlisten();
        else stops.push(unlisten);
      };
      void listen<DeviceBattery[]>("devices-updated", (event) => {
        if (!alive) return;
        setDevices(event.payload);
        setBusy(false);
        void api.peripherals().then((list) => alive && setPeripherals(list)).catch(() => undefined);
      }).then(keep);
      void listen<boolean>("devices-scanning", (event) => {
        if (alive) setBusy(Boolean(event.payload));
      }).then(keep);
    }
    return () => {
      alive = false;
      window.clearInterval(id);
      stops.forEach((unlisten) => unlisten());
    };
  }, []);

  useEffect(() => {
    const apply = () => {
      const status = readUpsLive();
      setUps(status ? upsCard(status) : null);
    };
    apply();
    return subscribeUps(apply);
  }, []);

  const shown = useMemo(() => {
    const all = ups ? [ups, ...devices.filter((device) => device.id !== ups.id)] : devices;
    return tab === "all" ? all : all.filter((device) => tabOf(device.kind) === tab);
  }, [devices, ups, tab]);

  const detail = selected
    ? peripherals.find((p) => p.id === selected || p.legacyIds.includes(selected)) ??
      fallbackPeripheral(devices.find((d) => d.id === selected))
    : undefined;

  if (detail) {
    return <DeviceDetail info={detail} onBack={() => setSelected(null)} onToast={onToast} />;
  }

  return (
    <div className="flex flex-col gap-2">
      {conflicts.length > 0 && (
        <p className="m-0 rounded-[10px] border border-line px-3 py-2 text-[12px] leading-relaxed text-warn-soft">
          Запущено: {conflicts.map((c) => c.name).join(", ")}. Они перехватывают устройства — закройте их
          (Quit в трее), иначе жесты и настройки Lumen могут не работать.
        </p>
      )}
      <div className="flex flex-wrap gap-1.5 px-0.5">
        {TABS.map((item) => (
          <button
            key={item.id}
            type="button"
            aria-pressed={tab === item.id}
            className={`rounded-full border px-3 py-1 text-[12px] transition-colors ${
              tab === item.id
                ? "border-glyph-edge bg-[var(--color-hover-strong)] text-ink"
                : "border-transparent text-muted hover:bg-[var(--color-hover)] hover:text-ink"
            }`}
            onClick={() => setTab(item.id)}
          >
            {item.label}
          </button>
        ))}
      </div>
      <DevicesView
        devices={shown}
        busy={busy}
        onSelect={(id) => {
          if (id === "ups-exegate") {
            onToast("ИБП настраивается на вкладке ИБП");
            return;
          }
          setSelected(id);
        }}
        onRemove={(id) => {
          void api
            .removeDevice(id)
            .then(setDevices)
            .catch((reason: unknown) => {
              onToast(reason instanceof Error ? reason.message : "Не удалилось");
            });
        }}
      />
    </div>
  );
}

function fallbackPeripheral(device: DeviceBattery | undefined): PeripheralInfo | undefined {
  if (!device) return undefined;
  const kind =
    device.kind === "mouse" ||
    device.kind === "keyboard" ||
    device.kind === "headset" ||
    device.kind === "earbuds" ||
    device.kind === "gamepad" ||
    device.kind === "ups"
      ? device.kind
      : "other";
  return {
    id: device.id,
    legacyIds: [],
    name: device.name,
    kind,
    transport: device.source,
    features: [],
    capabilities: {
      battery: device.percent != null || device.leftPercent != null,
      hiResWheel: false,
      sidetone: false,
      autoSleep: false,
      micMuteStatus: false,
      readOnly: kind === "keyboard" || kind === "earbuds",
    },
    telemetry: {
      percent: device.percent,
      charging: device.charging,
      connected: device.connected,
      wirelessActive: device.connected,
      leftPercent: device.leftPercent,
      rightPercent: device.rightPercent,
      casePercent: device.casePercent,
    },
  };
}

function upsCard(status: UpsStatus): DeviceBattery {
  return {
    id: "ups-exegate",
    name: status.model.trim() || "SpecialPro Smart LLB-2000",
    kind: "ups",
    percent: status.charge,
    charging: false,
    source: status.lowBattery ? "low" : status.onBattery ? "battery" : "mains",
    connected: true,
  };
}
