import { useState } from "react";

import { useMainState } from "@entities/app";
import { clampDock } from "@features/taskbar";
import { api, desktop } from "@shared/api";

export function SensorsSettingsFields() {
  const mainState = useMainState();
  const [error, setError] = useState("");

  const customDockEnabled = mainState.features.taskbar && !mainState.taskbarShown;
  const showInToolbar = Boolean(mainState.dock.sensors);

  const toggleShowInToolbar = () => {
    setError("");
    const next = clampDock({
      ...mainState.dock,
      sensors: !showInToolbar,
    });
    mainState.setDock(next);
    if (desktop()) {
      void api.setDock(next).catch((err: unknown) => {
        setError(err instanceof Error ? err.message : "Не удалось сохранить настройку тулбара");
      });
    }
  };

  return (
    <div className="flex flex-col gap-3">
      {error ? <p className="m-0 text-[11.5px] text-warn-soft">{error}</p> : null}

      <button
        type="button"
        aria-pressed={showInToolbar}
        onClick={toggleShowInToolbar}
        className="flex w-full items-center justify-between gap-3 rounded-xl border border-line bg-surface px-3 py-2.5 text-left transition-colors hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] hover:bg-[var(--color-hover)]"
      >
        <div className="min-w-0 flex-1">
          <div className="text-[12.5px] font-medium text-ink">Отображать на тулбаре</div>
          <div className="mt-0.5 text-[11px] leading-snug text-faint">
            {customDockEnabled
              ? "Панель нагрузки ПК (CPU, память, диск, сеть, GPU) слева от тулбара приложений по данным датчиков."
              : "Панель нагрузки ПК появится слева от тулбара приложений, когда кастомный тулбар будет включён."}
          </div>
        </div>
        <span
          className={`relative inline-flex h-[18px] w-[32px] shrink-0 items-center rounded-full transition-colors ${
            showInToolbar ? "bg-signal" : "bg-[rgba(255,255,255,0.14)]"
          }`}
          aria-hidden="true"
        >
          <span
            className={`inline-block size-[14px] rounded-full bg-white shadow transition-transform ${
              showInToolbar ? "translate-x-[16px]" : "translate-x-[2px]"
            }`}
          />
        </span>
      </button>
    </div>
  );
}
