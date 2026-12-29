import { call, desktop } from "./client";

export type BambuLink = { host: string; serial: string; hasCode: boolean };
export type BambuTray = {
  id: number;
  material: string | null;
  color: string | null;
  remaining: number | null;
  empty: boolean | null;
};
export type BambuAms = {
  id: number;
  humidity: number | null;
  temperature: number | null;
  trays: BambuTray[];
};
export type BambuPrint = {
  pct: number | null;
  left: number | null;
  leftUpdatedAt: number | null;
  name: string;
  state: string;
  nozzle: number | null;
  nozzleTarget: number | null;
  bed: number | null;
  bedTarget: number | null;
  chamber: number | null;
  layer: number | null;
  layers: number | null;
  speedLevel: number | null;
  printError: string | null;
  hms: string[];
  ams: BambuAms[];
  external: BambuTray | null;
  activeTray: number | null;
};
export type BambuSnapshot = {
  connection: "unconfigured" | "connecting" | "waiting" | "online" | "offline" | "error" | "disabled";
  message: string | null;
  updatedAt: number | null;
  print: BambuPrint | null;
};

export const bambuApi = {
  bambuGet: () =>
    desktop() ? call<BambuLink>("bambu_get") : Promise.resolve({ host: "", serial: "", hasCode: false }),
  bambuSave: (host: string, serial: string, code: string) =>
    desktop()
      ? call<BambuLink>("bambu_save", { host, serial, code })
      : Promise.reject(new Error("Подключение доступно в приложении Lumen для Windows")),
  bambuStatus: (): Promise<BambuSnapshot> =>
    desktop()
      ? call<BambuSnapshot>("bambu_status")
      : Promise.resolve({ connection: "unconfigured", message: null, updatedAt: null, print: null }),
};
