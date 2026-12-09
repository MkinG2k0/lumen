import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

import { api, desktop } from "@shared/api";
import type { MachineStats } from "@shared/model/types";

export const emptyStats: MachineStats = {
  cpu: 0,
  cpuName: "",
  cpuTemp: null,
  cpuWatts: null,
  cpuMhz: 0,
  cores: [],
  coreKinds: [],
  memUsed: 0,
  memTotal: 0,
  gpuName: "",
  gpuLoad: null,
  gpuTemp: null,
  gpuWatts: null,
  gpuMemUsed: 0,
  gpuMemTotal: 0,
  gpuMhz: 0,
  netRxBps: 0,
  netTxBps: 0,
  netName: "",
  netIp: "",
  disks: [],
  uptimeSecs: 0,
  nodeMem: 0,
  nodeTop: [],
  cpuTop: [],
  ramTop: [],
  gpuTop: [],
};

function hitsSame(a: MachineStats["cpuTop"], b: MachineStats["cpuTop"]) {
  return (
    a.length === b.length &&
    a.every(
      (hit, index) =>
        hit.name === b[index]?.name &&
        hit.cpu === b[index]?.cpu &&
        hit.memory === b[index]?.memory &&
        hit.gpu === b[index]?.gpu &&
        hit.gpuMem === b[index]?.gpuMem,
    )
  );
}

function disksSame(a: NonNullable<MachineStats["disks"]>, b: NonNullable<MachineStats["disks"]>) {
  return (
    a.length === b.length &&
    a.every(
      (disk, index) =>
        disk.mount === b[index]?.mount &&
        disk.used === b[index]?.used &&
        disk.total === b[index]?.total &&
        (disk.load ?? 0) === (b[index]?.load ?? 0) &&
        (disk.readBps ?? 0) === (b[index]?.readBps ?? 0) &&
        (disk.writeBps ?? 0) === (b[index]?.writeBps ?? 0),
    )
  );
}

export function statsNearlySame(a: MachineStats, b: MachineStats) {
  return (
    a.cpu === b.cpu &&
    a.cpuName === b.cpuName &&
    a.cpuTemp === b.cpuTemp &&
    a.cpuWatts === b.cpuWatts &&
    a.cpuMhz === b.cpuMhz &&
    a.memUsed === b.memUsed &&
    a.memTotal === b.memTotal &&
    a.gpuLoad === b.gpuLoad &&
    a.gpuTemp === b.gpuTemp &&
    a.gpuWatts === b.gpuWatts &&
    a.gpuMemUsed === b.gpuMemUsed &&
    a.gpuMhz === b.gpuMhz &&
    (a.netRxBps ?? 0) === (b.netRxBps ?? 0) &&
    (a.netTxBps ?? 0) === (b.netTxBps ?? 0) &&
    (a.netName ?? "") === (b.netName ?? "") &&
    (a.netIp ?? "") === (b.netIp ?? "") &&
    disksSame(a.disks ?? [], b.disks ?? []) &&
    a.uptimeSecs === b.uptimeSecs &&
    a.gpuName === b.gpuName &&
    a.cores.length === b.cores.length &&
    a.cores.every((value, index) => value === b.cores[index]) &&
    a.nodeMem === b.nodeMem &&
    hitsSame(a.nodeTop, b.nodeTop) &&
    hitsSame(a.cpuTop, b.cpuTop) &&
    hitsSame(a.ramTop, b.ramTop) &&
    hitsSame(a.gpuTop, b.gpuTop)
  );
}

function useStats(read: () => Promise<MachineStats | null>) {
  const [stats, setStats] = useState<MachineStats>(emptyStats);
  useEffect(() => {
    let alive = true;
    let stop = () => {};
    void read()
      .then((value) => {
        if (alive) setStats(value ?? emptyStats);
      })
      .catch(() => {
        if (alive) setStats(emptyStats);
      });
    if (desktop()) {
      void listen<MachineStats>("stats-tick", (event) => {
        setStats((prev) => (statsNearlySame(prev, event.payload) ? prev : event.payload));
      }).then((unlisten) => {
        if (!alive) unlisten();
        else stop = unlisten;
      });
    }
    return () => {
      alive = false;
      stop();
    };
  }, [read]);
  return stats;
}

/** Снимок для чужих экранов: пустые цифры, если нагрузка выключена. */
export function useStatsSnapshot() {
  return useStats(api.statsSnapshot);
}

/** Живая нагрузка. Вызывается только из смонтированного экрана фичи. */
export function useMachineStats() {
  return useStats(api.stats);
}
