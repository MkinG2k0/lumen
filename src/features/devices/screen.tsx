import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

import { api, desktop } from "@shared/api";
import { readUpsLive, subscribeUps } from "@shared/lib/ups-history";
import type { DeviceBattery, UpsStatus } from "@shared/model/types";
import { DevicesView } from "./view";

export function DevicesScreen({ onToast }: { onToast: (text: string) => void }) {
  const [devices, setDevices] = useState<DeviceBattery[]>([]);
  const [ups, setUps] = useState<DeviceBattery | null>(null);
  const [busy, setBusy] = useState(false);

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
    };
    setBusy(true);
    load();
    const id = window.setInterval(load, 60_000);
    if (desktop()) {
      const keep = (unlisten: () => void) => {
        if (!alive) unlisten();
        else stops.push(unlisten);
      };
      void listen<DeviceBattery[]>("devices-updated", (event) => {
        if (!alive) return;
        setDevices(event.payload);
        setBusy(false);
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

  const shown = ups ? [ups, ...devices.filter((device) => device.id !== ups.id)] : devices;

  return (
    <DevicesView
      devices={shown}
      busy={busy}
      onRemove={(id) => {
        void api
          .removeDevice(id)
          .then(setDevices)
          .catch((reason: unknown) => {
            onToast(reason instanceof Error ? reason.message : "Не удалилось");
          });
      }}
    />
  );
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
