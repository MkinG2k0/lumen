import type { BambuSnapshot } from "@shared/api/bambu";

const STATE: Record<string, string> = {
  idle: "Ожидание", prep: "Подготовка", run: "Печатает", pause: "Пауза",
  done: "Завершено", fail: "Ошибка печати", unknown: "Неизвестный статус",
};
export function stateLabel(value: string) { return STATE[value] ?? "Статус не получен"; }

export function duration(minutes: number | null) {
  if (minutes === null) return "—";
  const hours = Math.floor(minutes / 60);
  return hours ? `${hours} ч ${minutes % 60} мин` : `${minutes} мин`;
}
export function printEstimate(snapshot: BambuSnapshot, now: number) {
  const p = freshPrint(snapshot, now);
  if (!p || p.state !== "run" || p.left === null || p.leftUpdatedAt == null) return null;
  const stamp = p.leftUpdatedAt + p.left * 60_000;
  if (stamp <= now || !Number.isFinite(stamp) || stamp > 8.64e15 || p.leftUpdatedAt > now) return null;
  return {
    remainingMinutes: Math.ceil((stamp - now) / 60_000),
    clock: new Date(stamp).toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" }),
  };
}
export function freshPrint(snapshot: BambuSnapshot, now: number) {
  return snapshot.connection === "online" && snapshot.updatedAt !== null &&
    now - snapshot.updatedAt < 35_000 ? snapshot.print : null;
}
export function trayActive(id: number | null, unit: number | null, slot: number, empty: boolean | null) {
  if (id === null || id === 255 || empty === true) return false;
  return unit === null ? id === 254 : id === unit * 4 + slot && id !== 254;
}
export function speedLabel(level: number | null) {
  return level === 1 ? "Тихий" : level === 2 ? "Стандартный" :
    level === 3 ? "Спорт" : level === 4 ? "Максимальный" : "—";
}
