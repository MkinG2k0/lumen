import { useEffect, useState } from "react";

import { ExpandIcon, FeatureIcon, SettingsIcon } from "../icons";
import {
  actionLabel,
  featureHotkeys,
  featureLabel,
  findHotkeyConflict,
  formatHotkey,
  hotkeyFromKeyboardEvent,
  resolveHotkey,
  type HotkeyActionId,
  type Hotkeys,
} from "../lib/hotkeys";
import {
  CLIPBOARD_LAYOUTS,
  DEFAULT_AI_ENDPOINT,
  FEATURES,
  UI_THEMES,
  type AiConfigStatus,
  type ClipboardLayout,
  type FeatureId,
  type Features,
  type KeyStatus,
  type UiTheme,
} from "../types";

const THEME_SWATCHES: Record<UiTheme, [string, string, string]> = {
  graphite: ["#101012", "#2a2a2e", "#d5ddd0"],
  midnight: ["#0c1220", "#243049", "#a8c0ff"],
  ember: ["#14100e", "#332b25", "#e8c4a0"],
  chalk: ["#f4f4f5", "#d4d4d8", "#3f4a3c"],
};

const MIN_W = 420;
const MIN_H = 520;
const MAX_W = 1200;
const MAX_H = 1200;

export function SettingsView({
  status,
  busy,
  aiStatus,
  aiBusy,
  closeOutside,
  hotkeyHints,
  hotkeys,
  theme,
  clipboardLayout,
  autostart,
  windowWidth,
  windowHeight,
  features,
  obsidianPath,
  obsidianAppendLast,
  onCloseOutside,
  onHotkeyHints,
  onHotkey,
  onTheme,
  onClipboardLayout,
  onAutostart,
  onWindowSize,
  onFeature,
  onObsidianPath,
  onObsidianAppendLast,
  onSave,
  onImport,
  onClear,
  onSaveAi,
  onClearAi,
}: {
  status: KeyStatus | null;
  busy: boolean;
  aiStatus: AiConfigStatus | null;
  aiBusy: boolean;
  closeOutside: boolean;
  hotkeyHints: boolean;
  hotkeys: Hotkeys;
  theme: UiTheme;
  clipboardLayout: ClipboardLayout;
  autostart: boolean;
  windowWidth: number;
  windowHeight: number;
  features: Features;
  obsidianPath: string;
  obsidianAppendLast: boolean;
  onCloseOutside: (value: boolean) => Promise<void>;
  onHotkeyHints: (value: boolean) => Promise<void>;
  onHotkey: (action: HotkeyActionId, value: string) => Promise<void>;
  onTheme: (value: UiTheme) => Promise<void>;
  onClipboardLayout: (value: ClipboardLayout) => Promise<void>;
  onAutostart: (value: boolean) => Promise<void>;
  onWindowSize: (width: number, height: number) => Promise<void>;
  onFeature: (id: FeatureId, value: boolean) => Promise<void>;
  onObsidianPath: (path: string) => Promise<void>;
  onObsidianAppendLast: (value: boolean) => Promise<void>;
  onSave: (key: string) => Promise<void>;
  onImport: () => Promise<void>;
  onClear: () => Promise<void>;
  onSaveAi: (apiKey: string, endpoint: string) => Promise<void>;
  onClearAi: () => Promise<void>;
}) {
  const [key, setKey] = useState("");
  const [featuresOpen, setFeaturesOpen] = useState(false);
  const [featureSettings, setFeatureSettings] = useState<FeatureId | null>(null);
  const [keyOpen, setKeyOpen] = useState(false);
  const [aiOpen, setAiOpen] = useState(false);
  const [aiKey, setAiKey] = useState("");
  const [aiEndpoint, setAiEndpoint] = useState(aiStatus?.endpoint ?? DEFAULT_AI_ENDPOINT);
  const [obsidianDraft, setObsidianDraft] = useState(obsidianPath);
  const [error, setError] = useState("");
  const [widthDraft, setWidthDraft] = useState(String(windowWidth));
  const [heightDraft, setHeightDraft] = useState(String(windowHeight));

  useEffect(() => {
    if (aiStatus?.endpoint) setAiEndpoint(aiStatus.endpoint);
  }, [aiStatus?.endpoint]);

  useEffect(() => {
    setObsidianDraft(obsidianPath);
  }, [obsidianPath]);

  useEffect(() => {
    setWidthDraft(String(windowWidth));
    setHeightDraft(String(windowHeight));
  }, [windowWidth, windowHeight]);

  const run = (action: () => Promise<void>) => {
    setError("");
    void action().catch((reason: unknown) => {
      setError(reason instanceof Error ? reason.message : "Не сохранилось");
    });
  };

  const commitSize = () => {
    const width = Number(widthDraft);
    const height = Number(heightDraft);
    if (!Number.isFinite(width) || !Number.isFinite(height)) {
      setWidthDraft(String(windowWidth));
      setHeightDraft(String(windowHeight));
      return;
    }
    const nextW = Math.round(Math.min(MAX_W, Math.max(MIN_W, width)));
    const nextH = Math.round(Math.min(MAX_H, Math.max(MIN_H, height)));
    setWidthDraft(String(nextW));
    setHeightDraft(String(nextH));
    if (nextW === windowWidth && nextH === windowHeight) return;
    run(() => onWindowSize(nextW, nextH));
  };

  return (
    <div className="view-stack">
      {error ? (
        <section className="surface is-warn">
          <p className="m-0 text-[12px] leading-relaxed text-muted">{error}</p>
        </section>
      ) : null}

      <section className="surface">
        <div className="view-summary !px-0">
          <span>тема</span>
          <span className="text-faint">{UI_THEMES.find((item) => item.id === theme)?.label}</span>
        </div>
        <div className="theme-grid mt-1">
          {UI_THEMES.map((item) => {
            const [panel, line, signal] = THEME_SWATCHES[item.id];
            return (
              <button
                key={item.id}
                type="button"
                className="theme-card"
                aria-pressed={theme === item.id}
                onClick={() => run(() => onTheme(item.id))}
              >
                <span className="theme-swatch" aria-hidden="true">
                  <i style={{ background: panel }} />
                  <i style={{ background: line }} />
                  <i style={{ background: signal }} />
                </span>
                <span className="theme-card-label">{item.label}</span>
                <span className="theme-card-hint">{item.hint}</span>
              </button>
            );
          })}
        </div>
      </section>

      <section className="surface !p-1.5">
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
          <span className={`device-chip shrink-0 ${autostart ? "is-charge" : "is-off"}`}>
            {autostart ? "вкл" : "выкл"}
          </span>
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
          <span className={`device-chip shrink-0 ${closeOutside ? "is-charge" : "is-off"}`}>
            {closeOutside ? "вкл" : "выкл"}
          </span>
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
              Строка внизу с текущими сочетаниями панели и буфера. Выключи, если уже помнишь.
            </span>
          </span>
          <span className={`device-chip shrink-0 ${hotkeyHints ? "is-charge" : "is-off"}`}>
            {hotkeyHints ? "вкл" : "выкл"}
          </span>
        </button>
        <div className="row !items-start">
          <span className="min-w-0">
            <span className="block text-[13px] text-ink">Вид буфера</span>
            <span className="mt-1 block text-[12px] leading-relaxed text-faint">
              Сетка показывает больше записей сразу. Список — как раньше, на всю ширину.
            </span>
            <div className="seg mt-3" role="group" aria-label="Вид буфера">
              {CLIPBOARD_LAYOUTS.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  aria-pressed={clipboardLayout === item.id}
                  title={item.hint}
                  onClick={() => {
                    if (clipboardLayout === item.id) return;
                    void run(() => onClipboardLayout(item.id));
                  }}
                >
                  {item.label}
                </button>
              ))}
            </div>
          </span>
        </div>
      </section>

      <section className="surface">
        <span className="block text-[13px] tracking-tight text-ink">Размер окна</span>
        <span className="mt-1 block text-[12px] leading-relaxed text-faint">
          Фиксированная ширина и высота. Без закрепа Alt+X ставит окно по центру монитора курсора; для своей точки — закрепи.
        </span>
        <div className="mt-3 flex items-center gap-3">
          <label className="flex min-w-0 flex-1 flex-col gap-1">
            <span className="font-mono text-[11px] text-muted">ширина</span>
            <input
              className="field"
              type="number"
              inputMode="numeric"
              min={MIN_W}
              max={MAX_W}
              step={10}
              value={widthDraft}
              onChange={(event) => setWidthDraft(event.target.value)}
              onBlur={commitSize}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.currentTarget.blur();
                }
              }}
            />
          </label>
          <label className="flex min-w-0 flex-1 flex-col gap-1">
            <span className="font-mono text-[11px] text-muted">высота</span>
            <input
              className="field"
              type="number"
              inputMode="numeric"
              min={MIN_H}
              max={MAX_H}
              step={10}
              value={heightDraft}
              onChange={(event) => setHeightDraft(event.target.value)}
              onBlur={commitSize}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.currentTarget.blur();
                }
              }}
            />
          </label>
        </div>
        <span className="mt-2 block font-mono text-[11px] text-faint">
          {MIN_W}–{MAX_W} × {MIN_H}–{MAX_H}
        </span>
      </section>

      <section className="surface !p-1.5">
        <button
          type="button"
          className="row"
          aria-expanded={featuresOpen}
          onClick={() =>
            setFeaturesOpen((open) => {
              if (open) setFeatureSettings(null);
              return !open;
            })
          }
        >
          <span className="text-[13px] tracking-tight text-ink">Фичи</span>
          <ExpandIcon open={featuresOpen} />
        </button>
        {featuresOpen ? (
          <>
            <div className="feature-grid">
              {FEATURES.map((feature) => {
                const on = features[feature.id];
                const settingsOpen = featureSettings === feature.id;
                return (
                  <div key={feature.id} className={`feature-card ${on ? "is-on" : "is-off"}`}>
                    <button
                      type="button"
                      className="feature-card-toggle"
                      aria-pressed={on}
                      onClick={() => run(() => onFeature(feature.id, !on))}
                    >
                      <span className="feature-card-icon">
                        <FeatureIcon id={feature.id} />
                      </span>
                      <span className="feature-card-label">{feature.label}</span>
                      <span className={`device-chip shrink-0 ${on ? "is-charge" : "is-off"}`}>
                        {on ? "вкл" : "выкл"}
                      </span>
                    </button>
                    <button
                      type="button"
                      className="feature-card-gear icon-btn"
                      title={`Настройки: ${feature.label}`}
                      aria-label={`Настройки: ${feature.label}`}
                      aria-expanded={settingsOpen}
                      aria-pressed={settingsOpen}
                      onClick={() =>
                        setFeatureSettings((current) =>
                          current === feature.id ? null : feature.id,
                        )
                      }
                    >
                      <SettingsIcon />
                    </button>
                  </div>
                );
              })}
            </div>
            {featureSettings ? (
              <FeatureSettingsModal
                featureId={featureSettings}
                hotkeys={hotkeys}
                obsidianPath={obsidianPath}
                obsidianDraft={obsidianDraft}
                obsidianAppendLast={obsidianAppendLast}
                onObsidianDraft={setObsidianDraft}
                onClose={() => setFeatureSettings(null)}
                onHotkey={(action, value) => run(() => onHotkey(action, value))}
                onObsidianPath={(path) => run(() => onObsidianPath(path))}
                onObsidianAppendLast={(value) => run(() => onObsidianAppendLast(value))}
              />
            ) : null}
          </>
        ) : null}
      </section>

      <section className="surface !p-1.5">
        <button
          type="button"
          className="row"
          aria-expanded={keyOpen}
          onClick={() => setKeyOpen((open) => !open)}
        >
          <span className="text-[13px] tracking-tight text-ink">Ключ входа Grok</span>
          <span className="flex shrink-0 items-center gap-2">
            <span className={`device-chip ${status?.saved ? "is-charge" : "is-off"}`}>
              {status?.saved ? status.hint : "нет"}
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
              className="field"
              type="password"
              autoComplete="off"
              spellCheck={false}
              placeholder="Вставь ключ"
              value={key}
              onChange={(event) => setKey(event.target.value)}
            />
            <div className="flex flex-wrap gap-2">
              <button
                className="soft-btn"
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
              <button className="soft-btn is-ghost" disabled={busy} onClick={() => run(onImport)}>
                Взять из grok login
              </button>
              {status?.saved && (
                <button className="soft-btn is-ghost" disabled={busy} onClick={() => run(onClear)}>
                  Удалить
                </button>
              )}
            </div>
          </div>
        )}
      </section>

      <section className="surface !p-1.5">
        <button
          type="button"
          className="row"
          aria-expanded={aiOpen}
          onClick={() => setAiOpen((open) => !open)}
        >
          <span className="text-[13px] tracking-tight text-ink">ИИ API</span>
          <span className="flex shrink-0 items-center gap-2">
            <span className={`device-chip ${aiStatus?.saved ? "is-charge" : "is-off"}`}>
              {aiStatus?.saved ? aiStatus.hint : "нет"}
            </span>
            <ExpandIcon open={aiOpen} />
          </span>
        </button>
        {aiOpen && (
          <div className="flex flex-col gap-3 px-2.5 pb-3 pt-1">
            <p className="m-0 text-[12px] leading-relaxed text-faint">
              Ключ и базовый URL для OpenAI-совместимого API (DeepSeek и др.). Пока только хранение —
              вызовы к модели подключим отдельно. Значения остаются на этом компьютере.
            </p>
            <label className="flex flex-col gap-1">
              <span className="font-mono text-[11px] text-muted">эндпоинт</span>
              <input
                className="field"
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
                className="field"
                type="password"
                autoComplete="off"
                spellCheck={false}
                placeholder={aiStatus?.saved ? "Новый ключ или оставь пустым" : "Вставь ключ"}
                value={aiKey}
                onChange={(event) => setAiKey(event.target.value)}
              />
            </label>
            <div className="flex flex-wrap gap-2">
              <button
                className="soft-btn"
                disabled={aiBusy || (aiKey.trim().length === 0 && !aiStatus?.saved)}
                onClick={() =>
                  run(async () => {
                    await onSaveAi(aiKey.trim(), aiEndpoint.trim() || DEFAULT_AI_ENDPOINT);
                    setAiKey("");
                  })
                }
              >
                Сохранить
              </button>
              {aiStatus?.saved && (
                <button className="soft-btn is-ghost" disabled={aiBusy} onClick={() => run(onClearAi)}>
                  Удалить
                </button>
              )}
            </div>
          </div>
        )}
      </section>
    </div>
  );
}

