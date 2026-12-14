export type ClipNavDir = "up" | "down" | "left" | "right";
export type ClipNavCommand = ClipNavDir | "enter";

export function stepClipIndex(
  current: number,
  count: number,
  dir: ClipNavDir,
  columns: number,
): number {
  if (count <= 0) return -1;
  const cols = Math.max(1, Math.floor(columns));

  if (current < 0 || current >= count) {
    return dir === "up" || dir === "left" ? count - 1 : 0;
  }

  if (cols <= 1) {
    if (dir === "down") return Math.min(count - 1, current + 1);
    if (dir === "up") return Math.max(0, current - 1);
    return current;
  }

  if (dir === "right") return Math.min(count - 1, current + 1);
  if (dir === "left") return Math.max(0, current - 1);
  if (dir === "up") return current - cols >= 0 ? current - cols : current;

  if (current + cols < count) return current + cols;
  const currentRow = Math.floor(current / cols);
  const lastRow = Math.floor((count - 1) / cols);
  return currentRow < lastRow ? count - 1 : current;
}
