import { useState } from "react";

import { ExpandIcon } from "../icons";
import { FEATURES, type FeatureId, type Features, type KeyStatus } from "../types";

export function SettingsView({
  status,
  busy,
  closeOutside,
  hotkeyHints,
  autostart,
  features,
  onCloseOutside,
  onHotkeyHints,
  onAutostart,
  onFeature,
  onSave,
  onImport,
  onClear,
}: {
  status: KeyStatus | null;
  busy: boolean;
  closeOutside: boolean;
  hotkeyHints: boolean;
  autostart: boolean;
  features: Features;
  onCloseOutside: (value: boolean) => Promise<void>;
  onHotkeyHints: (value: boolean) => Promise<void>;
  onAutostart: (value: boolean) => Promise<void>;
  onFeature: (id: FeatureId, value: boolean) => Promise<void>;
  onSave: (key: string) => Promise<void>;
  onImport: () => Promise<void>;
  onClear: () => Promise<void>;
}) {
  const [key, setKey] = useState("");
  const [keyOpen, setKeyOpen] = useState(false);
  const [error, setError] = useState("");

  const run = (action: () => Promise<void>) => {
    setError("");
    void action().catch((reason: unknown) => {
      setError(reason instanceof Error ? reason.message : "Не сохранилось");
    });
  };

  return (
    <div className="flex flex-col gap-4 px-1 pt-1">
      {error ? <p className="px-2 text-[12px] leading-relaxed text-muted">{error}</p> : null}
      <button
        type="button"
        className="row"
        aria-pressed={autostart}
        onClick={() => run(() => onAutostart(!autostart))}
      >
        <span className="min-w-0">
          <span className="block text-[13px] text-ink">Автозапуск</span>
          <span className="mt-1 block text-[12px] leading-relaxed text-faint">
            Стартует вместе с Windows и остаётся в трее, не открывая панель.
          </span>
        </span>
        <span className="shrink-0 font-mono text-[11px] text-muted">{autostart ? "вкл" : "выкл"}</span>
      </button>
      <button
        type="button"
        className="row"
        aria-pressed={closeOutside}
        onClick={() => run(() => onCloseOutside(!closeOutside))}
      >
        <span className="min-w-0">
          <span className="block text-[13px] text-ink">Закрывать при клике вне области</span>
          <span className="mt-1 block text-[12px] leading-relaxed text-faint">
            Окно прячется, если нажать мимо него. Буфер прячется и без этой настройки. Закреплённое
            остаётся на месте.
          </span>
        </span>
        <span className="shrink-0 font-mono text-[11px] text-muted">{closeOutside ? "вкл" : "выкл"}</span>
      </button>
      <button
        type="button"
        className="row"
        aria-pressed={hotkeyHints}
        onClick={() => run(() => onHotkeyHints(!hotkeyHints))}
      >
        <span className="min-w-0">
          <span className="block text-[13px] text-ink">Подсказки горячих клавиш</span>
          <span className="mt-1 block text-[12px] leading-relaxed text-faint">
            Строка внизу с Alt+X и Alt+V. Выключи, если уже помнишь сочетания.
          </span>
        </span>
        <span className="shrink-0 font-mono text-[11px] text-muted">{hotkeyHints ? "вкл" : "выкл"}</span>
      </button>
      <div className="flex flex-col">
        <p className="px-2 pb-1 text-[12px] text-faint">Фичи</p>
        {FEATURES.map((feature) => (
          <button
            key={feature.id}
            type="button"
            className="row"
            aria-pressed={features[feature.id]}
            onClick={() => run(() => onFeature(feature.id, !features[feature.id]))}
          >
            <span className="text-[13px]">{feature.label}</span>
            <span className="shrink-0 font-mono text-[11px] text-muted">
              {features[feature.id] ? "вкл" : "выкл"}
            </span>
          </button>
        ))}
      </div>
      <div className="flex flex-col">
        <button
          type="button"
          className="row"
          aria-expanded={keyOpen}
          onClick={() => setKeyOpen((open) => !open)}
        >
          <span className="text-[13px]">Ключ входа Grok</span>
          <span className="flex shrink-0 items-center gap-2">
            <span className="font-mono text-[11px] text-muted">{status?.saved ? status.hint : "нет"}</span>
            <ExpandIcon open={keyOpen} />
          </span>
        </button>
        {keyOpen && (
          <div className="flex flex-col gap-4 px-2 pt-2">
            <p className="text-[13px] leading-relaxed text-muted">
              По нему читается недельный лимит и отвечает чат. Обычный ключ API xAI этот процент не
              отдаёт. Ключ остаётся только на этом компьютере.
            </p>
            <input
              className="field"
              type="password"
              autoComplete="off"
              spellCheck={false}
              placeholder="Вставь ключ"
              value={key}
              onChange={(event) => setKey(event.target.value)}
            />
            <div className="flex gap-4">
              <button
                className="quiet"
                disabled={busy || key.trim().length === 0}
                onClick={() =>
                  run(async () => {
                    await onSave(key.trim());
                    setKey("");
                  })
                }
              >
                Сохранить
              </button>
              <button className="quiet" disabled={busy} onClick={() => run(onImport)}>
                Взять из grok login
              </button>
              {status?.saved && (
                <button className="quiet" disabled={busy} onClick={() => run(onClear)}>
                  Удалить
                </button>
              )}
            </div>
            {error && <p className="text-[12px] leading-relaxed text-muted">{error}</p>}
          </div>
        )}
      </div>
    </div>
  );
}
