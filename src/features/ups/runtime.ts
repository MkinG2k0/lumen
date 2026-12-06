import type { UpsStatus } from "@shared/model/types";

/** Если battery.capacity не задан, берём стандартные 7 А·ч. */
const DEFAULT_CAPACITY_AH = 7;
const INVERTER_EFFICIENCY = 0.85;
const IDLE_WATTS = 15;
const PEUKERT_EXPONENT = 1.2;
const USABLE_FRACTION = 0.9;

export function remainingSeconds(status: UpsStatus): number | null {
  const reported = status.runtimeSeconds;
  if (reported != null && reported > 0 && reported < 86_400) {
    return Math.floor(reported);
  }
  return estimatePeukertSeconds(status) ?? estimateWinNutSeconds(status);
}

export function formatRuntime(seconds: number): string {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const rest = seconds % 60;
  return `${hours}:${String(minutes).padStart(2, "0")}:${String(rest).padStart(2, "0")}`;
}

export function estimatePeukertSeconds(status: UpsStatus): number | null {
  const watts = resolveWatts(status);
  const nominalV = resolveNominalBatteryVoltage(status);
  if (watts == null || nominalV == null) return null;

  const capacityAh =
    status.capacityAh != null && status.capacityAh > 0 ? status.capacityAh : DEFAULT_CAPACITY_AH;
  const dcPower = (watts + IDLE_WATTS) / INVERTER_EFFICIENCY;
  const current = dcPower / nominalV;
  if (!Number.isFinite(current) || current <= 0) return null;

  const i20 = capacityAh / 20;
  const fullHours = 20 * Math.pow(i20 / current, PEUKERT_EXPONENT);
  const soc = Math.min(100, Math.max(0, status.charge)) / 100;
  const seconds = Math.floor(fullHours * 3600 * USABLE_FRACTION * soc);
  if (!Number.isFinite(seconds) || seconds < 0) return null;
  return seconds;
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

function resolveWatts(status: UpsStatus): number | null {
  if (status.watts != null && Number.isFinite(status.watts) && status.watts >= 0) {
    return status.watts;
  }
  if (
    status.load != null &&
    Number.isFinite(status.load) &&
    status.load >= 0 &&
    status.realpowerNominal != null &&
    Number.isFinite(status.realpowerNominal) &&
    status.realpowerNominal > 0
  ) {
    return (status.load * status.realpowerNominal) / 100;
  }
  return null;
}

function resolveNominalBatteryVoltage(status: UpsStatus): number | null {
  if (
    status.batteryVoltageNominal != null &&
    Number.isFinite(status.batteryVoltageNominal) &&
    status.batteryVoltageNominal > 0
  ) {
    return status.batteryVoltageNominal;
  }
  const voltage = status.voltage;
  if (voltage == null || !Number.isFinite(voltage) || voltage <= 0) return null;
  if (voltage >= 40) return 48;
  if (voltage >= 20) return 24;
  return 12;
}

function powerDivider(load: number) {
  if (load >= 76 && load <= 100) return 0.4;
  if (load >= 51 && load <= 75) return 0.3;
  return 0.5;
}
