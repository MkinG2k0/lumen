import { useId, useRef, useState } from "react";

import { api, desktop } from "@shared/api";
import { ghostButtonClass, settingsCardClass } from "./controls";

const dangerButtonClass =
  "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-[color-mix(in_srgb,var(--color-warn)_42%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-warn)_14%,var(--color-surface))] px-3 py-[7px] text-[12px] tracking-[0.01em] text-warn transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-warn)_68%,var(--color-line))] enabled:hover:bg-[color-mix(in_srgb,var(--color-warn)_22%,var(--color-surface))] disabled:opacity-55";

export function QuitSection({ run }: { run: (action: () => Promise<void>) => void }) {
  const popoverId = useId();
  const popoverRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const [busy, setBusy] = useState(false);

  const closePopover = () => {
    popoverRef.current?.hidePopover?.();
    triggerRef.current?.focus();
  };

  const handleQuit = () => {
    if (busy) return;
    setBusy(true);
    run(async () => {
      try {
        await api.quit();
        if (!desktop()) {
          setBusy(false);
          popoverRef.current?.hidePopover?.();
        }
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
        <span className="text-[13px] tracking-tight text-ink">Программа</span>
      </div>
      <p className="mt-1 mb-0 text-[12px] leading-relaxed text-faint">
        Крестик только прячет окно. Lumen остаётся в трее, пока его не закрыть полностью.
      </p>
      <div className="mt-3">
        <button
          ref={triggerRef}
          type="button"
          popoverTarget={popoverId}
          disabled={busy}
          className={dangerButtonClass}
        >
          {busy ? "Закрываю…" : "Закрыть программу"}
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
          Закрыть программу?
        </h3>
        <p id={`${popoverId}-desc`} className="mt-1.5 mb-0 text-[12px] leading-relaxed text-muted">
          Lumen полностью выйдет: панель, хоткеи и иконка в трее остановятся. Windows вернётся к
          обычному поведению.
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
            onClick={handleQuit}
          >
            {busy ? "Закрываю…" : "Закрыть"}
          </button>
        </div>
      </div>
    </section>
  );
}
