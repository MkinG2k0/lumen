import type { UpsStatus } from "@shared/model/types";

/** Как WinNUT, если battery.runtime нет: ёмкость по умолчанию 7 А·ч. */
const DEFAULT_CAPACITY_AH = 7;

export function remainingSeconds(status: UpsStatus): number | null {
  const reported = status.runtimeSeconds;
  if (reported != null && reported > 0 && reported < 86_400) {
    return Math.floor(reported);
  }
  return estimateWinNutSeconds(status);
}

export function formatRuntime(seconds: number): string {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const rest = seconds % 60;
  return `${hours}:${String(minutes).padStart(2, "0")}:${String(rest).padStart(2, "0")}`;
}

export function estimateWinNutSeconds(status: UpsStatus): number | null {
  const output = status.outputVoltage;
  const voltage = status.voltage;
  const load = status.load;
  if (output == null || voltage == null || load == null) return null;
  if (output <= 0 || voltage <= 0) return null;
  const usedLoad = load === 0 ? 0.1 : load;
  const divider = powerDivider(usedLoad);
  const current = (output * usedLoad) / (voltage * 100);
  if (current <= 0) return null;
  const capacity = status.capacityAh != null && status.capacityAh > 0 ? status.capacityAh : DEFAULT_CAPACITY_AH;
  const seconds = Math.floor(
    (capacity * 0.6 * status.charge * (1 - divider) * 3600) / (current * 100),
  );
  if (!Number.isFinite(seconds) || seconds < 0) return null;
  return seconds;
}

function powerDivider(load: number) {
  if (load >= 76 && load <= 100) return 0.4;
  if (load >= 51 && load <= 75) return 0.3;
  return 0.5;
}
