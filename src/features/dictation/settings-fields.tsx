import { useEffect, useId, useState } from "react";

import { applyExtensionSetting, useMainState } from "@entities/app";
import { SettingToggle, settingsInputClass } from "@pages/settings/controls";
import { api, desktop } from "@shared/api";
import { formatHotkey, resolveHotkey } from "@shared/lib/hotkeys";
import { Select } from "@shared/ui";

const MODEL_STATE_LABEL = {
  idle: "Модель загрузится при первом запуске голосового ввода.",
  loading: "Подготавливаем модель распознавания…",
  ready: "Модель готова. Распознавание работает локально.",
  error: "Не удалось подготовить модель. Удерживайте Alt + Пробел, чтобы повторить.",
};

export function DictationSettingsFields({ onError }: { onError: (message: string) => void }) {
  const state = useMainState();
  const settings = state.extensionSettings.dictation;
  const enabled = state.features.dictation;
  const doubleTapLock = settings?.doubleTapLock !== false;
  const savedStopWord = typeof settings?.stopWord === "string" ? settings.stopWord : "стоп";
  const [stopWordDraft, setStopWordDraft] = useState(savedStopWord);
  const shortcut = formatHotkey(resolveHotkey(state.hotkeys, "dictation.hold"))
    .replace("Space", "Пробел")
    .replace(/\+/g, " + ");
  const [saving, setSaving] = useState(false);
  const [status, setStatus] = useState<Awaited<ReturnType<typeof api.dictationStatus>>>();
  const positionLabelId = useId();
  const languageLabelId = useId();
  const stopWordInputId = useId();

  useEffect(() => {
    setStopWordDraft(savedStopWord);
  }, [savedStopWord]);

  useEffect(() => {
    if (!enabled || !desktop()) return;

    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    const readStatus = async () => {
      try {
        const next = await api.dictationStatus();
        if (active) setStatus(next);
      } catch {
        if (active) setStatus(undefined);
      } finally {
        if (active) timer = setTimeout(readStatus, 1000);
      }
    };
    void readStatus();

    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [enabled]);

  async function save(
    key: "hudPosition" | "language" | "doubleTapLock" | "stopWord",
    value: string | boolean,
  ) {
    setSaving(true);
    onError("");
    try {
      await applyExtensionSetting(state, "dictation", key, value);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "Не удалось сохранить настройку");
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="flex flex-col gap-3">
      {shortcut ? (
        <p className="m-0 text-[12px] leading-relaxed text-faint">
          Удерживайте <kbd className="font-mono text-ink">{shortcut}</kbd> и говорите.
          Отпустите клавиши, чтобы вставить текст. Если поля ввода нет, текст попадёт в буфер обмена.
        </p>
      ) : (
        <p className="m-0 text-[12px] leading-relaxed text-faint">
          Назначьте сочетание клавиш для диктовки в настройках фичи.
        </p>
      )}
      <div className="flex flex-col gap-1">
        <span id={positionLabelId} className="text-[12px] text-muted">
          Положение текста
        </span>
        <Select
          aria-labelledby={positionLabelId}
          value={settings?.hudPosition === "above-input" ? "above-input" : "center"}
          disabled={saving}
          options={[
            { value: "center", label: "Снизу по центру (над тулбаром)" },
            { value: "above-input", label: "Над полем ввода" },
          ]}
          onChange={(value) => void save("hudPosition", value)}
        />
      </div>
      <div className="flex flex-col gap-1">
        <span id={languageLabelId} className="text-[12px] text-muted">
          Язык распознавания
        </span>
        <Select
          aria-labelledby={languageLabelId}
          value={settings?.language === "en" ? "en" : "ru"}
          disabled={saving}
          options={[
            { value: "ru", label: "Русский" },
            { value: "en", label: "Английский" },
          ]}
          onChange={(value) => void save("language", value)}
        />
      </div>
      <div className="flex flex-col gap-1">
        <label htmlFor={stopWordInputId} className="text-[12px] text-muted">
          Стоп-слово
        </label>
        <input
          id={stopWordInputId}
          type="text"
          className={settingsInputClass}
          value={stopWordDraft}
          disabled={saving}
          placeholder="стоп (пусто — отключить)"
          maxLength={64}
          onChange={(event) => setStopWordDraft(event.target.value)}
          onBlur={() => {
            const next = stopWordDraft.trim();
            if (next !== savedStopWord) {
              setStopWordDraft(next);
              void save("stopWord", next);
            }
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.currentTarget.blur();
            }
          }}
        />
        <span className="text-[11px] leading-relaxed text-faint">
          Скажите это слово в конце фразы, чтобы завершить распознавание. Само слово не вставляется.
        </span>
      </div>
      <div className="-mx-2 pt-0.5">
        <SettingToggle
          label="Закреплять двойным нажатием"
          hint={
            shortcut
              ? `Дважды нажмите ${shortcut}, чтобы говорить без удержания; повторное нажатие завершит ввод.`
              : "Двойное нажатие хоткея закрепляет запись; повторное нажатие завершает ввод."
          }
          on={doubleTapLock}
          onToggle={() => {
            if (!saving) void save("doubleTapLock", !doubleTapLock);
          }}
        />
      </div>
      {enabled && status ? (
        <p role="status" className="m-0 text-[12px] leading-relaxed text-faint">
          {MODEL_STATE_LABEL[status.state]}
          {status.state === "error" && status.error ? <span className="block">{status.error}</span> : null}
        </p>
      ) : null}
    </div>
  );
}

export function DictationScreen() {
  const [error, setError] = useState("");

  return (
    <section className="flex flex-col gap-3 p-4">
      {error ? <p role="alert" className="m-0 text-[12px] text-warn">{error}</p> : null}
      <DictationSettingsFields onError={setError} />
    </section>
  );
}
