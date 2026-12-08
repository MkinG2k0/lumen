export type Rect = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type Point = {
  x: number;
  y: number;
};

export type ToolKind = "select" | "pen" | "rect" | "arrow" | "blur";

export type HandleId = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w" | "move";

export type SizePreset = "s" | "m" | "l";

export type Annotation =
  | { id: string; kind: "pen"; color: string; width: number; points: Point[] }
  | { id: string; kind: "rect"; color: string; width: number; rect: Rect }
  | { id: string; kind: "arrow"; color: string; width: number; from: Point; to: Point }
  | { id: string; kind: "blur"; strength: number; rect: Rect };

export const COLOR_PALETTE = [
  "#ef4444",
  "#f97316",
  "#facc15",
  "#22c55e",
  "#3b82f6",
  "#ffffff",
  "#111111",
] as const;

export const SIZE_PRESETS: Record<
  SizePreset,
  { label: string; stroke: number; blur: number }
> = {
  s: { label: "S", stroke: 2, blur: 7 },
  m: { label: "M", stroke: 4, blur: 14 },
  l: { label: "L", stroke: 7, blur: 22 },
};
