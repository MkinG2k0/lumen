import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { HashRouter, useNavigate } from "react-router";

import { applyExtensionSetting, MainStateProvider, type MainState } from "@entities/app";
import {
  ExtensionHostProvider,
  registerBuiltinExtensions,
  type ExtensionServiceMap,
  type ExtensionSettingsSnapshot,
} from "@entities/extension";
import {
  defaultFeatures,
  effectiveFeatures,
  resolveInstalledFeatures,
} from "@entities/feature";
import { AudioScreen } from "@features/audio";
import { ClipboardScreen } from "@features/clipboard";
import { PanelStudio } from "@features/panel";
import { WelcomeView, isWelcomeEnabled, useWelcome } from "@pages/welcome";
import { api, desktop } from "@shared/api";
import { isString } from "@shared/lib/guards";
import { resolveHotkey } from "@shared/lib/hotkeys";
import type {
  AiConfigStatus,
  FeatureId,
  KeyStatus,
  OcrResult,
} from "@shared/model/types";
import { RegionSelect } from "@shared/ui";
import { useAppPrefs } from "./hooks/use-app-prefs";
import { useTimer } from "./hooks/use-timer";
import { useUpdater } from "./hooks/use-updater";
import { MainRoutes } from "./main-routes";
import { tabPath } from "./paths";

registerBuiltinExtensions();

