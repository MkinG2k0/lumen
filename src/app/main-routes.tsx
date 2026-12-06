import type { ReactElement } from "react";
import { Navigate, Route, Routes } from "react-router";

import { useMainState } from "@entities/app";
import { AudioScreen } from "@features/audio";
import { CaptureView } from "@features/capture";
import { ChatScreen } from "@features/chat";
import { ClipboardScreen } from "@features/clipboard";
import { CursorScreen } from "@features/cursor";
import { DebugView } from "@features/debug";
import { DevicesScreen } from "@features/devices";
import { UpsScreen } from "@features/ups";
import { ClimateScreen } from "@features/climate";
import { PhoneScreen } from "@features/phone";
import { DispatcherScreen } from "@features/dispatcher";
import { LoadScreen } from "@features/load";
import { NotesScreen } from "@features/notes";
import { ObsidianScreen } from "@features/obsidian";
import { PanelView } from "@features/panel";
import { ToolsView } from "@features/tools";
import { TranslateView } from "@features/translate";
import { ZonesView } from "@features/zones";
import { Home } from "@pages/home";
import { SettingsPage } from "@pages/settings";
import { api } from "@shared/api";
import { resolveHotkey, translateHotkeyHint } from "@shared/lib/hotkeys";
import { MODES, type Mode } from "@shared/model/types";
import { MainLayout } from "./main-layout";
import { tabPath } from "./paths";
import { TaskbarTab } from "./taskbar-tab";
import { useGoTab } from "./use-go-tab";

const tabs: Record<Mode, ReactElement> = {
  home: <HomeTab />,
  clipboard: <ClipboardTab />,
  audio: <AudioTab />,
  load: <LoadTab />,
  devices: <DevicesTab />,
  ups: <UpsTab />,
  climate: <ClimateTab />,
  phone: <PhoneTab />,
  dispatcher: <DispatcherTab />,
  translate: <TranslateTab />,
  capture: <CaptureTab />,
  notes: <NotesTab />,
  obsidian: <ObsidianTab />,
  tools: <ToolsTab />,
  cursor: <CursorTab />,
  chat: <ChatTab />,
  debug: <DebugTab />,
  taskbar: <TaskbarTab />,
  panel: <PanelView />,
  zones: <ZonesView />,
  settings: <SettingsPage />,
};

export function MainRoutes() {
  return (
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
      showObsidian={state.features.obsidian}
      showAppendLast={state.features.obsidian && state.obsidianAppendLast}
      onToast={state.say}
    />
  );
}

function AudioTab() {
  const state = useMainState();
  return <AudioScreen hotkey={resolveHotkey(state.hotkeys, "audio.open")} />;
}

function LoadTab() {
  const state = useMainState();
  return <LoadScreen colorApps={state.loadColorApps} onToast={state.say} />;
}

function DevicesTab() {
  const state = useMainState();
  return <DevicesScreen onToast={state.say} />;
}

function DispatcherTab() {
  const state = useMainState();
  return <DispatcherScreen onToast={state.say} />;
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
  const go = useGoTab();
  return (
    <CaptureView
      busy={state.captureBusy}
      result={state.ocr}
      error={state.captureError}
      canTranslate={state.features.translate}
      onStart={() => {
        state.setCaptureError("");
        state.setCaptureBusy(true);
        void api
          .beginCapture()
          .then(() => state.setSelecting(true))
          .catch((reason: unknown) => {
            state.setCaptureError(reason instanceof Error ? reason.message : "Снимок не начался");
          })
          .finally(() => state.setCaptureBusy(false));
      }}
      onTranslate={(text) => {
        state.setDraft(text);
        go("translate");
      }}
      onCopy={(text) => {
        void state.copyText(text);
      }}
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
  return <ObsidianScreen vaultPath={state.obsidianPath} onOpenSettings={() => go("settings")} />;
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

function CursorTab() {
  const go = useGoTab();
  return <CursorScreen onSettings={() => go("settings")} />;
}

function DebugTab() {
  const state = useMainState();
  return <DebugView onToast={state.say} />;
}
