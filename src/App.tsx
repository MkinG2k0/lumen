import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import isString from "lodash/isString";

import { api, desktop } from "./api";
import { beep } from "./lib/beep";
import { Shell } from "./shell";
import {
  defaultFeatures,
  isMode,
  modeAllowed,
  type Clip,
  type CursorStatus,
  type Features,
  type GrokUsage,
  type KeyStatus,
  type MachineStats,
  type Mode,
  type Note,
  type OcrResult,
  type Snippet,
  type TimerState,
} from "./types";
import { CaptureView } from "./views/capture";
import { ChatView } from "./views/chat";
import { ClipboardView } from "./views/clipboard";
import { CursorView } from "./views/cursor";
import { Home } from "./views/home";
import { LoadView } from "./views/load";
import { PanelView } from "./views/panel";
import { NotesView } from "./views/notes";
import { RegionSelect } from "./views/region";
import { SettingsView } from "./views/settings";
import { ToolsView } from "./views/tools";
import { TranslateView } from "./views/translate";

const emptyStats: MachineStats = {
  cpu: 0,
  cpuTemp: null,
  cpuWatts: null,
  cpuMhz: 0,
  cores: [],
  memUsed: 0,
  memTotal: 0,
  gpuName: "",
  gpuLoad: null,
  gpuTemp: null,
  gpuWatts: null,
  gpuMemUsed: 0,
  gpuMemTotal: 0,
  gpuMhz: 0,
  uptimeSecs: 0,
};

