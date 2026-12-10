import { useState } from "react";

import { useMainState } from "@entities/app";
import { clampStartMenu } from "@features/start-menu";
import { api, desktop } from "@shared/api";

export function MediaSettingsFields() {
  const mainState = useMainState();
  const [error, setError] = useState("");

  const customStartEnabled = mainState.features.taskbar && !mainState.winMenu;
  const showInStartMenu = Boolean(mainState.startMenu.showMedia);

  const toggleShowInStartMenu = () => {
    if (!customStartEnabled) return;
    const next = clampStartMenu({
      ...mainState.startMenu,
      showMedia: !showInStartMenu,
    });
    mainState.setStartMenu(next);
    if (desktop()) {
      void api.setStartMenu(next).catch((err: unknown) => {
        setError(
          err instanceof Error ? err.message : "Не удалось сохранить настройку меню «Пуск»",
        );
      });
    }
  };

  return (
    <div className="flex flex-col gap-3">
      {error ? <p className="m-0 text-[11.5px] text-warn-soft">{error}</p> : null}

      <button
        type="button"
        disabled={!customStartEnabled}
        onClick={toggleShowInStartMenu}
        className={`flex items-center justify-between gap-3 rounded-xl border border-line bg-surface px-3 py-2.5 text-left transition-colors ${
          customStartEnabled
            ? "hover:border-line-strong hover:bg-[var(--color-hover)]"
            : "cursor-not-allowed opacity-55"
        }`}
      >
        <div className="min-w-0 flex-1">
          <div className="text-[12.5px] font-medium text-ink">Показывать в меню «Пуск»</div>
          <div className="mt-0.5 text-[11px] leading-snug text-faint">
            {customStartEnabled
              ? "Компактный медиа-плеер слева от кастомного меню «Пуск» с перемоткой и громкостью."
              : "Включите тулбар и кастомное меню «Пуск» в настройках тулбара."}
          </div>
        </div>
        <span
          className={`relative inline-flex h-[18px] w-[32px] shrink-0 items-center rounded-full transition-colors ${
            showInStartMenu && customStartEnabled
              ? "bg-signal"
              : "bg-[rgba(255,255,255,0.14)]"
          }`}
          aria-hidden="true"
        >
          <span
            className={`inline-block size-[14px] rounded-full bg-white shadow transition-transform ${
              showInStartMenu && customStartEnabled ? "translate-x-[16px]" : "translate-x-[2px]"
            }`}
          />
        </span>
      </button>
    </div>
  );
}
