import type {
  PanelLayout,
  PanelLive,
  PanelPortInfo,
  PanelStreamStatus,
  PanelWifiConfig,
  ProfileBundle,
  ProfileIndex,
} from "@entities/panel";
import { call, desktop } from "./client";
import { samplePanelLayout, samplePanelLive, samplePanelStreamStatus } from "./mocks";

export const panelApi = {
  bambuGet: () =>
    desktop()
      ? call<{ host: string; serial: string; code: string }>("bambu_get")
      : Promise.resolve({ host: "", serial: "", code: "" }),
  bambuSave: (host: string, serial: string, code: string) =>
    desktop() ? call<void>("bambu_save", { host, serial, code }) : Promise.resolve(),
  panelLayout: () =>
    desktop() ? call<PanelLayout>("panel_layout") : Promise.resolve(samplePanelLayout()),
  panelSave: (layout: PanelLayout) =>
    desktop() ? call<PanelLayout>("panel_save", { layout }) : Promise.resolve(layout),
  panelProfiles: () =>
    desktop()
      ? call<ProfileIndex>("panel_profiles")
      : Promise.resolve({ active: "desk", items: [{ id: "desk", name: "Стол" }] }),
  panelProfileUse: (id: string) =>
    desktop() ? call<PanelLayout>("panel_profile_use", { id }) : Promise.resolve(samplePanelLayout()),
  panelProfileCreate: (name: string, layout: PanelLayout) =>
    desktop()
      ? call<ProfileBundle>("panel_profile_create", { name, layout })
      : Promise.resolve({ active: "local", items: [{ id: "local", name }], layout }),
  openPanelStudio: () => call<void>("open_panel_studio"),
  closePanelStudio: () =>
    desktop() ? call<void>("close_panel_studio") : Promise.resolve(),
  panelLive: () =>
    desktop() ? call<PanelLive>("panel_live") : Promise.resolve(samplePanelLive),
  panelResync: () => (desktop() ? call<void>("panel_resync") : Promise.resolve()),
  panelPorts: () => (desktop() ? call<PanelPortInfo[]>("panel_ports") : Promise.resolve([])),
  panelSetPort: (port: string | null) =>
    desktop() ? call<void>("panel_set_port", { port }) : Promise.resolve(),
  panelGotoPage: (page: number) =>
    desktop() ? call<void>("panel_goto_page", { page }) : Promise.resolve(),
  panelPushFrame: (jpegBase64: string) =>
    desktop() ? call<void>("panel_push_frame", { jpegBase64 }) : Promise.resolve(),
  panelStreamStatus: () =>
    desktop()
      ? call<PanelStreamStatus>("panel_stream_status")
      : Promise.resolve(samplePanelStreamStatus),
  panelWifiGet: () =>
    desktop() ? call<PanelWifiConfig>("panel_wifi_get") : Promise.resolve({ ssid: "", pass: "" }),
  panelWifiSet: (ssid: string, pass: string) =>
    desktop()
      ? call<PanelWifiConfig>("panel_wifi_set", { ssid, pass })
      : Promise.resolve({ ssid, pass }),
};
