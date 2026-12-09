import { useId, useRef, useState } from "react";

import { api } from "@shared/api";
import { ghostButtonClass, settingsCardClass } from "./controls";

const dangerButtonClass =
  "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-[color-mix(in_srgb,var(--color-warn)_42%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-warn)_14%,var(--color-surface))] px-3 py-[7px] text-[12px] tracking-[0.01em] text-warn transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-warn)_68%,var(--color-line))] enabled:hover:bg-[color-mix(in_srgb,var(--color-warn)_22%,var(--color-surface))] disabled:opacity-55";

export function DataSection({ run }: { run: (action: () => Promise<void>) => void }) {
  const popoverId = useId();
  const popoverRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const [busy, setBusy] = useState(false);

  const closePopover = () => {
    popoverRef.current?.hidePopover?.();
    triggerRef.current?.focus();
  };

  const handleConfirm = () => {
    if (busy) return;
    setBusy(true);
    run(async () => {
      try {
        try {
          window.localStorage.clear();
          window.sessionStorage.clear();
        } catch {
          /* ignore storage access errors */
        }
        await api.resetAllData();
      } catch (err) {
        setBusy(false);
        popoverRef.current?.hidePopover?.();
        throw err;
      }
    });
  };

  return (
    <section className={settingsCardClass}>
      <div className="flex items-baseline justify-between gap-2">
        <span className="text-[13px] tracking-tight text-ink">Данные</span>
        <span className="truncate font-mono text-[10px] text-faint">
          %APPDATA%\app.lumen.desktop
        </span>
      </div>
      <p className="mt-1 mb-0 text-[12px] leading-relaxed text-faint">
        Настройки, буфер обмена, заметки, чаты и профили устройств хранятся локально.
      </p>

      <div className="mt-3 flex items-center gap-2">
        <button
          ref={triggerRef}
          type="button"
          popoverTarget={popoverId}
          disabled={busy}
          className={dangerButtonClass}
        >
          {busy ? "Очистка…" : "Очистить все данные"}
        </button>
      </div>

      <div
        ref={popoverRef}
        id={popoverId}
        popover="auto"
        className="confirm-popover"
        aria-labelledby={`${popoverId}-title`}
        aria-describedby={`${popoverId}-desc`}
      >
        <h3 id={`${popoverId}-title`} className="m-0 text-[13px] font-medium text-ink">
          Очистить все данные?
        </h3>
        <p id={`${popoverId}-desc`} className="mt-1.5 mb-0 text-[12px] leading-relaxed text-muted">
          Удалятся настройки, автозапуск, история буфера, заметки, чаты и профили устройств. После
          этого Lumen перезапустится.
        </p>
        <div className="mt-3.5 flex items-center justify-end gap-2">
          <button
            type="button"
            className={ghostButtonClass}
            disabled={busy}
            onClick={closePopover}
          >
            Отмена
          </button>
          <button
            type="button"
            className={dangerButtonClass}
            disabled={busy}
            onClick={handleConfirm}
          >
            {busy ? "Очистка…" : "Очистить"}
          </button>
        </div>
      </div>
    </section>
  );
}