function FeatureSettingsModal({
  featureId,
  hotkeys,
  obsidianPath,
  obsidianDraft,
  obsidianAppendLast,
  onObsidianDraft,
  onClose,
  onHotkey,
  onObsidianPath,
  onObsidianAppendLast,
}: {
  featureId: FeatureId;
  hotkeys: Hotkeys;
  obsidianPath: string;
  obsidianDraft: string;
  obsidianAppendLast: boolean;
  onObsidianDraft: (value: string) => void;
  onClose: () => void;
  onHotkey: (action: HotkeyActionId, value: string) => void;
  onObsidianPath: (path: string) => void;
  onObsidianAppendLast: (value: boolean) => void;
}) {
  const slots = featureHotkeys(featureId);
  const [localError, setLocalError] = useState("");

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div className="feature-modal" role="presentation">
      <button type="button" className="feature-modal-backdrop" aria-label="Закрыть" onClick={onClose} />
      <div
        className="feature-modal-card"
        role="dialog"
        aria-modal="true"
        aria-label={`Настройки: ${featureLabel(featureId)}`}
      >
        <div className="feature-modal-head">
          <span className="flex items-center gap-2 text-[13px] text-ink">
            <FeatureIcon id={featureId} />
            {featureLabel(featureId)}
          </span>
          <button type="button" className="icon-btn" title="Закрыть" aria-label="Закрыть" onClick={onClose}>
            ×
          </button>
        </div>

        <div className="feature-modal-body">
          <span className="block text-[12px] leading-relaxed text-faint">
            Сочетание клавиш для быстрого вызова. Нельзя назначить одно и то же разным действиям.
          </span>

          {localError ? (
            <p className="m-0 text-[12px] leading-relaxed text-[color:var(--color-warn,#e8a0a0)]">{localError}</p>
          ) : null}

          <div className="feature-hotkey-list">
            {slots.map((slot) => (
              <HotkeyField
                key={slot.id}
                label={slot.label}
                value={resolveHotkey(hotkeys, slot.id)}
                onChange={(next) => {
                  setLocalError("");
                  if (next) {
                    const conflict = findHotkeyConflict(hotkeys, slot.id, next);
                    if (conflict) {
                      setLocalError(
                        `${formatHotkey(next)} уже занято: ${actionLabel(conflict)}`,
                      );
                      return;
                    }
                  }
                  onHotkey(slot.id, next);
                }}
              />
            ))}
          </div>

          {featureId === "obsidian" ? (
            <div className="feature-modal-extra">
              <span className="block text-[13px] text-ink">Путь к vault Obsidian</span>
              <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                Локальная папка с заметками. Из буфера можно создать новую заметку (текст или фото) и
                дописать в последнюю.
              </span>
              <input
                className="field mt-2"
                spellCheck={false}
                placeholder={String.raw`D:\Data\Obsidian Vault`}
                value={obsidianDraft}
                onChange={(event) => onObsidianDraft(event.target.value)}
                onBlur={() => {
                  const next = obsidianDraft.trim();
                  if (next === obsidianPath.trim()) return;
                  onObsidianPath(next);
                }}
                onKeyDown={(event) => {
                  if (event.key === "Enter") event.currentTarget.blur();
                }}
              />
              <button
                type="button"
                className="row mt-1 !px-0"
                aria-pressed={obsidianAppendLast}
                onClick={() => onObsidianAppendLast(!obsidianAppendLast)}
              >
                <span className="min-w-0">
                  <span className="block text-[13px] text-ink">В последнюю заметку</span>
                  <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                    Кнопка в карточке буфера: дописать текст или фото в самую свежую .md.
                  </span>
                </span>
                <span
                  className={`device-chip shrink-0 ${obsidianAppendLast ? "is-charge" : "is-off"}`}
                >
                  {obsidianAppendLast ? "вкл" : "выкл"}
                </span>
              </button>
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}

function HotkeyField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
}) {
  const [listening, setListening] = useState(false);

  return (
    <div className="feature-hotkey-row">
      <span className="min-w-0 text-[12px] text-ink">{label}</span>
      <div className="flex items-center gap-1">
        <button
          type="button"
          className={`hotkey-capture${listening ? " is-listen" : ""}`}
          aria-pressed={listening}
          onBlur={() => setListening(false)}
          onClick={() => setListening(true)}
          onKeyDown={(event) => {
            if (!listening) return;
            event.preventDefault();
            event.stopPropagation();
            if (event.key === "Escape") {
              setListening(false);
              return;
            }
            if (event.key === "Backspace" || event.key === "Delete") {
              onChange("");
              setListening(false);
              return;
            }
            const next = hotkeyFromKeyboardEvent(event.nativeEvent);
            if (!next) return;
            onChange(next);
            setListening(false);
          }}
        >
          {listening ? "нажми сочетание…" : value ? formatHotkey(value) : "не задано"}
        </button>
        {value ? (
          <button
            type="button"
            className="soft-btn is-ghost !px-2 !py-1 !text-[11px]"
            title="Сбросить"
            onClick={() => onChange("")}
          >
            ×
          </button>
        ) : null}
      </div>
    </div>
  );
}
