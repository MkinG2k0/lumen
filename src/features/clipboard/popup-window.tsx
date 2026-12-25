import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import {
  ExtensionHostProvider,
  registerBuiltinExtensions,
  type ExtensionSettingsSnapshot,
} from "@entities/extension";
import {
  defaultFeatures,
  defaultInstalled,
  effectiveFeatures,
  resolveInstalledFeatures,
} from "@entities/feature";
import { api, desktop } from "@shared/api";
import {
  defaultClipboardLayout,
  isClipboardLayout,
  type ClipboardLayout,
  type ExtensionSettingsMap,
  type Features,
} from "@shared/model/types";
import { ClipboardScreen } from "./screen";

registerBuiltinExtensions();

type PopupPrefs = {
  layout: ClipboardLayout;
  showSaveButton: boolean;
  saveDir: string;
  obsidianPath: string;
  obsidianAppendLast: boolean;
  installedFeatures: Features;
  features: Features;
  extensionSettings: ExtensionSettingsMap;
};

function defaultPopupPrefs(): PopupPrefs {
  const installed = defaultInstalled();
  return {
    layout: defaultClipboardLayout(),
    showSaveButton: true,
    saveDir: "",
    obsidianPath: "",
    obsidianAppendLast: true,
    installedFeatures: installed,
    features: effectiveFeatures(defaultFeatures(), installed),
    extensionSettings: {},
  };
}

export function ClipboardPopupWindow() {
  const [active, setActive] = useState(true);
  const [prefs, setPrefs] = useState<PopupPrefs>(defaultPopupPrefs);
  const activeRef = useRef(active);
  activeRef.current = active;
  const rafIdsRef = useRef<number[]>([]);

  const cancelPendingReady = useCallback(() => {
    for (const id of rafIdsRef.current) {
      window.cancelAnimationFrame(id);
    }
    rafIdsRef.current = [];
  }, []);

  const loadPrefs = useCallback(() => {
    void api
      .windowPrefs()
      .then((raw) => {
        const nextInstalled = resolveInstalledFeatures(raw.installedFeatures, raw.features);
        const nextFeatures = effectiveFeatures(
          { ...defaultFeatures(), ...raw.features },
          nextInstalled,
        );
        setPrefs({
          layout:
            typeof raw.clipboardLayout === "string" && isClipboardLayout(raw.clipboardLayout)
              ? raw.clipboardLayout
              : defaultClipboardLayout(),
          showSaveButton: raw.clipboardShowSaveButton !== false,
          saveDir: typeof raw.clipboardSaveDir === "string" ? raw.clipboardSaveDir : "",
          obsidianPath: typeof raw.obsidianPath === "string" ? raw.obsidianPath : "",
          obsidianAppendLast: raw.obsidianAppendLast !== false,
          installedFeatures: nextInstalled,
          features: nextFeatures,
          extensionSettings:
            raw.extensionSettings && typeof raw.extensionSettings === "object"
              ? raw.extensionSettings
              : {},
        });
      })
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    loadPrefs();
    if (!desktop()) {
      return;
    }
    let alive = true;
    const stops: Array<() => void> = [];
    const keep = (unlisten: () => void) => {
      if (!alive) unlisten();
      else stops.push(unlisten);
    };
    void listen("clipboard-open", () => {
      if (!alive) return;
      cancelPendingReady();
      setActive(true);
      loadPrefs();
    }).then(keep);
    void listen("clipboard-hide", () => {
      if (!alive) return;
      cancelPendingReady();
      setActive(false);
    }).then(keep);
    return () => {
      alive = false;
      cancelPendingReady();
      stops.forEach((unlisten) => unlisten());
    };
  }, [cancelPendingReady, loadPrefs]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      if (document.querySelector(":popover-open")) return;
      void api.hide();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const handleReady = useCallback(() => {
    if (!desktop() || !activeRef.current) return;
    cancelPendingReady();
    const id1 = window.requestAnimationFrame(() => {
      const id2 = window.requestAnimationFrame(() => {
        rafIdsRef.current = [];
        if (activeRef.current) {
          void api.popupReady("clipboard").catch(() => undefined);
        }
      });
      rafIdsRef.current = [id2];
    });
    rafIdsRef.current = [id1];
  }, [cancelPendingReady]);

  const extensionSnapshot = useMemo<ExtensionSettingsSnapshot>(
    () => ({
      features: prefs.features,
      installedFeatures: prefs.installedFeatures,
      obsidianPath: prefs.obsidianPath,
      obsidianAppendLast: prefs.obsidianAppendLast,
      clipboardLayout: prefs.layout,
      clipboardCloseOnPaste: true,
      audioFollowPlug: true,
      loadColorApps: false,
      upsShowTemperature: false,
      zonesEnabled: false,
      zonesLayout: "",
      extensionSettings: prefs.extensionSettings,
    }),
    [prefs],
  );

  if (!active) {
    return null;
  }

  return (
    <ExtensionHostProvider
      settingsSnapshot={extensionSnapshot}
      onSetSetting={(extId, key, value) =>
        api.setExtensionSetting(extId, key, value).then(() => undefined)
      }
    >
      <ClipboardScreen
        popup
        layout={prefs.layout}
        showSaveButton={prefs.showSaveButton}
        saveDir={prefs.saveDir}
        onReady={handleReady}
        onRememberSaveDir={async (dir) => {
          if (!desktop()) {
            setPrefs((prev) => ({ ...prev, saveDir: dir }));
            return;
          }
          const next = await api.setClipboardSaveDir(dir);
          setPrefs((prev) => ({
            ...prev,
            saveDir: typeof next.clipboardSaveDir === "string" ? next.clipboardSaveDir : dir,
          }));
        }}
        onHide={() => void api.hide()}
      />
    </ExtensionHostProvider>
  );
}
