import { Suspense, lazy, type ReactElement } from "react";
import { Navigate, Route, Routes } from "react-router";

import { applyClipboardSaveDir, applyObsidianPath, useMainState } from "@entities/app";
import { useExtensionService } from "@entities/extension";
import { Home } from "@pages/home";
import { SettingsPage } from "@pages/settings";
import { api } from "@shared/api";
import { resolveHotkey, translateHotkeyHint } from "@shared/lib/hotkeys";
import { MODES, type Mode } from "@shared/model/types";
import { MainLayout } from "./main-layout";
import { tabPath } from "./paths";
import { useGoTab } from "./use-go-tab";

const AudioScreen = lazy(() =>
  import("@features/audio").then((m) => ({ default: m.AudioScreen })),
);
const MediaScreen = lazy(() =>
  import("@features/media").then((m) => ({ default: m.MediaScreen })),
);
const CaptureView = lazy(() =>
  import("@features/capture").then((m) => ({ default: m.CaptureView })),
);
const DictationScreen = lazy(() =>
  import("@features/dictation/settings-fields").then((m) => ({ default: m.DictationScreen })),
);
const ChatScreen = lazy(() =>
  import("@features/chat").then((m) => ({ default: m.ChatScreen })),
);
const ClipboardScreen = lazy(() =>
  import("@features/clipboard").then((m) => ({ default: m.ClipboardScreen })),
);
const ClimateScreen = lazy(() =>
  import("@features/climate").then((m) => ({ default: m.ClimateScreen })),
);
const DebugView = lazy(() =>
  import("@features/debug").then((m) => ({ default: m.DebugView })),
);
const DevicesScreen = lazy(() =>
  import("@features/devices").then((m) => ({ default: m.DevicesScreen })),
);
const DispatcherScreen = lazy(() =>
  import("@features/dispatcher").then((m) => ({ default: m.DispatcherScreen })),
);
const LoadScreen = lazy(() =>
  import("@features/load").then((m) => ({ default: m.LoadScreen })),
);
const SensorsScreen = lazy(() =>
  import("@features/sensors").then((m) => ({ default: m.SensorsScreen })),
);
const FansScreen = lazy(() =>
  import("@features/fans").then((m) => ({ default: m.FansScreen })),
);
const RgbScreen = lazy(() =>
  import("@features/rgb").then((m) => ({ default: m.RgbScreen })),
);
const AmbilightScreen = lazy(() =>
  import("@features/ambilight").then((m) => ({ default: m.AmbilightScreen })),
);
const HudScreen = lazy(() =>
  import("@features/hud").then((m) => ({ default: m.HudScreen })),
);
const HubScreen = lazy(() =>
  import("@features/hub").then((m) => ({ default: m.HubScreen })),
);
const NotesScreen = lazy(() =>
  import("@features/notes").then((m) => ({ default: m.NotesScreen })),
);
const ObsidianScreen = lazy(() =>
  import("@features/obsidian").then((m) => ({ default: m.ObsidianScreen })),
);
const PanelView = lazy(() =>
  import("@features/panel").then((m) => ({ default: m.PanelView })),
);
const PhoneScreen = lazy(() =>
  import("@features/phone").then((m) => ({ default: m.PhoneScreen })),
);
const PhonePanelScreen = lazy(() =>
  import("@features/phone-panel").then((m) => ({ default: m.PhonePanelScreen })),
);
const PrayerScreen = lazy(() =>
  import("@features/prayer").then((m) => ({ default: m.PrayerScreen })),
);
const WeatherScreen = lazy(() =>
  import("@features/weather").then((m) => ({ default: m.WeatherScreen })),
);
const TaskbarTab = lazy(() =>
  import("./taskbar-tab").then((m) => ({ default: m.TaskbarTab })),
);
const ToolsView = lazy(() =>
  import("@features/tools").then((m) => ({ default: m.ToolsView })),
);
const TranslateView = lazy(() =>
  import("@features/translate").then((m) => ({ default: m.TranslateView })),
);
const UpsScreen = lazy(() =>
  import("@features/ups").then((m) => ({ default: m.UpsScreen })),
);
const ZonesView = lazy(() =>
  import("@features/zones").then((m) => ({ default: m.ZonesView })),
);
const StorePage = lazy(() =>
  import("@pages/store").then((m) => ({ default: m.StorePage })),
);

const tabs: Record<Mode, ReactElement> = {
  home: <HomeTab />,
  hub: <HubScreen />,
  clipboard: <ClipboardTab />,
  audio: <AudioTab />,
  media: <MediaTab />,
  load: <LoadTab />,
  sensors: <SensorsTab />,
  fans: <FansTab />,
  rgb: <RgbTab />,
  ambilight: <AmbilightScreen />,
  hud: <HudTab />,
  devices: <DevicesTab />,
  ups: <UpsTab />,
  climate: <ClimateTab />,
  prayer: <PrayerScreen />,
  weather: <WeatherScreen />,
  phone: <PhoneTab />,
  phone_panel: <PhonePanelScreen />,
  dispatcher: <DispatcherTab />,
  translate: <TranslateTab />,
  dictation: <DictationScreen />,
  capture: <CaptureTab />,
  notes: <NotesTab />,
  obsidian: <ObsidianTab />,
  tools: <ToolsTab />,
  chat: <ChatTab />,
  debug: <DebugTab />,
  taskbar: <TaskbarTab />,
  panel: <PanelView />,
  zones: <ZonesView />,
  store: <StorePage />,
  settings: <SettingsPage />,
};

