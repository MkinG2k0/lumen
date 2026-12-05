import { useEffect, useState } from "react";

import {
  clearAi,
  clearApiKey,
  importApiKey,
  saveAi,
  saveApiKey,
  useMainState,
} from "@entities/app";
import { DEFAULT_AI_ENDPOINT } from "@shared/model/types";
import { ExpandIcon } from "@shared/ui";
import {
  ghostButtonClass,
  primaryButtonClass,
  rowButtonClass,
  settingsCardClass,
  settingsInputClass,
  statusBadgeClass,
} from "./controls";

export function KeysSection({ run }: { run: (action: () => Promise<void>) => void }) {
  const state = useMainState();
  const [key, setKey] = useState("");
  const [keyOpen, setKeyOpen] = useState(false);
  const [aiOpen, setAiOpen] = useState(false);
  const [aiKey, setAiKey] = useState("");
  const [aiEndpoint, setAiEndpoint] = useState(state.aiStatus?.endpoint ?? DEFAULT_AI_ENDPOINT);

  useEffect(() => {
    if (state.aiStatus?.endpoint) setAiEndpoint(state.aiStatus.endpoint);
  }, [state.aiStatus?.endpoint]);

  return (
    <>
      <section className={`${settingsCardClass} !p-1.5`}>
        <button
          type="button"
          className={rowButtonClass}
          aria-expanded={keyOpen}
          onClick={() => setKeyOpen((open) => !open)}
        >
          <span className="text-[13px] tracking-tight text-ink">Ключ входа Grok</span>
          <span className="flex shrink-0 items-center gap-2">
            <span className={statusBadgeClass(Boolean(state.keyStatus?.saved))}>
              {state.keyStatus?.saved ? state.keyStatus.hint : "нет"}
            </span>
            <ExpandIcon open={keyOpen} />
          </span>
        </button>
        {keyOpen && (
          <div className="flex flex-col gap-3 px-2.5 pb-3 pt-1">
            <p className="m-0 text-[12px] leading-relaxed text-faint">
              По нему читается недельный лимит и отвечает чат. Обычный ключ API xAI этот процент не
              отдаёт. Access из grok login живёт около 6 часов — Lumen сам обновляет его через
              refresh. Повторный grok login нужен только если refresh отозван. Ключ остаётся только
              на этом компьютере.
            </p>
            <input
              className={settingsInputClass}
              type="password"
              autoComplete="off"
              spellCheck={false}
              placeholder="Вставь ключ"
              value={key}
              onChange={(event) => setKey(event.target.value)}
            />
            <div className="flex flex-wrap gap-2">
              <button
                className={primaryButtonClass}
                disabled={state.keyBusy || key.trim().length === 0}
                onClick={() =>
                  run(async () => {
                    await saveApiKey(state, key.trim());
                    setKey("");
                  })
                }
              >
                Сохранить
              </button>
              <button
                className={ghostButtonClass}
                disabled={state.keyBusy}
                onClick={() => run(() => importApiKey(state))}
              >
                Взять из grok login
              </button>
              {state.keyStatus?.saved && (
                <button
                  className={ghostButtonClass}
                  disabled={state.keyBusy}
                  onClick={() => run(() => clearApiKey(state))}
                >
                  Удалить
                </button>
              )}
            </div>
          </div>
        )}
      </section>

      <section className={`${settingsCardClass} !p-1.5`}>
        <button
          type="button"
          className={rowButtonClass}
          aria-expanded={aiOpen}
          onClick={() => setAiOpen((open) => !open)}
        >
          <span className="text-[13px] tracking-tight text-ink">ИИ API</span>
          <span className="flex shrink-0 items-center gap-2">
            <span className={statusBadgeClass(Boolean(state.aiStatus?.saved))}>
              {state.aiStatus?.saved ? state.aiStatus.hint : "нет"}
            </span>
            <ExpandIcon open={aiOpen} />
          </span>
        </button>
        {aiOpen && (
          <div className="flex flex-col gap-3 px-2.5 pb-3 pt-1">
            <p className="m-0 text-[12px] leading-relaxed text-faint">
              Ключ и базовый URL для OpenAI-совместимого API (DeepSeek и др.). Пока только хранение
              — вызовы к модели подключим отдельно. Значения остаются на этом компьютере.
            </p>
            <label className="flex flex-col gap-1">
              <span className="font-mono text-[11px] text-muted">эндпоинт</span>
              <input
                className={settingsInputClass}
                type="url"
                autoComplete="off"
                spellCheck={false}
                placeholder={DEFAULT_AI_ENDPOINT}
                value={aiEndpoint}
                onChange={(event) => setAiEndpoint(event.target.value)}
              />
            </label>
            <label className="flex flex-col gap-1">
              <span className="font-mono text-[11px] text-muted">API-ключ</span>
              <input
                className={settingsInputClass}
                type="password"
                autoComplete="off"
                spellCheck={false}
                placeholder={state.aiStatus?.saved ? "Новый ключ или оставь пустым" : "Вставь ключ"}
                value={aiKey}
                onChange={(event) => setAiKey(event.target.value)}
              />
            </label>
            <div className="flex flex-wrap gap-2">
              <button
                className={primaryButtonClass}
                disabled={state.aiBusy || (aiKey.trim().length === 0 && !state.aiStatus?.saved)}
                onClick={() =>
                  run(async () => {
                    await saveAi(state, aiKey.trim(), aiEndpoint.trim() || DEFAULT_AI_ENDPOINT);
                    setAiKey("");
                  })
                }
              >
                Сохранить
              </button>
              {state.aiStatus?.saved && (
                <button
                  className={ghostButtonClass}
                  disabled={state.aiBusy}
                  onClick={() => run(() => clearAi(state))}
                >
                  Удалить
                </button>
              )}
            </div>
          </div>
        )}
      </section>
    </>
  );
}
