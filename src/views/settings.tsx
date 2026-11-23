import { useState } from "react";

import { FEATURES, type FeatureId, type Features, type KeyStatus } from "../types";

export function SettingsView({
  status,
  busy,
  closeOutside,
  autostart,
  features,
  onCloseOutside,
  onAutostart,
  onFeature,
  onSave,
  onImport,
  onClear,
}: {
  status: KeyStatus | null;
  busy: boolean;
  closeOutside: boolean;
  autostart: boolean;
  features: Features;
  onCloseOutside: (value: boolean) => Promise<void>;
  onAutostart: (value: boolean) => Promise<void>;
  onFeature: (id: FeatureId, value: boolean) => Promise<void>;
  onSave: (key: string) => Promise<void>;
  onImport: () => Promise<void>;
  onClear: () => Promise<void>;
}) {
  const [key, setKey] = useState("");
  const [error, setError] = useState("");

  const run = (action: () => Promise<void>) => {
    setError("");
    void action().catch((reason: unknown) => {
      setError(reason instanceof Error ? reason.message : "Не сохранилось");
    });
  };

  return (
    <div className="flex flex-col gap-4 px-1 pt-1">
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
      <div>
        <p className="text-[12px] text-faint">Ключ входа Grok</p>
        <p className="mt-2 text-[13px] leading-relaxed text-muted">
          По нему читается недельный лимит и отвечает чат в панели. Обычный ключ API xAI этот
          процент не отдаёт.
        </p>
      </div>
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
      </div>
      {status?.saved && (
        <div className="flex items-center gap-4">
          <p className="font-mono text-[12px] text-muted">Сохранён {status.hint}</p>
          <button className="quiet" disabled={busy} onClick={() => run(onClear)}>
            Удалить
          </button>
        </div>
      )}
      {error && <p className="text-[12px] leading-relaxed text-muted">{error}</p>}
      <p className="text-[12px] leading-relaxed text-faint">
        Ключ лежит только в данных Lumen на этом компьютере. В чат и в интерфейс целиком он не
        возвращается. Если grok login уже выполнен, вторая кнопка забирает ключ из локального файла
        входа.
      </p>
    </div>
  );
}
