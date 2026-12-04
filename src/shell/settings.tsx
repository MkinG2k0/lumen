import { useEffect, useRef, useState } from "react";

import { ExpandIcon, FeatureIcon, ModeIcon, SettingsIcon } from "../icons";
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
  applyCustomTheme,
  applyPresetTheme,
  deleteCustomTheme,
  readActiveCustomId,
  readStoredCustomThemes,
  upsertCustomTheme,
  type CustomTheme,
} from "../lib/theme";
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
  type Mode,
  type UiTheme,
} from "../types";
import { moveNav, visibleNav } from "./nav";

const THEME_SWATCHES: Record<UiTheme, [string, string, string, string]> = {
  graphite: ["#101012", "#f4f4f5", "#2a2a2e", "#d5ddd0"],
  midnight: ["#0c1220", "#e8eefc", "#243049", "#a8c0ff"],
  ember: ["#14100e", "#f6efe8", "#332b25", "#e8c4a0"],
  chalk: ["#f4f4f5", "#18181b", "#d4d4d8", "#3f4a3c"],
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
  rememberLastMode,
  hotkeyHints,
  hotkeys,
  theme,
  clipboardLayout,
  clipboardCloseOnPaste,
  audioFollowPlug,
  autostart,
  windowWidth,
  windowHeight,
  features,
  obsidianPath,
  obsidianAppendLast,
  loadColorApps,
  onCloseOutside,
  onRememberLastMode,
  onHotkeyHints,
  onHotkey,
  onTheme,
  onClipboardLayout,
  onClipboardCloseOnPaste,
  onAudioFollowPlug,
  onAutostart,
  onWindowSize,
  onFeature,
  onObsidianPath,
  onObsidianAppendLast,
  onLoadColorApps,
  onSave,
  onImport,
  onClear,
  onSaveAi,
  onClearAi,
  navOrder,
  onNavOrder,
}: {
  status: KeyStatus | null;
  busy: boolean;
  aiStatus: AiConfigStatus | null;
  aiBusy: boolean;
  closeOutside: boolean;
  rememberLastMode: boolean;
  hotkeyHints: boolean;
  hotkeys: Hotkeys;
  theme: UiTheme;
  clipboardLayout: ClipboardLayout;
  clipboardCloseOnPaste: boolean;
  audioFollowPlug: boolean;
  autostart: boolean;
  windowWidth: number;
  windowHeight: number;
  features: Features;
  obsidianPath: string;
  obsidianAppendLast: boolean;
  loadColorApps: boolean;
  onCloseOutside: (value: boolean) => Promise<void>;
  onRememberLastMode: (value: boolean) => Promise<void>;
  onHotkeyHints: (value: boolean) => Promise<void>;
  onHotkey: (action: HotkeyActionId, value: string) => Promise<void>;
  onTheme: (value: UiTheme) => Promise<void>;
  onClipboardLayout: (value: ClipboardLayout) => Promise<void>;
  onClipboardCloseOnPaste: (value: boolean) => Promise<void>;
  onAudioFollowPlug: (value: boolean) => Promise<void>;
  onAutostart: (value: boolean) => Promise<void>;
  onWindowSize: (width: number, height: number) => Promise<void>;
  onFeature: (id: FeatureId, value: boolean) => Promise<void>;
  onObsidianPath: (path: string) => Promise<void>;
  onObsidianAppendLast: (value: boolean) => Promise<void>;
  onLoadColorApps: (value: boolean) => Promise<void>;
  onSave: (key: string) => Promise<void>;
  onImport: () => Promise<void>;
  onClear: () => Promise<void>;
  onSaveAi: (apiKey: string, endpoint: string) => Promise<void>;
  onClearAi: () => Promise<void>;
  navOrder: Mode[];
  onNavOrder: (order: Mode[]) => void;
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
  const sizeFocus = useRef<"w" | "h" | null>(null);
  const [customOpen, setCustomOpen] = useState(false);
  const [navOrderOpen, setNavOrderOpen] = useState(false);
  const [customThemes, setCustomThemes] = useState<CustomTheme[]>(() => readStoredCustomThemes());
  const [activeCustomId, setActiveCustomId] = useState<string | null>(() => readActiveCustomId());
  const [customName, setCustomName] = useState("");
  const [customPanel, setCustomPanel] = useState("#101012");
  const [customInk, setCustomInk] = useState("#f4f4f5");
  const [customLine, setCustomLine] = useState("#2a2a2e");
  const [customSignal, setCustomSignal] = useState("#d5ddd0");

  useEffect(() => {
    if (aiStatus?.endpoint) setAiEndpoint(aiStatus.endpoint);
  }, [aiStatus?.endpoint]);

  useEffect(() => {
    setObsidianDraft(obsidianPath);
  }, [obsidianPath]);

  useEffect(() => {
    if (sizeFocus.current !== "w") setWidthDraft(String(windowWidth));
    if (sizeFocus.current !== "h") setHeightDraft(String(windowHeight));
  }, [windowWidth, windowHeight]);

  const run = (action: () => Promise<void>) => {
    setError("");
    void action().catch((reason: unknown) => {
      setError(reason instanceof Error ? reason.message : "Не сохранилось");
    });
  };

  const applySize = (widthText: string, heightText: string, clamp: boolean) => {
    const width = Number(widthText);
    const height = Number(heightText);
    if (!Number.isFinite(width) || !Number.isFinite(height)) {
      if (clamp) {
        setWidthDraft(String(windowWidth));
        setHeightDraft(String(windowHeight));
      }
      return;
    }
    const roundedW = Math.round(width);
    const roundedH = Math.round(height);
    const inRange =
      roundedW >= MIN_W && roundedW <= MAX_W && roundedH >= MIN_H && roundedH <= MAX_H;
    if (!inRange && !clamp) return;
    const nextW = Math.min(MAX_W, Math.max(MIN_W, roundedW));
    const nextH = Math.min(MAX_H, Math.max(MIN_H, roundedH));
    if (clamp) {
      setWidthDraft(String(nextW));
      setHeightDraft(String(nextH));
    }
    if (nextW === windowWidth && nextH === windowHeight) return;
    run(() => onWindowSize(nextW, nextH));
  };

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      {error ? (
        <section className="rounded-[14px] border border-[color-mix(in_srgb,var(--color-warn)_28%,transparent)] bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <p className="m-0 text-[12px] leading-relaxed text-muted">{error}</p>
        </section>
      ) : null}

      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
        <div className="flex items-baseline justify-between gap-3 px-0.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted !px-0">
          <span>тема</span>
          <span className="text-faint">
            {activeCustomId
              ? customThemes.find((item) => item.id === activeCustomId)?.name ?? "своя"
              : UI_THEMES.find((item) => item.id === theme)?.label}
          </span>
        </div>
        <div className="grid grid-cols-2 gap-2 mt-1">
          {UI_THEMES.map((item) => {
            const [panel, ink, line, signal] = THEME_SWATCHES[item.id];
            const pressed = !activeCustomId && theme === item.id;
            return (
              <button
                key={item.id}
                type="button"
                className="flex flex-col gap-2 rounded-xl border border-line bg-surface p-2.5 text-left transition-[border-color,background-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] aria-pressed:border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] aria-pressed:bg-[linear-gradient(180deg,var(--color-sheen),transparent_50%),var(--color-surface)] aria-pressed:shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--color-signal)_25%,transparent)] hover:aria-pressed:border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))]"
                aria-pressed={pressed}
                onClick={() => {
                  applyPresetTheme(item.id);
                  setActiveCustomId(null);
                  run(() => onTheme(item.id));
                }}
              >
                <span className="grid h-9 grid-cols-4 overflow-hidden rounded-lg border border-[color-mix(in_srgb,var(--color-ink)_8%,transparent)] [&_i]:block" aria-hidden="true">
                  <i style={{ background: panel }} />
                  <i style={{ background: ink }} />
                  <i style={{ background: line }} />
                  <i style={{ background: signal }} />
                </span>
                <span className="text-[12px] tracking-[-0.01em] text-ink">{item.label}</span>
                <span className="text-[11px] text-faint">{item.hint}</span>
              </button>
            );
          })}
        </div>

        <div className="mt-3 border-t border-line pt-2">
          <button
            type="button"
            className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-0.5 py-1.5 text-left text-[11px] tracking-[0.01em] text-muted transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
            aria-expanded={customOpen}
            onClick={() => setCustomOpen((open) => !open)}
          >
            <span>своя тема</span>
            <ExpandIcon open={customOpen} />
          </button>
          {customOpen ? (
          <>
          <div className="mt-2 flex flex-col gap-2">
            <input
              className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
              type="text"
              spellCheck={false}
              placeholder="Название"
              value={customName}
              onChange={(event) => setCustomName(event.target.value)}
            />
            <div className="grid grid-cols-2 gap-2">
              <ColorField label="фон" value={customPanel} onChange={setCustomPanel} />
              <ColorField label="текст" value={customInk} onChange={setCustomInk} />
              <ColorField label="линия" value={customLine} onChange={setCustomLine} />
              <ColorField label="акцент" value={customSignal} onChange={setCustomSignal} />
            </div>
            <button
              type="button"
              className="inline-flex items-center justify-center gap-1.5 self-start rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
              disabled={customName.trim().length === 0}
              onClick={() => {
                const saved = upsertCustomTheme(customName, {
                  panel: customPanel,
                  ink: customInk,
                  line: customLine,
                  signal: customSignal,
                });
                if (!saved) {
                  setError("Не удалось сохранить тему");
                  return;
                }
                const list = readStoredCustomThemes();
                setCustomThemes(list);
                applyCustomTheme(saved);
                setActiveCustomId(saved.id);
                setCustomName("");
              }}
            >
              Сохранить
            </button>
          </div>

          {customThemes.length > 0 ? (
            <ul className="m-0 mt-3 flex list-none flex-col gap-1.5 p-0">
              {customThemes.map((item) => {
                const active = activeCustomId === item.id;
                return (
                  <li key={item.id} className="flex items-center gap-2">
                    <button
                      type="button"
                      className="flex min-w-0 flex-1 items-center gap-2 rounded-xl border border-line bg-surface px-2.5 py-2 text-left transition-[border-color,background-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] aria-pressed:border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] aria-pressed:bg-[linear-gradient(180deg,var(--color-sheen),transparent_50%),var(--color-surface)]"
                      aria-pressed={active}
                      onClick={() => {
                        applyCustomTheme(item);
                        setActiveCustomId(item.id);
                      }}
                    >
                      <span
                        className="grid h-7 w-[88px] shrink-0 grid-cols-4 overflow-hidden rounded-md border border-[color-mix(in_srgb,var(--color-ink)_8%,transparent)] [&_i]:block"
                        aria-hidden="true"
                      >
                        <i style={{ background: item.panel }} />
                        <i style={{ background: item.ink }} />
                        <i style={{ background: item.line }} />
                        <i style={{ background: item.signal }} />
                      </span>
                      <span className="min-w-0 truncate text-[12px] text-ink">{item.name}</span>
                    </button>
                    <button
                      type="button"
                      className="inline-flex size-8 shrink-0 items-center justify-center rounded-lg border-0 bg-transparent text-[15px] text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                      title={`Удалить: ${item.name}`}
                      aria-label={`Удалить: ${item.name}`}
                      onClick={() => {
                        const list = deleteCustomTheme(item.id);
                        setCustomThemes(list);
                        setActiveCustomId(readActiveCustomId());
                      }}
                    >
                      ×
                    </button>
                  </li>
                );
              })}
            </ul>
          ) : null}
          </>
          ) : null}
        </div>
      </section>

      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3 !p-1.5">
        <button
          type="button"
          className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)]"
          aria-pressed={autostart}
          onClick={() => run(() => onAutostart(!autostart))}
        >
          <span className="min-w-0">
            <span className="block text-[13px] text-ink">Автозапуск</span>
            <span className="mt-1 block text-[12px] leading-relaxed text-faint">
              Стартует вместе с Windows и остаётся в трее, не открывая панель.
            </span>
          </span>
          <span className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] shrink-0 ${autostart ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}>
            {autostart ? "вкл" : "выкл"}
          </span>
        </button>
        <button
          type="button"
          className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)]"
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
          <span className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] shrink-0 ${closeOutside ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}>
            {closeOutside ? "вкл" : "выкл"}
          </span>
        </button>
        <button
          type="button"
          className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)]"
          aria-pressed={rememberLastMode}
          onClick={() => run(() => onRememberLastMode(!rememberLastMode))}
        >
          <span className="min-w-0">
            <span className="block text-[13px] text-ink">Открывать последний раздел</span>
            <span className="mt-1 block text-[12px] leading-relaxed text-faint">
              Alt+X и трей возвращают к тому экрану, где была панель. Выкл — всегда на Главной.
            </span>
          </span>
          <span className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] shrink-0 ${rememberLastMode ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}>
            {rememberLastMode ? "вкл" : "выкл"}
          </span>
        </button>
        <button
          type="button"
          className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)]"
          aria-pressed={hotkeyHints}
          onClick={() => run(() => onHotkeyHints(!hotkeyHints))}
        >
          <span className="min-w-0">
            <span className="block text-[13px] text-ink">Подсказки горячих клавиш</span>
            <span className="mt-1 block text-[12px] leading-relaxed text-faint">
              Строка внизу с текущими сочетаниями панели и буфера. Выключи, если уже помнишь.
            </span>
          </span>
          <span className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] shrink-0 ${hotkeyHints ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}>
            {hotkeyHints ? "вкл" : "выкл"}
          </span>
        </button>
      </section>

      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
        <span className="block text-[13px] tracking-tight text-ink">Размер окна</span>
        <span className="mt-1 block text-[12px] leading-relaxed text-faint">
          Ширина и высота меняются сразу. Без закрепа Alt+X ставит окно по центру монитора курсора; для своей точки — закрепи.
        </span>
        <div className="mt-3 flex items-center gap-3">
          <label className="flex min-w-0 flex-1 flex-col gap-1">
            <span className="font-mono text-[11px] text-muted">ширина</span>
            <input
              className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
              type="number"
              inputMode="numeric"
              min={MIN_W}
              max={MAX_W}
              step={10}
              value={widthDraft}
              onFocus={() => {
                sizeFocus.current = "w";
              }}
              onChange={(event) => {
                const value = event.target.value;
                setWidthDraft(value);
                applySize(value, heightDraft, false);
              }}
              onBlur={(event) => {
                sizeFocus.current = null;
                applySize(event.currentTarget.value, heightDraft, true);
              }}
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
              className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
              type="number"
              inputMode="numeric"
              min={MIN_H}
              max={MAX_H}
              step={10}
              value={heightDraft}
              onFocus={() => {
                sizeFocus.current = "h";
              }}
              onChange={(event) => {
                const value = event.target.value;
                setHeightDraft(value);
                applySize(widthDraft, value, false);
              }}
              onBlur={(event) => {
                sizeFocus.current = null;
                applySize(widthDraft, event.currentTarget.value, true);
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.currentTarget.blur();
                }
              }}
            />
          </label>
        </div>
      </section>

      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3 !p-1.5">
        <button
          type="button"
          className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)]"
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
            <div className="grid grid-cols-3 gap-2 px-1.5 pt-0.5 pb-2.5">
              {FEATURES.map((feature) => {
                const on = features[feature.id];
                const settingsOpen = featureSettings === feature.id;
                return (
                  <div key={feature.id} className={on ? "relative min-w-0 rounded-xl border border-[color-mix(in_srgb,var(--color-signal)_40%,var(--color-line))] bg-[linear-gradient(180deg,var(--color-sheen),transparent_55%),var(--color-surface)] transition-[border-color,background-color,opacity] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] hover:opacity-100" : "relative min-w-0 rounded-xl border border-line bg-surface opacity-[0.72] transition-[border-color,background-color,opacity] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] hover:opacity-100"}>
                    <button
                      type="button"
                      className="flex min-h-[92px] w-full flex-col items-start gap-2 border-0 bg-transparent p-2.5 text-left text-inherit"
                      aria-pressed={on}
                      title={
                        feature.id === "taskbar"
                          ? "Экран в нижнем меню. Кастомный тулбар и меню Пуск включаются уже на нём"
                          : undefined
                      }
                      onClick={() => run(() => onFeature(feature.id, !on))}
                    >
                      <span className={on ? "inline-flex text-ink" : "inline-flex text-muted"}>
                        <FeatureIcon id={feature.id} />
                      </span>
                      <span className="flex-1 text-[12px] leading-[1.25] tracking-[-0.01em] text-ink">{feature.label}</span>
                      <span className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] shrink-0 ${on ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}>
                        {on ? "вкл" : "выкл"}
                      </span>
                    </button>
                    {featureHotkeys(feature.id).length > 0 ? (
                      <button
                        type="button"
                        className="absolute top-1 right-1 inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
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
                    ) : null}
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
                loadColorApps={loadColorApps}
                clipboardLayout={clipboardLayout}
                clipboardCloseOnPaste={clipboardCloseOnPaste}
                audioFollowPlug={audioFollowPlug}
                onObsidianDraft={setObsidianDraft}
                onClose={() => setFeatureSettings(null)}
                onHotkey={(action, value) => run(() => onHotkey(action, value))}
                onObsidianPath={(path) => run(() => onObsidianPath(path))}
                onObsidianAppendLast={(value) => run(() => onObsidianAppendLast(value))}
                onLoadColorApps={(value) => run(() => onLoadColorApps(value))}
                onClipboardLayout={(value) => run(() => onClipboardLayout(value))}
                onClipboardCloseOnPaste={(value) => run(() => onClipboardCloseOnPaste(value))}
                onAudioFollowPlug={(value) => run(() => onAudioFollowPlug(value))}
              />
            ) : null}
          </>
        ) : null}
      </section>

      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3 !p-1.5">
        <button
          type="button"
          className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
          aria-expanded={navOrderOpen}
          onClick={() => setNavOrderOpen((open) => !open)}
        >
          <span className="text-[11px] tracking-[0.01em] text-muted">порядок внизу</span>
          <span className="flex shrink-0 items-center gap-2">
            <span className="text-[11px] text-faint">настройки справа</span>
            <ExpandIcon open={navOrderOpen} />
          </span>
        </button>
        {navOrderOpen ? (
        <div className="flex flex-col gap-1 px-1.5 pb-2">
          {visibleNav(features, navOrder)
            .filter((item) => item.id !== "settings")
            .map((item, index, list) => (
              <div key={item.id} className="flex items-center gap-2 rounded-xl px-1 py-1">
                <span className="inline-flex text-muted">
                  <ModeIcon mode={item.id} />
                </span>
                <span className="min-w-0 flex-1 truncate text-[13px] text-ink">{item.label}</span>
                <button
                  type="button"
                  className="inline-flex size-7 items-center justify-center rounded-lg border-0 bg-transparent text-[13px] text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                  aria-label={`Выше: ${item.label}`}
                  disabled={index === 0}
                  onClick={() => onNavOrder(moveNav(navOrder, item.id, -1, features))}
                >
                  ↑
                </button>
                <button
                  type="button"
                  className="inline-flex size-7 items-center justify-center rounded-lg border-0 bg-transparent text-[13px] text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                  aria-label={`Ниже: ${item.label}`}
                  disabled={index === list.length - 1}
                  onClick={() => onNavOrder(moveNav(navOrder, item.id, 1, features))}
                >
                  ↓
                </button>
              </div>
            ))}
        </div>
        ) : null}
      </section>

      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3 !p-1.5">
        <button
          type="button"
          className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)]"
          aria-expanded={keyOpen}
          onClick={() => setKeyOpen((open) => !open)}
        >
          <span className="text-[13px] tracking-tight text-ink">Ключ входа Grok</span>
          <span className="flex shrink-0 items-center gap-2">
            <span className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] ${status?.saved ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}>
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
              className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
              type="password"
              autoComplete="off"
              spellCheck={false}
              placeholder="Вставь ключ"
              value={key}
              onChange={(event) => setKey(event.target.value)}
            />
            <div className="flex flex-wrap gap-2">
              <button
                className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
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
              <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink" disabled={busy} onClick={() => run(onImport)}>
                Взять из grok login
              </button>
              {status?.saved && (
                <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink" disabled={busy} onClick={() => run(onClear)}>
                  Удалить
                </button>
              )}
            </div>
          </div>
        )}
      </section>

      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3 !p-1.5">
        <button
          type="button"
          className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)]"
          aria-expanded={aiOpen}
          onClick={() => setAiOpen((open) => !open)}
        >
          <span className="text-[13px] tracking-tight text-ink">ИИ API</span>
          <span className="flex shrink-0 items-center gap-2">
            <span className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] ${aiStatus?.saved ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}>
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
                className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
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
                className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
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
                className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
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
                <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink" disabled={aiBusy} onClick={() => run(onClearAi)}>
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
  loadColorApps,
  clipboardLayout,
  clipboardCloseOnPaste,
  audioFollowPlug,
  onObsidianDraft,
  onClose,
  onHotkey,
  onObsidianPath,
  onObsidianAppendLast,
  onLoadColorApps,
  onClipboardLayout,
  onClipboardCloseOnPaste,
  onAudioFollowPlug,
}: {
  featureId: FeatureId;
  hotkeys: Hotkeys;
  obsidianPath: string;
  obsidianDraft: string;
  obsidianAppendLast: boolean;
  loadColorApps: boolean;
  clipboardLayout: ClipboardLayout;
  clipboardCloseOnPaste: boolean;
  audioFollowPlug: boolean;
  onObsidianDraft: (value: string) => void;
  onClose: () => void;
  onHotkey: (action: HotkeyActionId, value: string) => void;
  onObsidianPath: (path: string) => void;
  onObsidianAppendLast: (value: boolean) => void;
  onLoadColorApps: (value: boolean) => void;
  onClipboardLayout: (value: ClipboardLayout) => void;
  onClipboardCloseOnPaste: (value: boolean) => void;
  onAudioFollowPlug: (value: boolean) => void;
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
    <div className="fixed inset-0 z-40 flex items-center justify-center p-[18px]" role="presentation">
      <button type="button" className="absolute inset-0 cursor-default border-0 bg-void/70" aria-label="Закрыть" onClick={onClose} />
      <div
        className="relative z-[1] flex max-h-[min(78vh,640px)] w-full max-w-[420px] flex-col overflow-hidden rounded-2xl border-2 border-line bg-panel shadow-[0_18px_48px_rgba(0,0,0,0.45)]"
        role="dialog"
        aria-modal="true"
        aria-label={`Настройки: ${featureLabel(featureId)}`}
      >
        <div className="flex items-center justify-between gap-2 border-b border-line px-3 pt-3 pb-2.5">
          <span className="flex items-center gap-2 text-[13px] text-ink">
            <FeatureIcon id={featureId} />
            {featureLabel(featureId)}
          </span>
          <button type="button" className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink" title="Закрыть" aria-label="Закрыть" onClick={onClose}>
            ×
          </button>
        </div>

        <div className="flex flex-col gap-3 overflow-auto p-3">
          <span className="block text-[12px] leading-relaxed text-faint">
            Сочетание клавиш для быстрого вызова. Нельзя назначить одно и то же разным действиям.
          </span>

          {localError ? (
            <p className="m-0 text-[12px] leading-relaxed text-[color:var(--color-warn,#e8a0a0)]">{localError}</p>
          ) : null}

          <div className="flex flex-col gap-2">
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

          {featureId === "clipboard" ? (
            <div className="flex flex-col gap-2 border-t border-line pt-3">
              <span className="block text-[13px] text-ink">Вид буфера</span>
              <span className="block text-[12px] leading-relaxed text-faint">
                Сетка показывает больше записей сразу. Список — как раньше, на всю ширину.
              </span>
              <div className="flex gap-0.5 rounded-[10px] bg-surface p-0.5" role="group" aria-label="Вид буфера">
                {CLIPBOARD_LAYOUTS.map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    className="rounded-lg border-0 bg-transparent px-2.5 py-1.5 text-[12px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
                    aria-pressed={clipboardLayout === item.id}
                    title={item.hint}
                    onClick={() => {
                      if (clipboardLayout === item.id) return;
                      onClipboardLayout(item.id);
                    }}
                  >
                    {item.label}
                  </button>
                ))}
              </div>
              <button
                type="button"
                className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-0 py-[9px] text-left transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
                aria-pressed={clipboardCloseOnPaste}
                onClick={() => onClipboardCloseOnPaste(!clipboardCloseOnPaste)}
              >
                <span className="min-w-0">
                  <span className="block text-[13px] text-ink">Закрывать после вставки</span>
                  <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                    Окно буфера прячется, как только запись уходит в поле. Выключите, чтобы вставлять несколько раз подряд.
                  </span>
                </span>
                <span className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] shrink-0 ${clipboardCloseOnPaste ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}>
                  {clipboardCloseOnPaste ? "вкл" : "выкл"}
                </span>
              </button>
            </div>
          ) : null}

          {featureId === "audio" ? (
            <div className="border-t border-line pt-3">
              <button
                type="button"
                className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-3 py-3 text-left hover:bg-[var(--color-hover)]"
                aria-pressed={audioFollowPlug}
                onClick={() => onAudioFollowPlug(!audioFollowPlug)}
              >
                <span className="min-w-0">
                  <span className="block text-[13px] text-ink">На новое устройство</span>
                  <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                    Когда подключаются наушники или колонки, звук сам переходит на них.
                  </span>
                </span>
                <span className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] shrink-0 ${audioFollowPlug ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}>
                  {audioFollowPlug ? "вкл" : "выкл"}
                </span>
              </button>
            </div>
          ) : null}

          {featureId === "load" ? (
            <div className="flex flex-col gap-0.5 border-t border-line pt-3">
              <button
                type="button"
                className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] !px-0"
                aria-pressed={loadColorApps}
                onClick={() => onLoadColorApps(!loadColorApps)}
              >
                <span className="min-w-0">
                  <span className="block text-[13px] text-ink">Цвет приложений</span>
                  <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                    У каждого приложения свой цвет: кружок слева от названия и его доля на полосе.
                    Полоса по умолчанию белая.
                  </span>
                </span>
                <span className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] shrink-0 ${loadColorApps ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}>
                  {loadColorApps ? "вкл" : "выкл"}
                </span>
              </button>
            </div>
          ) : null}

          {featureId === "obsidian" ? (
            <div className="flex flex-col gap-0.5 border-t border-line pt-3">
              <span className="block text-[13px] text-ink">Путь к vault Obsidian</span>
              <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                Локальная папка с заметками. Из буфера можно создать новую заметку (текст или фото) и
                дописать в последнюю.
              </span>
              <input
                className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] mt-2"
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
                className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] mt-1 !px-0"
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
                  className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] shrink-0 ${obsidianAppendLast ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}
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

