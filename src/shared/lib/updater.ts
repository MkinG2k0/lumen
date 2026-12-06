export type UpdatePhase =
  | "idle"
  | "checking"
  | "up-to-date"
  | "available"
  | "downloading"
  | "error";

export type UpdateProgress = {
  downloaded: number;
  total: number | null;
};

export function updatePercent(progress: UpdateProgress | null): number | null {
  if (!progress || progress.total == null || progress.total <= 0) return null;
  const pct = Math.round((progress.downloaded / progress.total) * 100);
  return Math.max(0, Math.min(100, pct));
}

export function formatUpdateBytes(bytes: number): string {
  const safe = Math.max(0, bytes);
  if (safe >= 1024 * 1024) {
    return `${(safe / (1024 * 1024)).toFixed(1)} МБ`;
  }
  return `${Math.max(1, Math.round(safe / 1024))} КБ`;
}

export function formatUpdaterError(reason: unknown): string {
  const raw =
    reason instanceof Error ? reason.message : typeof reason === "string" ? reason : "";
  const trimmed = raw.trim();
  if (!trimmed) return "Не удалось проверить обновления";
  return trimmed.length > 180 ? `${trimmed.slice(0, 177)}…` : trimmed;
}