export function MainRoutes() {
  return (
    <Suspense fallback={<div className="p-4 text-[12px] text-faint">Загрузка…</div>}>
      <Routes>
        <Route path="/" element={<Navigate to={tabPath("home")} replace />} />
        <Route path="/main" element={<MainLayout />}>
          <Route index element={<Navigate to="home" replace />} />
          {MODES.map((mode) => (
            <Route key={mode} path={mode} element={tabs[mode]} />
          ))}
          <Route path="*" element={<Navigate to={tabPath("home")} replace />} />
        </Route>
        <Route path="*" element={<Navigate to={tabPath("home")} replace />} />
      </Routes>
    </Suspense>
  );
}

function HomeTab() {
  const state = useMainState();
  const go = useGoTab();
  return (
    <Home
      features={state.features}
      onMode={go}
      onCopy={(text) => {
        void state.copyText(text);
      }}
    />
  );
}

function ClipboardTab() {
  const state = useMainState();
  return (
    <ClipboardScreen
      layout={state.clipboardLayout}
      showSaveButton={state.clipboardShowSaveButton}
      saveDir={state.clipboardSaveDir}
      onRememberSaveDir={(dir) => applyClipboardSaveDir(state, dir)}
    />
  );
}

function AudioTab() {
  const state = useMainState();
  return (
    <AudioScreen
      hotkey={resolveHotkey(state.hotkeys, "audio.open")}
      micHotkey={resolveHotkey(state.hotkeys, "audio.mic_mute")}
    />
  );
}

function MediaTab() {
  return <MediaScreen />;
}

function LoadTab() {
  const state = useMainState();
  return <LoadScreen colorApps={state.loadColorApps} />;
}

function SensorsTab() {
  return <SensorsScreen />;
}

function FansTab() {
  return <FansScreen />;
}

function RgbTab() {
  return <RgbScreen />;
}

function HudTab() {
  const state = useMainState();
  return <HudScreen hotkeys={state.hotkeys} />;
}

function DevicesTab() {
  return <DevicesScreen />;
}

function DispatcherTab() {
  return <DispatcherScreen />;
}

function TranslateTab() {
  const state = useMainState();
  return (
    <TranslateView
      draft={state.draft}
      onDraft={state.setDraft}
      onTranslate={(text, source, target) => api.translate(text, source, target)}
      onCopy={(text) => {
        void state.copyText(text);
      }}
      hotkeyHint={translateHotkeyHint(state.hotkeys)}
      onScreenCapture={() => {
        state.setCaptureError("");
        state.setCaptureBusy(true);
        void api
          .screenTranslateBegin("overlay")
          .catch((reason: unknown) => {
            state.say(reason instanceof Error ? reason.message : "Снимок не начался");
          })
          .finally(() => state.setCaptureBusy(false));
      }}
      onScreenRepeat={() => {
        void api.screenTranslateRepeat().catch((reason: unknown) => {
          state.say(reason instanceof Error ? reason.message : "Повтор не получился");
        });
      }}
      onScreenWatch={() => {
        void api.screenTranslateWatch().catch((reason: unknown) => {
          state.say(reason instanceof Error ? reason.message : "Наблюдение не переключилось");
        });
      }}
    />
  );
}

function UpsTab() {
  return <UpsScreen />;
}

function ClimateTab() {
  return <ClimateScreen />;
}

function PhoneTab() {
  return <PhoneScreen />;
}

function CaptureTab() {
  const state = useMainState();
  const translateService = useExtensionService("text.translate@1");
  return (
    <CaptureView
      hotkeys={state.hotkeys}
      screenshotDir={state.screenshotDir}
      canTranslate={Boolean(translateService)}
      onTranslate={(text) => translateService?.openWithText(text)}
      onCopyText={(text) => {
        void state.copyText(text);
      }}
      onOpenSettings={() => state.setFeatureSettings("capture")}
    />
  );
}

function NotesTab() {
  const state = useMainState();
  return (
    <NotesScreen
      onCopy={(text) => {
        void state.copyText(text);
      }}
    />
  );
}

function ObsidianTab() {
  const state = useMainState();
  const go = useGoTab();
  return (
    <ObsidianScreen
      vaultPath={state.obsidianPath}
      onOpenSettings={() => go("settings")}
      onSetVaultPath={(path) => applyObsidianPath(state, path)}
    />
  );
}

function ToolsTab() {
  const state = useMainState();
  return (
    <ToolsView
      timer={state.timer}
      showTimer={state.features.timer}
      showUnits={state.features.units}
      onTimer={state.setTimer}
    />
  );
}

function ChatTab() {
  const go = useGoTab();
  return <ChatScreen onSettings={() => go("settings")} />;
}

function DebugTab() {
  return <DebugView />;
}
