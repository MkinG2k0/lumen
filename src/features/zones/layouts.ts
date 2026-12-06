import type { ZonesLayoutId, ZonesPrefs } from "@shared/model/types";

export type ZoneNormRect = {
  x: number;
  y: number;
  w: number;
  h: number;
};

type PresetLayoutId = Exclude<ZonesLayoutId, "custom">;

export const ZONES_PRESET_RECTS: Record<PresetLayoutId, ZoneNormRect[]> = {
  "grid-no-space": [
    { x: 0, y: 0, w: 0.2674, h: 1 },
    { x: 0.2674, y: 0, w: 0.4652, h: 1 },
    { x: 0.7326, y: 0, w: 0.2674, h: 1 },
  ],
  "priority-grid": [
    { x: 0, y: 0, w: 0.25, h: 1 },
    { x: 0.25, y: 0, w: 0.5, h: 1 },
    { x: 0.75, y: 0, w: 0.25, h: 1 },
  ],
  "columns-2": [
    { x: 0, y: 0, w: 0.5, h: 1 },
    { x: 0.5, y: 0, w: 0.5, h: 1 },
  ],
  "columns-3": [
    { x: 0, y: 0, w: 1 / 3, h: 1 },
    { x: 1 / 3, y: 0, w: 1 / 3, h: 1 },
    { x: 2 / 3, y: 0, w: 1 / 3, h: 1 },
  ],
  "main-side": [
    { x: 0, y: 0, w: 0.65, h: 1 },
    { x: 0.65, y: 0, w: 0.35, h: 1 },
  ],
  "main-stack": [
    { x: 0, y: 0, w: 0.6, h: 1 },
    { x: 0.6, y: 0, w: 0.4, h: 0.5 },
    { x: 0.6, y: 0.5, w: 0.4, h: 0.5 },
  ],
  quad: [
    { x: 0, y: 0, w: 0.5, h: 0.5 },
    { x: 0.5, y: 0, w: 0.5, h: 0.5 },
    { x: 0, y: 0.5, w: 0.5, h: 0.5 },
    { x: 0.5, y: 0.5, w: 0.5, h: 0.5 },
  ],
  focus: [
    { x: 0, y: 0, w: 0.28, h: 1 },
    { x: 0.15, y: 0.04, w: 0.7, h: 0.92 },
    { x: 0.72, y: 0, w: 0.28, h: 1 },
  ],
};

export function resolveZonesRects(zones: ZonesPrefs): ZoneNormRect[] {
  if (zones.layout === "custom" && zones.customZones.length > 0) {
    return zones.customZones;
  }
  if (zones.layout === "custom") {
    return ZONES_PRESET_RECTS["grid-no-space"];
  }
  return ZONES_PRESET_RECTS[zones.layout];
}
