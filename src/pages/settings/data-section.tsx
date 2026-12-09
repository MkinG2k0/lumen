import { useId, useRef, useState, type ChangeEvent } from "react";

import { api, desktop } from "@shared/api";
import { notify } from "@shared/notifications";
import { applyImportedConfig, collectFrontendConfig, previewConfigSummary } from "./config-bundle";
import { ghostButtonClass, primaryButtonClass, settingsCardClass } from "./controls";

const dangerButtonClass =
  "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-[color-mix(in_srgb,var(--color-warn)_42%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-warn)_14%,var(--color-surface))] px-3 py-[7px] text-[12px] tracking-[0.01em] text-warn transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-warn)_68%,var(--color-line))] enabled:hover:bg-[color-mix(in_srgb,var(--color-warn)_22%,var(--color-surface))] disabled:opacity-55";

type PendingImport = {
  rawJson: string;
  sections: string[];
  appVersion: string;
};

export function DataSection({ run }: { run: (action: () => Promise<void>) => void }) {
  const popoverId = useId();
  const popoverRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [transferBusy, setTransferBusy] = useState<"export" | "import" | null>(null);
  const [pendingImport, setPendingImport] = useState<PendingImport | null>(null);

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

  const handleExport = () => {
    if (transferBusy) return;
    setTransferBusy("export");
    run(async () => {
      try {
        const frontend = collectFrontendConfig() as unknown as Record<string, unknown>;
        const content = await api.exportConfigBundle(frontend);
        if (desktop()) {
          await api.holdDismiss(true);
          try {
            const saved = await api.exportConfigSaveDialog(content);
            if (saved) {
              notify.success("Профиль настроек экспортирован", undefined, { source: "Настройки" });
            }
          } finally {
            await api.holdDismiss(false);
          }
        } else {
          const blob = new Blob([content], { type: "application/json" });
          const url = URL.createObjectURL(blob);
          const link = document.createElement("a");
          link.href = url;
          link.download = `lumen-profile-${new Date().toISOString().slice(0, 10)}.json`;
          document.body.appendChild(link);
          link.click();
          link.remove();
          URL.revokeObjectURL(url);
          notify.success("Профиль настроек скачан", undefined, { source: "Настройки" });
        }
      } finally {
        setTransferBusy(null);
      }
    });
  };

  const stageImportText = (rawJson: string) => {
    const summary = previewConfigSummary(rawJson);
    setPendingImport({
      rawJson,
      sections: summary.sections,
      appVersion: summary.appVersion,
    });
  };

  const handlePickImport = () => {
    if (transferBusy) return;
    if (!desktop()) {
      fileInputRef.current?.click();
      return;
    }
    setTransferBusy("import");
    run(async () => {
      try {
        await api.holdDismiss(true);
        const rawJson = await api.importConfigOpenDialog();
        if (rawJson) {
          stageImportText(rawJson);
        }
      } finally {
        await api.holdDismiss(false).catch(() => undefined);
        setTransferBusy(null);
      }
    });
  };

  const handleBrowserFile = (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    run(async () => {
      const text = await file.text();
      stageImportText(text);
    });
  };

  const handleApplyImport = () => {
    if (!pendingImport || transferBusy) return;
    const raw = pendingImport.rawJson;
    setTransferBusy("import");
    run(async () => {
      try {
        const result = await api.importConfigBundle(raw);
        applyImportedConfig(result);
        setPendingImport(null);
        notify.success(
          `Импортировано: ${result.sections.join(", ")}`,
          undefined,
          { source: "Настройки" },
        );
        window.setTimeout(() => {
          window.location.reload();
        }, 250);
      } finally {
        setTransferBusy(null);
      }
    });
  };

  return (
    <section className={settingsCardClass}>
      <div className="flex items-baseline justify-between gap-2">
        <span className="text-[13px] tracking-tight text-ink">Данные и профиль</span>
        <span className="truncate font-mono text-[10px] text-faint">
          %APPDATA%\app.lumen.desktop
        </span>
      </div>
      <p className="mt-1 mb-0 text-[12px] leading-relaxed text-faint">
        Экспорт и импорт переносят настройки, темы, хоткеи, тулбар, зоны, профили мыши и панель — без ключей API и истории буфера.
      </p>

      <input
        ref={fileInputRef}
        type="file"
        accept=".json,application/json"
        className="hidden"
        onChange={handleBrowserFile}
      />

      <div className="mt-3 flex flex-wrap items-center gap-2">
        <button
          type="button"
          className={primaryButtonClass}
          disabled={busy || transferBusy != null}
          onClick={handleExport}
        >
          {transferBusy === "export" ? "Экспорт…" : "Экспорт профиля"}
        </button>
        <button
          type="button"
          className={primaryButtonClass}
          disabled={busy || transferBusy != null}
          onClick={handlePickImport}
        >
          {transferBusy === "import" ? "Импорт…" : "Импорт профиля"}
        </button>
        <button
          ref={triggerRef}
          type="button"
          popoverTarget={popoverId}
          disabled={busy || transferBusy != null}
          className={dangerButtonClass}
        >
          {busy ? "Очистка…" : "Очистить все данные"}
        </button>
      </div>

      {pendingImport ? (
        <div className="mt-3 rounded-xl border border-line bg-raised p-2.5">
          <p className="m-0 text-[12px] text-ink">
            Применить профиль{pendingImport.appVersion ? ` (Lumen ${pendingImport.appVersion})` : ""}?
          </p>
          <p className="mt-1 mb-0 text-[11.5px] leading-relaxed text-muted">
            Разделы: {pendingImport.sections.join(", ")}. Ключи, заметки и история чатов останутся нетронутыми.
          </p>
          <div className="mt-2.5 flex items-center justify-end gap-2">
            <button
              type="button"
              className={ghostButtonClass}
              disabled={transferBusy != null}
              onClick={() => setPendingImport(null)}
            >
              Отмена
            </button>
            <button
              type="button"
              className={primaryButtonClass}
              disabled={transferBusy != null}
              onClick={handleApplyImport}
            >
              {transferBusy === "import" ? "Применяю…" : "Применить"}
            </button>
          </div>
        </div>
      ) : null}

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