export function FeatureSettingsHost({
  featureId,
  hotkeys,
  obsidianPath,
  obsidianAppendLast,
  loadColorApps,
  clipboardLayout,
  clipboardCloseOnPaste,
  audioFollowPlug,
  onClose,
  onHotkey,
  onObsidianPath,
  onObsidianAppendLast,
  onLoadColorApps,
  onClipboardLayout,
  onClipboardCloseOnPaste,
  onAudioFollowPlug,
}: {
  featureId: FeatureId;
  hotkeys: Hotkeys;
  obsidianPath: string;
  obsidianAppendLast: boolean;
  loadColorApps: boolean;
  clipboardLayout: ClipboardLayout;
  clipboardCloseOnPaste: boolean;
  audioFollowPlug: boolean;
  onClose: () => void;
  onHotkey: (action: HotkeyActionId, value: string) => void;
  onObsidianPath: (path: string) => void;
  onObsidianAppendLast: (value: boolean) => void;
  onLoadColorApps: (value: boolean) => void;
  onClipboardLayout: (value: ClipboardLayout) => void;
  onClipboardCloseOnPaste: (value: boolean) => void;
  onAudioFollowPlug: (value: boolean) => void;
}) {
  const [obsidianDraft, setObsidianDraft] = useState(obsidianPath);

  useEffect(() => {
    setObsidianDraft(obsidianPath);
  }, [obsidianPath]);

  return (
    <FeatureSettingsModal
      featureId={featureId}
      hotkeys={hotkeys}
      obsidianPath={obsidianPath}
      obsidianDraft={obsidianDraft}
      obsidianAppendLast={obsidianAppendLast}
      loadColorApps={loadColorApps}
      clipboardLayout={clipboardLayout}
      clipboardCloseOnPaste={clipboardCloseOnPaste}
      audioFollowPlug={audioFollowPlug}
      onObsidianDraft={setObsidianDraft}
      onClose={onClose}
      onHotkey={onHotkey}
      onObsidianPath={onObsidianPath}
      onObsidianAppendLast={onObsidianAppendLast}
      onLoadColorApps={onLoadColorApps}
      onClipboardLayout={onClipboardLayout}
      onClipboardCloseOnPaste={onClipboardCloseOnPaste}
      onAudioFollowPlug={onAudioFollowPlug}
    />
  );
}

function ColorField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
}) {
  return (
    <label className="flex items-center gap-2 rounded-xl border border-line bg-surface px-2 py-1.5">
      <input
        className="size-8 shrink-0 cursor-pointer rounded-md border border-line bg-transparent p-0"
        type="color"
        value={value}
        onChange={(event) => onChange(event.target.value)}
        aria-label={label}
      />
      <span className="min-w-0 flex-1 text-[11px] text-muted">{label}</span>
    </label>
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
    <div className="flex items-center justify-between gap-2.5">
      <span className="min-w-0 text-[12px] text-ink">{label}</span>
      <div className="flex items-center gap-1">
        <button
          type="button"
          className={`min-w-[132px] rounded-lg border bg-surface px-2.5 py-1.5 text-center font-mono text-[11px] ${listening ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] text-muted" : "border-line text-ink"}`}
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
            className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink !px-2 !py-1 !text-[11px]"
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
