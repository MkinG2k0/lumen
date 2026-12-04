import type { ReactElement } from "react";
import { Navigate, Route, Routes } from "react-router";

import { api } from "../api";
import { AudioScreen } from "../features/audio/screen";
import { CaptureView } from "../features/capture/view";
import { ChatScreen } from "../features/chat/screen";
import { ClipboardScreen } from "../features/clipboard/screen";
import { CursorScreen } from "../features/cursor/screen";
import { DebugView } from "../features/debug/view";
import { DevicesScreen } from "../features/devices/screen";
import { DispatcherScreen } from "../features/dispatcher/screen";
import { LoadScreen } from "../features/load/screen";
import { NotesScreen } from "../features/notes/screen";
import { ObsidianScreen } from "../features/obsidian/screen";
import { ToolsView } from "../features/tools/view";
import { TranslateView } from "../features/translate/view";
import { resolveHotkey, translateHotkeyHint } from "../lib/hotkeys";
import { PanelView } from "../platform/panel/view";
import { MODES, type Mode } from "../types";
import { Home } from "./home";
import { MainLayout } from "./main-layout";
import { useMainState } from "./main-state";
import { tabPath } from "./paths";
import { SettingsTab } from "./settings-tab";
import { TaskbarTab } from "./taskbar-tab";
import { useGoTab } from "./use-go-tab";

const tabs: Record<Mode, ReactElement> = {
  home: <HomeTab />,
  clipboard: <ClipboardTab />,
  audio: <AudioTab />,
  load: <LoadTab />,
  devices: <DevicesTab />,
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
  settings: <SettingsTab />,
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
  return (
    <AudioScreen hotkey={resolveHotkey(state.hotkeys, "audio.open")} />
  );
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