export default function App() {
  const label = desktop() ? getCurrentWindow().label : "";
  const params = !desktop() ? new URLSearchParams(window.location.search) : null;
  const studio = label === "studio" || params?.get("studio") === "1";
  const clipboardWin = label === "clipboard" || params?.get("clipboard") === "1";
  const audioWin = label === "audio" || params?.get("audio") === "1";

  const welcomeGate = !studio && !clipboardWin && !audioWin && isWelcomeEnabled();
  const welcome = useWelcome(welcomeGate);
  const prefs = useAppPrefs(clipboardWin, welcome.resolve);

  const [featureSettings, setFeatureSettings] = useState<FeatureId | null>(null);
  const [keyStatus, setKeyStatus] = useState<KeyStatus | null>(null);
  const [keyBusy, setKeyBusy] = useState(false);
  const [aiStatus, setAiStatus] = useState<AiConfigStatus | null>(null);
  const [aiBusy, setAiBusy] = useState(false);
  const [draft, setDraft] = useState("");
  const [ocr, setOcr] = useState<OcrResult | null>(null);
  const [captureError, setCaptureError] = useState("");
  const [captureBusy, setCaptureBusy] = useState(false);
  const [selecting, setSelecting] = useState(false);
  const [screenPurpose, setScreenPurpose] = useState<"overlay" | "copy" | null>(null);
  const [toast, setToast] = useState("");

  const say = useCallback((text: string, ms = 1400) => {
    setToast(text);
    window.setTimeout(() => setToast((current) => (current === text ? "" : current)), ms);
  }, []);

  const copyText = useCallback(
    async (text: string) => {
      await api.writeText(text);
      say("Скопировано");
    },
    [say],
  );

  const refreshGrok = useCallback(
    (saved: boolean, force = false) => {
      if (!saved || !prefs.features.chat) return;
      void api.grokUsage(force).catch(() => undefined);
    },
    [prefs.features.chat],
  );

  const { timer, setTimer } = useTimer(prefs.features.timer, say);
  const updater = useUpdater(desktop() && !studio && !clipboardWin && !audioWin, say);

  const extensionSnapshot = useMemo<ExtensionSettingsSnapshot>(
    () => ({
      features: prefs.features,
      installedFeatures: prefs.installedFeatures,
      obsidianPath: prefs.obsidianPath,
      obsidianAppendLast: prefs.obsidianAppendLast,
      clipboardLayout: prefs.clipboardLayout,
      clipboardCloseOnPaste: prefs.clipboardCloseOnPaste,
      audioFollowPlug: prefs.audioFollowPlug,
      loadColorApps: prefs.loadColorApps,
      upsShowTemperature: prefs.upsShowTemperature,
      zonesEnabled: prefs.zones.enabled,
      zonesLayout: prefs.zones.layout,
      extensionSettings: prefs.extensionSettings,
    }),
    [
      prefs.audioFollowPlug,
      prefs.clipboardCloseOnPaste,
      prefs.clipboardLayout,
      prefs.extensionSettings,
      prefs.features,
      prefs.installedFeatures,
      prefs.loadColorApps,
      prefs.obsidianAppendLast,
      prefs.obsidianPath,
      prefs.upsShowTemperature,
      prefs.zones.enabled,
      prefs.zones.layout,
    ],
  );

  useEffect(() => {
    if (!desktop() || studio || clipboardWin || audioWin) return;
    const subs = [
      listen<string>("screen-select-start", (event) => {
        const purpose = event.payload === "copy" ? "copy" : "overlay";
        setScreenPurpose(purpose);
        setSelecting(true);
        setCaptureError("");
      }),
      listen<string>("screen-toast", (event) => {
        if (isString(event.payload) && event.payload) say(event.payload, 4200);
      }),
    ];
    return () => {
      void Promise.all(subs).then((stops) => stops.forEach((stop) => stop()));
    };
  }, [say, studio, clipboardWin, audioWin]);

  useEffect(() => {
    if (studio || selecting) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      if (featureSettings) {
        setFeatureSettings(null);
        return;
      }
      void api.hide();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [featureSettings, selecting, studio]);

  const cancelSelect = useCallback(() => {
    setSelecting(false);
    const purpose = screenPurpose;
    setScreenPurpose(null);
    if (purpose) {
      void api.screenTranslateCancel();
    } else {
      void api.cancelCapture();
    }
  }, [screenPurpose]);

  if (studio) {
    return <PanelStudio />;
  }

  if (audioWin) {
    return (
      <AudioScreen
        popup
        hotkey={resolveHotkey(prefs.hotkeys, "audio.open")}
        onHide={() => void api.hide()}
      />
    );
  }

  if (clipboardWin) {
    return (
      <ExtensionHostProvider
        settingsSnapshot={extensionSnapshot}
        onSetSetting={(extId, key, value) =>
          api.setExtensionSetting(extId, key, value).then(() => undefined)
        }
      >
        <ClipboardScreen
          popup
          layout={prefs.clipboardLayout}
          onHide={() => void api.hide()}
          onToast={say}
        />
      </ExtensionHostProvider>
    );
  }

  const mainState: MainState = {
    toast,
    ...prefs,
    featureSettings,
    setFeatureSettings,
    say,
    copyText,
    refreshGrok,
    draft,
    setDraft,
    captureError,
    setCaptureError,
    captureBusy,
    setCaptureBusy,
    setSelecting,
    ocr,
    timer,
    setTimer,
    keyStatus,
    setKeyStatus,
    keyBusy,
    setKeyBusy,
    aiStatus,
    setAiStatus,
    aiBusy,
    setAiBusy,
    updater,
    onHide: () => {
      void api.hide();
    },
    onPin: () => {
      const next = !prefs.pinned;
      if (!desktop()) {
        prefs.setPinned(next);
        return;
      }
      void api
        .setPinned(next)
        .then((nextPrefs) => prefs.setPinned(nextPrefs.pinned))
        .catch((reason: unknown) => {
          say(reason instanceof Error ? reason.message : "Не закрепилось");
        });
    },
    onDrag: () => {
      if (!prefs.pinned) return;
      void api.dragWindow();
    },
  };

  return (
    <MainStateProvider value={mainState}>
      <HashRouter>
        <MainHostBridge
          mainState={mainState}
          extensionSnapshot={extensionSnapshot}
          onDraft={setDraft}
        >
          <MainRoutes />
        </MainHostBridge>
        {welcome.phase === "pending" ? (
          <section className="fixed inset-0 z-40 rounded-[18px] bg-panel" />
        ) : null}
        {welcome.phase === "open" ? (
          <WelcomeView
            busy={welcome.busy}
            features={welcome.pick}
            className="z-40"
            onNext={() => {
              void welcome
                .finish()
                .then((nextPrefs) => {
                  const nextInstalled = resolveInstalledFeatures(
                    nextPrefs.installedFeatures,
                    nextPrefs.features,
                  );
                  prefs.setInstalledFeatures(nextInstalled);
                  prefs.setFeatures(
                    effectiveFeatures(
                      { ...defaultFeatures(), ...nextPrefs.features },
                      nextInstalled,
                    ),
                  );
                  welcome.dismiss();
                })
                .catch((reason: unknown) => {
                  say(reason instanceof Error ? reason.message : "Не сохранилось");
                });
            }}
            onToggle={welcome.toggle}
          />
        ) : null}
        {selecting ? (
          <div className="fixed inset-0 z-50 [transform:translateZ(0)]">
            <RegionSelect
              onCancel={cancelSelect}
              onSelect={(rect) => {
                const purpose = screenPurpose;
                setSelecting(false);
                setScreenPurpose(null);
                setCaptureBusy(true);
                setCaptureError("");
                if (purpose) {
                  void api
                    .screenTranslateRegion(rect)
                    .catch((reason: unknown) => {
                      say(reason instanceof Error ? reason.message : "Перевод области не получился");
                    })
                    .finally(() => setCaptureBusy(false));
                  return;
                }
                void api
                  .recognize(rect)
                  .then((result) => {
                    setOcr(result);
                    if (result.error && !result.text) setCaptureError(result.error);
                  })
                  .catch((reason: unknown) => {
                    setCaptureError(
                      reason instanceof Error ? reason.message : "Снимок не получился",
                    );
                  })
                  .finally(() => {
                    setCaptureBusy(false);
                    void api.show("capture");
                  });
              }}
            />
          </div>
        ) : null}
      </HashRouter>
    </MainStateProvider>
  );
}

function MainHostBridge({
  mainState,
  extensionSnapshot,
  onDraft,
  children,
}: {
  mainState: MainState;
  extensionSnapshot: ExtensionSettingsSnapshot;
  onDraft: (text: string) => void;
  children: ReactNode;
}) {
  const navigate = useNavigate();
  const translateActive = Boolean(
    extensionSnapshot.installedFeatures.translate && extensionSnapshot.features.translate,
  );

  const services = useMemo<Partial<ExtensionServiceMap>>(
    () =>
      translateActive
        ? {
            "text.translate@1": {
              openWithText: (text: string) => {
                onDraft(text);
                navigate(tabPath("translate"));
              },
              translate: (text: string, source: string, target: string) =>
                api.translate(text, source, target),
            },
          }
        : {},
    [navigate, onDraft, translateActive],
  );

  const handleSetSetting = useCallback(
    (extId: FeatureId, key: string, value: unknown) =>
      applyExtensionSetting(mainState, extId, key, value),
    [mainState],
  );

  return (
    <ExtensionHostProvider
      settingsSnapshot={extensionSnapshot}
      services={services}
      onSetSetting={handleSetSetting}
    >
      {children}
    </ExtensionHostProvider>
  );
}
