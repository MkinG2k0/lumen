import { useEffect, useState } from "react";

import { applyScreenshotDir, useMainState } from "@entities/app";
import { api } from "@shared/api";
import {
  ghostButtonClass,
  primaryButtonClass,
  settingsInputClass,
} from "@pages/settings/controls";

export function CaptureSettingsFields({ onError }: { onError?: (message: string) => void }) {
  const state = useMainState();
  const [draft, setDraft] = useState(state.screenshotDir);
  const [defaultDir, setDefaultDir] = useState(String.raw`C:\Users\...\Pictures\lumen\screenshot`);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setDraft(state.screenshotDir);
  }, [state.screenshotDir]);

  useEffect(() => {
    let active = true;
    void api
      .screenshotList(1)
      .then((history) => {
        if (active && history.defaultDir) setDefaultDir(history.defaultDir);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  const saveDir = async (next: string | null) => {
    setBusy(true);
    onError?.("");
    try {
      await applyScreenshotDir(state, next);
    } catch (reason) {
      onError?.(reason instanceof Error ? reason.message : "Не удалось сохранить папку");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-col gap-2">
      <span className="block text-[13px] text-ink">Папка сохранения скриншотов</span>
      <span className="block text-[12px] leading-relaxed text-faint">
        Снимки сохраняются в PNG и сразу копируются в буфер обмена. По умолчанию:{" "}
        <span className="font-mono text-[11px] text-muted">{defaultDir}</span>
      </span>
      <input
        className={settingsInputClass}
        spellCheck={false}
        disabled={busy}
        placeholder={defaultDir}
        value={draft}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={() => {
          const next = draft.trim();
          if (next === state.screenshotDir.trim()) return;
          void saveDir(next || null);
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter") event.currentTarget.blur();
        }}
      />
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          className={primaryButtonClass}
          disabled={busy}
          onClick={() => {
            setBusy(true);
            onError?.("");
            void api
              .screenshotPickDir()
              .then((picked) => {
                if (picked) {
                  setDraft(picked);
                  return applyScreenshotDir(state, picked);
                }
                return undefined;
              })
              .catch((reason: unknown) => {
                onError?.(reason instanceof Error ? reason.message : "Не удалось выбрать папку");
              })
              .finally(() => setBusy(false));
          }}
        >
          Выбрать…
        </button>
        <button
          type="button"
          className={ghostButtonClass}
          disabled={busy}
          onClick={() => {
            onError?.("");
            void api.screenshotOpenDir().catch((reason: unknown) => {
              onError?.(reason instanceof Error ? reason.message : "Не удалось открыть папку");
            });
          }}
        >
          Открыть
        </button>
        {state.screenshotDir.trim() ? (
          <button
            type="button"
            className={ghostButtonClass}
            disabled={busy}
            onClick={() => {
              setDraft("");
              void saveDir(null);
            }}
          >
            Сбросить
          </button>
        ) : null}
      </div>
    </div>
  );
}