export default function App() {
  const [mode, setMode] = useState<Mode>("home");
  const [clips, setClips] = useState<Clip[]>([]);
  const [notes, setNotes] = useState<Note[]>([]);
  const [snippets, setSnippets] = useState<Snippet[]>([]);
  const [stats, setStats] = useState<MachineStats>(emptyStats);
  const [cursor, setCursor] = useState<CursorStatus | null>(null);
  const [cursorBusy, setCursorBusy] = useState(false);
  const [keyStatus, setKeyStatus] = useState<KeyStatus | null>(null);
  const [keyBusy, setKeyBusy] = useState(false);
  const [grok, setGrok] = useState<GrokUsage | null>(null);
  const [grokError, setGrokError] = useState("");
  const [draft, setDraft] = useState("");
  const [ocr, setOcr] = useState<OcrResult | null>(null);
  const [captureError, setCaptureError] = useState("");
  const [captureBusy, setCaptureBusy] = useState(false);
  const [selecting, setSelecting] = useState(false);
  const [toast, setToast] = useState("");
  const [shortcutError, setShortcutError] = useState<string | null>(null);
  const [pinned, setPinned] = useState(false);
  const [closeOutside, setCloseOutside] = useState(false);
  const [autostart, setAutostart] = useState(false);
  const [features, setFeatures] = useState<Features>(defaultFeatures);
  const [timer, setTimer] = useState<TimerState>({
    running: false,
    endsAt: null,
    remaining: 25 * 60,
    total: 25 * 60,
    label: "Фокус",
  });
  const alarmed = useRef(false);

  const say = useCallback((text: string) => {
    setToast(text);
    window.setTimeout(() => setToast((current) => (current === text ? "" : current)), 1400);
  }, []);

  const copyText = useCallback(
    async (text: string) => {
      await api.writeText(text);
      say("Скопировано");
    },
    [say],
  );

  const refreshCursor = useCallback((force: boolean) => {
    setCursorBusy(true);
    void api
      .cursor(force)
      .then(setCursor)
      .catch((reason: unknown) => {
        setCursor((current) =>
          current ?? {
            running: false,
            processCount: 0,
            memoryMb: 0,
            plan: null,
            subscription: null,
            autoPercent: null,
            apiPercent: null,
            totalPercent: null,
            unlimited: null,
            cycleEnd: null,
            onDemand: null,
            note: reason instanceof Error ? reason.message : "Сессия Cursor не прочиталась",
          },
        );
      })
      .finally(() => setCursorBusy(false));
  }, []);

  const refreshGrok = useCallback((saved: boolean) => {
    if (!saved) {
      setGrok(null);
      setGrokError("");
      return;
    }
    setCursorBusy(true);
    setGrokError("");
    void api
      .grokUsage()
      .then((usage) => {
        setGrok(usage);
        setGrokError("");
      })
      .catch((reason: unknown) => {
        setGrok(null);
        setGrokError(reason instanceof Error ? reason.message : "Лимит не прочитался");
      })
      .finally(() => setCursorBusy(false));
  }, []);

  useEffect(() => {
    void api.clips().then(setClips).catch(() => undefined);
    void api.notes().then(setNotes).catch(() => undefined);
    void api.snippets().then(setSnippets).catch(() => undefined);
    void api.stats().then(setStats).catch(() => undefined);
    void api.status().then((status) => setShortcutError(status.shortcutError)).catch(() => undefined);
    void api
      .windowPrefs()
      .then((prefs) => {
        setPinned(prefs.pinned);
        setCloseOutside(prefs.closeOutside);
        setAutostart(prefs.autostart);
        setFeatures({ ...defaultFeatures(), ...prefs.features });
      })
      .catch(() => undefined);
    refreshCursor(false);
    void api
      .keyStatus()
      .then((status) => {
        setKeyStatus(status);
        refreshGrok(status.saved);
      })
      .catch(() => undefined);
  }, [refreshCursor, refreshGrok]);

  useEffect(() => {
    if (!desktop()) return;
    const subs = [
      listen<string>("visor-open", (event) => {
        if (isString(event.payload) && isMode(event.payload)) setMode(event.payload);
      }),
      listen("clipboard-updated", () => {
        void api.clips().then(setClips).catch(() => undefined);
      }),
      listen<MachineStats>("stats-tick", (event) => setStats(event.payload)),
    ];
    return () => {
      void Promise.all(subs).then((stops) => stops.forEach((stop) => stop()));
    };
  }, []);

  useEffect(() => {
    if (!timer.running || timer.endsAt == null) {
      alarmed.current = false;
      return;
    }
    const endsAt = timer.endsAt;
    const label = timer.label;
    const id = window.setInterval(() => {
      const left = Math.max(0, Math.round((endsAt - Date.now()) / 1000));
      if (left <= 0) {
        setTimer((current) => ({ ...current, remaining: 0, running: false, endsAt: null }));
        if (!alarmed.current) {
          alarmed.current = true;
          beep();
          say(`${label} закончился`);
          if (features.timer) void api.show("tools");
        }
        return;
      }
      setTimer((current) => ({ ...current, remaining: left }));
    }, 250);
    return () => window.clearInterval(id);
  }, [features.timer, say, timer.endsAt, timer.label, timer.running]);

  useEffect(() => {
    if (features.timer) return;
    setTimer((current) => (current.running ? { ...current, running: false, endsAt: null } : current));
  }, [features.timer]);

  useEffect(() => {
    if (modeAllowed(mode, features)) return;
    setMode("home");
  }, [features, mode]);

  useEffect(() => {
    if (selecting) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") void api.hide();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selecting]);

  const cancelSelect = useCallback(() => {
    setSelecting(false);
    void api.cancelCapture();
  }, []);

  if (selecting) {
    return (
      <RegionSelect
        onCancel={cancelSelect}
        onSelect={(rect) => {
          setSelecting(false);
          setCaptureBusy(true);
          setCaptureError("");
          void api
            .recognize(rect)
            .then((result) => {
              setOcr(result);
              if (result.error && !result.text) setCaptureError(result.error);
            })
            .catch((reason: unknown) => {
              setCaptureError(reason instanceof Error ? reason.message : "Снимок не получился");
            })
            .finally(() => {
              setCaptureBusy(false);
              void api.show("capture");
            });
        }}
      />
    );
  }

  return (
    <Shell
      mode={mode}
      toast={toast}
      shortcutError={shortcutError}
      onMode={setMode}
      pinned={pinned}
      features={features}
      onHide={() => void api.hide()}
      onPin={() => {
        const next = !pinned;
        if (!desktop()) {
          setPinned(next);
          return;
        }
        void api
          .setPinned(next)
          .then((nextPrefs) => setPinned(nextPrefs.pinned))
          .catch((reason: unknown) => {
            say(reason instanceof Error ? reason.message : "Не закрепилось");
          });
      }}
      onDrag={() => {
        if (!pinned) return;
        void api.dragWindow();
      }}
    >
      {mode === "home" && (
        <Home
          snippets={snippets}
          features={features}
          onMode={setMode}
          onCopy={(text) => void copyText(text)}
          onCreateSnippet={async (title, body) => {
            setSnippets(await api.addSnippet(title, body));
            say("Сниппет сохранён");
          }}
        />
      )}
      {mode === "clipboard" && (
        <ClipboardView
          clips={clips}
          onCopy={(id) => {
            void api.pasteClip(id).catch((reason: unknown) => {
              say(reason instanceof Error ? reason.message : "Не вставилось");
              void api.show("clipboard");
            });
          }}
          onPin={(id) => void api.pinClip(id).then(setClips)}
          onRemove={(id) => void api.removeClip(id).then(setClips)}
          onClear={() => void api.clearClips().then(setClips)}
        />
      )}
      {mode === "load" && <LoadView stats={stats} />}
      {mode === "translate" && (
        <TranslateView
          draft={draft}
          onDraft={setDraft}
          onTranslate={(text, source, target) => api.translate(text, source, target)}
          onCopy={(text) => void copyText(text)}
        />
      )}
      {mode === "capture" && (
        <CaptureView
          busy={captureBusy}
          result={ocr}
          error={captureError}
          canTranslate={features.translate}
          onStart={() => {
            setCaptureError("");
            setCaptureBusy(true);
            void api
              .beginCapture()
              .then(() => setSelecting(true))
              .catch((reason: unknown) => {
                setCaptureError(reason instanceof Error ? reason.message : "Снимок не начался");
              })
              .finally(() => setCaptureBusy(false));
          }}
          onTranslate={(text) => {
            setDraft(text);
            setMode("translate");
          }}
          onCopy={(text) => void copyText(text)}
        />
      )}
      {mode === "notes" && (
        <NotesView
          notes={notes}
          onAdd={async (text) => setNotes(await api.addNote(text))}
          onDelete={(id) => void api.deleteNote(id).then(setNotes)}
          onCopy={(text) => void copyText(text)}
        />
      )}
      {mode === "tools" && (
        <ToolsView
          timer={timer}
          showTimer={features.timer}
          showDropper={features.dropper}
          showUnits={features.units}
          onTimer={setTimer}
          onPick={async () => {
            if (!window.EyeDropper) throw new Error("Пипетка недоступна в этом WebView");
            await api.hide();
            try {
              const dropper = new window.EyeDropper();
              const result = await dropper.open();
              await api.writeText(result.sRGBHex);
              say("Цвет скопирован");
              return result.sRGBHex;
            } finally {
              await api.show("tools");
            }
          }}
        />
      )}
      {mode === "panel" && <PanelView stats={stats} cursor={cursor} grok={grok} />}
      {mode === "chat" && (
        <ChatView
          keySaved={keyStatus?.saved ?? false}
          keyKnown={keyStatus != null}
          onSettings={() => setMode("settings")}
        />
      )}
      {mode === "cursor" && (
        <CursorView
          usage={grok}
          cursor={cursor}
          busy={cursorBusy}
          keySaved={keyStatus?.saved ?? false}
          error={grokError}
          onRefresh={() => refreshGrok(true)}
          onSettings={() => setMode("settings")}
        />
      )}
      {mode === "settings" && (
        <SettingsView
          status={keyStatus}
          busy={keyBusy}
          closeOutside={closeOutside}
          autostart={autostart}
          features={features}
          onFeature={async (id, value) => {
            if (!desktop()) {
              setFeatures((current) => ({ ...current, [id]: value }));
              return;
            }
            const next = await api.setFeature(id, value);
            setFeatures({ ...defaultFeatures(), ...next.features });
          }}
          onCloseOutside={async (value) => {
            if (!desktop()) {
              setCloseOutside(value);
              return;
            }
            const next = await api.setCloseOutside(value);
            setCloseOutside(next.closeOutside);
          }}
          onAutostart={async (value) => {
            if (!desktop()) {
              setAutostart(value);
              return;
            }
            const next = await api.setAutostart(value);
            setAutostart(next.autostart);
          }}
          onSave={async (key) => {
            setKeyBusy(true);
            try {
              const status = await api.saveKey(key);
              setKeyStatus(status);
              refreshGrok(status.saved);
              say("Ключ сохранён");
            } finally {
              setKeyBusy(false);
            }
          }}
          onImport={async () => {
            setKeyBusy(true);
            try {
              const status = await api.importKey();
              setKeyStatus(status);
              refreshGrok(status.saved);
              say("Ключ взят из grok login");
            } finally {
              setKeyBusy(false);
            }
          }}
          onClear={async () => {
            setKeyBusy(true);
            try {
              setKeyStatus(await api.clearKey());
              refreshGrok(false);
              say("Ключ удалён");
            } finally {
              setKeyBusy(false);
            }
          }}
        />
      )}
    </Shell>
  );
}
