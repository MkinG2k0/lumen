import { useState } from "react";

import type { KeyStatus } from "../types";

export function SettingsView({
  status,
  busy,
  onSave,
  onImport,
  onClear,
}: {
  status: KeyStatus | null;
  busy: boolean;
  onSave: (key: string) => Promise<void>;
  onImport: () => Promise<void>;
  onClear: () => Promise<void>;
}) {
  const [key, setKey] = useState("");
  const [error, setError] = useState("");

  const run = (action: () => Promise<void>) => {
    setError("");
    void action().catch((reason: unknown) => {
      setError(reason instanceof Error ? reason.message : "Ключ не сохранился");
    });
  };

  return (
    <div className="flex flex-col gap-4 px-1 pt-1">
      <div>
        <p className="text-[12px] text-faint">Ключ входа Grok</p>
        <p className="mt-2 text-[13px] leading-relaxed text-muted">
          По нему читается недельный лимит с дашборда: процент включённого расхода, дата сброса и
          разбивка по продуктам. Обычный ключ API xAI этот процент не отдаёт.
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
