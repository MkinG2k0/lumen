import { useCallback, useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { check, type Update } from "@tauri-apps/plugin-updater";

import { devLog } from "@shared/lib/dev-log";
import {
  formatUpdaterError,
  type UpdatePhase,
  type UpdateProgress,
} from "@shared/lib/updater";
import { notify } from "@shared/notifications";

export type UpdaterState = {
  supported: boolean;
  currentVersion: string | null;
  phase: UpdatePhase;
  availableVersion: string | null;
  notes: string | null;
  progress: UpdateProgress | null;
  error: string | null;
  checkForUpdate: () => Promise<void>;
  installUpdate: () => Promise<void>;
};

const STARTUP_CHECK_DELAY_MS = 2500;

export function useUpdater(enabled: boolean): UpdaterState {
  const [currentVersion, setCurrentVersion] = useState<string | null>(null);
  const [phase, setPhase] = useState<UpdatePhase>("idle");
  const [availableVersion, setAvailableVersion] = useState<string | null>(null);
  const [notes, setNotes] = useState<string | null>(null);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [error, setError] = useState<string | null>(null);

  const updateRef = useRef<Update | null>(null);
  const phaseRef = useRef<UpdatePhase>("idle");
  const mountedRef = useRef(true);

  const setPhaseSync = useCallback((next: UpdatePhase) => {
    phaseRef.current = next;
    setPhase(next);
  }, []);

  const replaceHandle = useCallback((next: Update | null) => {
    const prev = updateRef.current;
    updateRef.current = next;
    if (prev && prev !== next) {
      void prev.close().catch(() => undefined);
    }
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      replaceHandle(null);
    };
  }, [replaceHandle]);

  useEffect(() => {
    if (!enabled) return;
    let active = true;
    void getVersion()
      .then((version) => {
        if (active) setCurrentVersion(version);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [enabled]);

  useEffect(() => {
    if (!enabled) return;
    let active = true;
    const timer = window.setTimeout(() => {
      if (phaseRef.current !== "idle") return;
      void check()
        .then((update) => {
          if (!active || !mountedRef.current) {
            if (update) void update.close().catch(() => undefined);
            return;
          }
          if (!update) {
            devLog("updater: тихая проверка — обновлений нет");
            return;
          }
          replaceHandle(update);
          setAvailableVersion(update.version);
          setNotes(update.body ?? null);
          setError(null);
          setPhaseSync("available");
          notify.info(`Доступно обновление v${update.version}`, "Открой настройки для установки", {
            source: "Обновления",
            durationMs: 5000,
          });
        })
        .catch((reason: unknown) => {
          devLog(`updater: тихая проверка пропущена (${formatUpdaterError(reason)})`);
        });
    }, STARTUP_CHECK_DELAY_MS);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [enabled, replaceHandle, setPhaseSync]);

  const checkForUpdate = useCallback(async () => {
    if (!enabled) return;
    if (phaseRef.current === "checking" || phaseRef.current === "downloading") return;
    setPhaseSync("checking");
    setError(null);
    setProgress(null);
    try {
      const update = await check();
      if (!mountedRef.current) {
        if (update) void update.close().catch(() => undefined);
        return;
      }
      if (update) {
        replaceHandle(update);
        setAvailableVersion(update.version);
        setNotes(update.body ?? null);
        setPhaseSync("available");
        return;
      }
      replaceHandle(null);
      setAvailableVersion(null);
      setNotes(null);
      setPhaseSync("up-to-date");
    } catch (reason: unknown) {
      if (!mountedRef.current) return;
      setError(formatUpdaterError(reason));
      setPhaseSync("error");
    }
  }, [enabled, replaceHandle, setPhaseSync]);

  const installUpdate = useCallback(async () => {
    const update = updateRef.current;
    if (!enabled || !update) return;
    if (phaseRef.current === "downloading") return;
    setPhaseSync("downloading");
    setError(null);
    setProgress({ downloaded: 0, total: null });
    let downloaded = 0;
    let total: number | null = null;
    try {
      await update.downloadAndInstall((event) => {
        if (!mountedRef.current) return;
        if (event.event === "Started") {
          total = event.data.contentLength ?? null;
          downloaded = 0;
          setProgress({ downloaded, total });
          return;
        }
        if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          setProgress({ downloaded, total });
          return;
        }
        if (event.event === "Finished") {
          setProgress({ downloaded: total ?? downloaded, total });
        }
      });
    } catch (reason: unknown) {
      if (!mountedRef.current) return;
      setError(formatUpdaterError(reason));
      setPhaseSync("error");
    }
  }, [enabled, setPhaseSync]);

  if (!enabled) {
    return {
      supported: false,
      currentVersion: null,
      phase: "idle",
      availableVersion: null,
      notes: null,
      progress: null,
      error: null,
      checkForUpdate: async () => {},
      installUpdate: async () => {},
    };
  }

  return {
    supported: true,
    currentVersion,
    phase,
    availableVersion,
    notes,
    progress,
    error,
    checkForUpdate,
    installUpdate,
  };
}
