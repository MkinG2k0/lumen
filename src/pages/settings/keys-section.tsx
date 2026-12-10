import { useEffect, useState } from "react";

import { clearAi, saveAi, useMainState } from "@entities/app";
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
  const [aiOpen, setAiOpen] = useState(false);
  const [aiKey, setAiKey] = useState("");
  const [aiEndpoint, setAiEndpoint] = useState(state.aiStatus?.endpoint ?? DEFAULT_AI_ENDPOINT);
  const [aiModel, setAiModel] = useState(state.aiStatus?.model ?? "");

  useEffect(() => {
    if (state.aiStatus?.endpoint) setAiEndpoint(state.aiStatus.endpoint);
    if (typeof state.aiStatus?.model === "string") setAiModel(state.aiStatus.model);
  }, [state.aiStatus?.endpoint, state.aiStatus?.model]);

  return (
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
            Ключ и базовый URL для OpenAI-совместимого API (OpenAI, DeepSeek, OpenRouter, Ollama и
            др.) — используется в разделе «Чат». Значения остаются на этом компьютере.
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
            <span className="font-mono text-[11px] text-muted">модель (необязательно)</span>
            <input
              className={settingsInputClass}
              type="text"
              autoComplete="off"
              spellCheck={false}
              placeholder="авто (deepseek-chat / gpt-4o-mini)"
              value={aiModel}
              onChange={(event) => setAiModel(event.target.value)}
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
                  await saveAi(
                    state,
                    aiKey.trim(),
                    aiEndpoint.trim() || DEFAULT_AI_ENDPOINT,
                    aiModel.trim(),
                  );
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
  );
}
