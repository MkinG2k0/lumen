import { useEffect, useRef, useState } from "react";

import {
  applyAudioFollowPlug,
  applyAudioVolumeOsd,
  applyAudioVolumeOsdSide,
  applyAudioVolumeOsdStyle,
  applyClipboardCloseOnPaste,
  applyClipboardLayout,
  applyClipboardSaveDir,
  applyClipboardShowSaveButton,
  applyClipboardSize,
  applyHotkey,
  applyLoadColorApps,
  applyObsidianAppendLast,
  applyObsidianPath,
  applyPanelIgnoredPorts,
  applyUpsShowTemperature,
  toggleNavVisibility,
  useMainState,
} from "@entities/app";
import { featureEntry, isHideableNavMode } from "@entities/feature";
import { CaptureSettingsFields } from "@features/capture";
import { DictationSettingsFields } from "@features/dictation/settings-fields";
import { HubSettingsFields } from "@features/hub";
import { MediaSettingsFields } from "@features/media";
import { PhoneSettingsFields } from "@features/phone";
import { PrayerSettingsFields } from "@features/prayer";
import { WeatherSettingsFields } from "@features/weather";
import { useEscapeClose } from "@shared/lib/escape-stack";
import { SensorsSettingsFields } from "@features/sensors";
import { ZonesSettingsFields } from "@features/zones";
import { api } from "@shared/api";
import {
  actionLabel,
  featureHotkeys,
  featureLabel,
  findHotkeyConflict,
  formatHotkey,
  resolveHotkey,
} from "@shared/lib/hotkeys";
import { CLIPBOARD_LAYOUTS, type FeatureId } from "@shared/model/types";
import { FeatureIcon } from "@shared/ui";
import {
  ghostButtonClass,
  HotkeyField,
  primaryButtonClass,
  rowButtonClass,
  SettingToggle,
  settingsInputClass,
  statusBadgeClass,
} from "./controls";
import { UpsLinkFields } from "./ups-link-fields";

const CLIP_MIN_W = 320;
const CLIP_MAX_W = 960;
const CLIP_MIN_H = 360;
const CLIP_MAX_H = 900;
const CLIP_SIZE_PRESETS = [
  { id: "compact", label: "Компактный", w: 360, h: 480 },
  { id: "medium", label: "Средний", w: 480, h: 560 },
  { id: "large", label: "Большой", w: 600, h: 680 },
] as const;

export function FeatureSettingsHost({
  featureId,
  onClose,
}: {
  featureId: FeatureId;
  onClose: () => void;
}) {
  const state = useMainState();
  const [obsidianDraft, setObsidianDraft] = useState(state.obsidianPath);
  const [portDraft, setPortDraft] = useState("");
  const [localError, setLocalError] = useState("");
  const [clipWidthDraft, setClipWidthDraft] = useState(String(state.clipboardWidth));
  const [clipHeightDraft, setClipHeightDraft] = useState(String(state.clipboardHeight));
  const clipSizeFocus = useRef<"w" | "h" | null>(null);
  const slots = featureHotkeys(featureId);
  const entry = featureEntry(featureId);
  const navMode = entry && isHideableNavMode(entry.mode) ? entry.mode : null;
  const showNavToggle = Boolean(navMode && state.features[featureId]);
  const shownInNav = navMode ? !state.navHidden.includes(navMode) : true;

  useEffect(() => {
    setObsidianDraft(state.obsidianPath);
  }, [state.obsidianPath]);

  useEffect(() => {
    if (clipSizeFocus.current !== "w") setClipWidthDraft(String(state.clipboardWidth));
  }, [state.clipboardWidth]);

  useEffect(() => {
    if (clipSizeFocus.current !== "h") setClipHeightDraft(String(state.clipboardHeight));
  }, [state.clipboardHeight]);

  const applyClipSizeDraft = (widthText: string, heightText: string, clamp: boolean) => {
    const width = Number(widthText);
    const height = Number(heightText);
    if (!Number.isFinite(width) || !Number.isFinite(height)) {
      if (clamp) {
        setClipWidthDraft(String(state.clipboardWidth));
        setClipHeightDraft(String(state.clipboardHeight));
      }
      return;
    }
    const roundedW = Math.round(width);
    const roundedH = Math.round(height);
    const inRange =
      roundedW >= CLIP_MIN_W &&
      roundedW <= CLIP_MAX_W &&
      roundedH >= CLIP_MIN_H &&
      roundedH <= CLIP_MAX_H;
    if (!inRange && !clamp) return;
    const nextW = Math.min(CLIP_MAX_W, Math.max(CLIP_MIN_W, roundedW));
    const nextH = Math.min(CLIP_MAX_H, Math.max(CLIP_MIN_H, roundedH));
    if (clamp) {
      setClipWidthDraft(String(nextW));
      setClipHeightDraft(String(nextH));
    }
    if (nextW === state.clipboardWidth && nextH === state.clipboardHeight) return;
    runAction(applyClipboardSize(state, nextW, nextH));
  };

  useEscapeClose(true, onClose);

  const runAction = (action: Promise<void>) => {
    setLocalError("");
    void action.catch((reason: unknown) => {
      setLocalError(reason instanceof Error ? reason.message : "Не сохранилось");
    });
  };

  const addIgnoredPort = () => {
    const normalized = portDraft.trim().toUpperCase();
    if (!normalized) return;
    if (state.panelIgnoredPorts.some((port) => port.toUpperCase() === normalized)) {
      setPortDraft("");
      return;
    }
    setPortDraft("");
    runAction(applyPanelIgnoredPorts(state, [...state.panelIgnoredPorts, normalized]));
  };

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center p-[18px]"
      role="presentation"
    >
      <button
        type="button"
        className="modal-backdrop-enter absolute inset-0 cursor-default border-0 bg-void/70 backdrop-blur-[2px]"
        aria-label="Закрыть"
        onClick={onClose}
      />
      <div
        className="modal-enter relative z-[1] flex max-h-[min(78vh,640px)] w-full max-w-[420px] flex-col overflow-hidden rounded-2xl border-2 border-line bg-panel shadow-[0_18px_48px_rgba(0,0,0,0.45)]"
        role="dialog"
        aria-modal="true"
        aria-label={`Настройки: ${featureLabel(featureId)}`}
      >
        <div className="flex items-center justify-between gap-2 border-b border-line px-3 pt-3 pb-2.5">
          <span className="flex items-center gap-2 text-[13px] text-ink">
            <FeatureIcon id={featureId} />
            {featureLabel(featureId)}
          </span>
          <button
            type="button"
            className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
            title="Закрыть"
            aria-label="Закрыть"
            onClick={onClose}
          >
            ×
          </button>
        </div>

        <div className="flex flex-col gap-3 overflow-auto p-3">
          {localError ? (
            <p className="m-0 text-[12px] leading-relaxed text-[color:var(--color-warn,#e8a0a0)]">
              {localError}
            </p>
          ) : null}

          {showNavToggle && navMode ? (
            <div className="-mx-1.5">
              <SettingToggle
                label="Отображать в тулбаре"
                hint={
                  navMode === "tools"
                    ? "Иконка раздела «Ещё» в нижней панели главного окна. При выключении расширение остаётся активным и доступным с главной и по хоткеям."
                    : "Иконка в нижней панели главного окна. При выключении расширение остаётся активным и доступным с главной и по хоткеям."
                }
                on={shownInNav}
                onToggle={() => {
                  toggleNavVisibility(state, navMode);
                }}
              />
            </div>
          ) : null}

          {slots.length > 0 ? (
            <div
              className={
                showNavToggle
                  ? "flex flex-col gap-2 border-t border-line pt-3"
                  : "flex flex-col gap-2"
              }
            >
              <span className="block text-[12px] leading-relaxed text-faint">
                Сочетание клавиш для быстрого вызова. Нельзя назначить одно и то же разным
                действиям.
              </span>
              <div className="flex flex-col gap-2">
                {slots.map((slot) => (
                  <HotkeyField
                    key={slot.id}
                    label={slot.label}
                    value={resolveHotkey(state.hotkeys, slot.id)}
                    onChange={(next) => {
                      setLocalError("");
                      if (next) {
                        const conflict = findHotkeyConflict(state.hotkeys, slot.id, next);
                        if (conflict) {
                          setLocalError(
                            `${formatHotkey(next)} уже занято: ${actionLabel(conflict)}`,
                          );
                          return;
                        }
                      }
                      runAction(applyHotkey(state, slot.id, next));
                    }}
                  />
                ))}
              </div>
            </div>
          ) : null}

          {featureId === "ups" ? (
            <>
              <div className="-mx-1.5 flex flex-col gap-0.5 border-t border-line pt-3">
                <button
                  type="button"
                  className={rowButtonClass}
                  aria-pressed={state.upsShowTemperature}
                  onClick={() =>
                    runAction(applyUpsShowTemperature(state, !state.upsShowTemperature))
                  }
                >
                  <span className="min-w-0">
                    <span className="block text-[13px] text-ink">Показывать температуру</span>
                    <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                      Карточка на экране ИБП и строка в трее. По умолчанию выключено — многие модели
                      отдают постоянную заглушку.
                    </span>
                  </span>
                  <span className={statusBadgeClass(state.upsShowTemperature)}>
                    {state.upsShowTemperature ? "вкл" : "выкл"}
                  </span>
                </button>
              </div>
              <UpsLinkFields run={runAction} />
            </>
          ) : null}

          {featureId === "clipboard" ? (
            <div className="flex flex-col gap-2 border-t border-line pt-3">
              <span className="block text-[13px] text-ink">Вид буфера</span>
              <span className="block text-[12px] leading-relaxed text-faint">
                Сетка показывает больше записей сразу. Список — как раньше, на всю ширину.
              </span>
              <div
                className="flex gap-0.5 rounded-[10px] bg-surface p-0.5"
                role="group"
                aria-label="Вид буфера"
              >
                  {CLIPBOARD_LAYOUTS.map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    className="rounded-lg border-0 bg-transparent px-2.5 py-1.5 text-[12px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
                    aria-pressed={state.clipboardLayout === item.id}
                    title={item.hint}
                    onClick={() => {
                      if (state.clipboardLayout === item.id) return;
                      runAction(applyClipboardLayout(state, item.id));
                    }}
                  >
                    {item.label}
                  </button>
                ))}
              </div>
              <div className="flex flex-col gap-2 border-t border-line pt-2.5">
                <span className="block text-[13px] text-ink">Размер окна буфера</span>
                <span className="block text-[12px] leading-relaxed text-faint">
                  Ширина и высота всплывающего окна. Применяется сразу.
                </span>
                <div
                  className="flex gap-0.5 rounded-[10px] bg-surface p-0.5"
                  role="group"
                  aria-label="Пресеты размера окна буфера"
                >
                  {CLIP_SIZE_PRESETS.map((preset) => {
                    const active =
                      state.clipboardWidth === preset.w && state.clipboardHeight === preset.h;
                    return (
                      <button
                        key={preset.id}
                        type="button"
                        className="flex-1 rounded-lg border-0 bg-transparent px-2.5 py-1.5 text-[12px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
                        aria-pressed={active}
                        title={`${preset.w}×${preset.h}`}
                        onClick={() => {
                          setClipWidthDraft(String(preset.w));
                          setClipHeightDraft(String(preset.h));
                          if (!active) runAction(applyClipboardSize(state, preset.w, preset.h));
                        }}
                      >
                        {preset.label}
                      </button>
                    );
                  })}
                </div>
                <div className="flex items-center gap-3">
                  <label className="flex min-w-0 flex-1 flex-col gap-1">
                    <span className="font-mono text-[11px] text-muted">ширина</span>
                    <input
                      className={settingsInputClass}
                      type="number"
                      inputMode="numeric"
                      min={CLIP_MIN_W}
                      max={CLIP_MAX_W}
                      step={10}
                      value={clipWidthDraft}
                      onFocus={() => {
                        clipSizeFocus.current = "w";
                      }}
                      onChange={(event) => {
                        const value = event.target.value;
                        setClipWidthDraft(value);
                        applyClipSizeDraft(value, clipHeightDraft, false);
                      }}
                      onBlur={(event) => {
                        clipSizeFocus.current = null;
                        applyClipSizeDraft(event.currentTarget.value, clipHeightDraft, true);
                      }}
                      onKeyDown={(event) => {
                        if (event.key === "Enter") event.currentTarget.blur();
                      }}
                    />
                  </label>
                  <label className="flex min-w-0 flex-1 flex-col gap-1">
                    <span className="font-mono text-[11px] text-muted">высота</span>
                    <input
                      className={settingsInputClass}
                      type="number"
                      inputMode="numeric"
                      min={CLIP_MIN_H}
                      max={CLIP_MAX_H}
                      step={10}
                      value={clipHeightDraft}
                      onFocus={() => {
                        clipSizeFocus.current = "h";
                      }}
                      onChange={(event) => {
                        const value = event.target.value;
                        setClipHeightDraft(value);
                        applyClipSizeDraft(clipWidthDraft, value, false);
                      }}
                      onBlur={(event) => {
                        clipSizeFocus.current = null;
                        applyClipSizeDraft(clipWidthDraft, event.currentTarget.value, true);
                      }}
                      onKeyDown={(event) => {
                        if (event.key === "Enter") event.currentTarget.blur();
                      }}
                    />
                  </label>
                </div>
              </div>
              <button
                type="button"
                className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-0 py-[9px] text-left transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
                aria-pressed={state.clipboardCloseOnPaste}
                onClick={() =>
                  runAction(applyClipboardCloseOnPaste(state, !state.clipboardCloseOnPaste))
                }
              >
                <span className="min-w-0">
                  <span className="block text-[13px] text-ink">Закрывать после вставки</span>
                  <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                    Окно буфера прячется, как только запись уходит в поле. Выключите, чтобы
                    вставлять несколько раз подряд.
                  </span>
                </span>
                <span className={statusBadgeClass(state.clipboardCloseOnPaste)}>
                  {state.clipboardCloseOnPaste ? "вкл" : "выкл"}
                </span>
              </button>
              <button
                type="button"
                className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-0 py-[9px] text-left transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
                aria-pressed={state.clipboardShowSaveButton}
                onClick={() =>
                  runAction(applyClipboardShowSaveButton(state, !state.clipboardShowSaveButton))
                }
              >
                <span className="min-w-0">
                  <span className="block text-[13px] text-ink">Кнопка сохранения на диск</span>
                  <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                    Показывать иконку сохранения записи на диск на карточках буфера.
                  </span>
                </span>
                <span className={statusBadgeClass(state.clipboardShowSaveButton)}>
                  {state.clipboardShowSaveButton ? "вкл" : "выкл"}
                </span>
              </button>
              <div className="flex flex-col gap-1.5 border-t border-line pt-2.5">
                <span className="block text-[13px] text-ink">Папка для сохранения</span>
                <span className="block text-[12px] leading-relaxed text-faint">
                  {state.clipboardSaveDir.trim() ? (
                    <span className="font-mono text-[11px] break-all text-muted">
                      {state.clipboardSaveDir}
                    </span>
                  ) : (
                    "Не задана — спрашивать при каждом сохранении."
                  )}
                </span>
                <div className="flex flex-wrap items-center gap-2 pt-0.5">
                  <button
                    type="button"
                    className={primaryButtonClass}
                    onClick={() => {
                      setLocalError("");
                      void api
                        .clipboardPickDir()
                        .then((picked) => {
                          if (picked) return applyClipboardSaveDir(state, picked);
                          return undefined;
                        })
                        .catch((reason: unknown) => {
                          setLocalError(
                            reason instanceof Error ? reason.message : "Не удалось выбрать папку",
                          );
                        });
                    }}
                  >
                    Выбрать…
                  </button>
                  {state.clipboardSaveDir.trim() ? (
                    <button
                      type="button"
                      className={ghostButtonClass}
                      onClick={() => runAction(applyClipboardSaveDir(state, null))}
                    >
                      Сбросить
                    </button>
                  ) : null}
                </div>
              </div>
            </div>
          ) : null}

          {featureId === "audio" ? (
            <div className="flex flex-col gap-0.5 border-t border-line pt-3">
              <button
                type="button"
                className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-3 py-3 text-left hover:bg-[var(--color-hover)]"
                aria-pressed={state.audioFollowPlug}
                onClick={() => runAction(applyAudioFollowPlug(state, !state.audioFollowPlug))}
              >
                <span className="min-w-0">
                  <span className="block text-[13px] text-ink">На новое устройство</span>
                  <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                    Когда подключаются наушники или колонки, звук сам переходит на них.
                  </span>
                </span>
                <span className={statusBadgeClass(state.audioFollowPlug)}>
                  {state.audioFollowPlug ? "вкл" : "выкл"}
                </span>
              </button>

              <button
                type="button"
                className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-3 py-3 text-left hover:bg-[var(--color-hover)]"
                aria-pressed={state.audioVolumeOsd}
                onClick={() => runAction(applyAudioVolumeOsd(state, !state.audioVolumeOsd))}
              >
                <span className="min-w-0">
                  <span className="block text-[13px] text-ink">Своя полоска громкости</span>
                  <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                    Заменяет системный индикатор громкости Windows на оверлей Lumen.
                  </span>
                </span>
                <span className={statusBadgeClass(state.audioVolumeOsd)}>
                  {state.audioVolumeOsd ? "вкл" : "выкл"}
                </span>
              </button>

              {state.audioVolumeOsd ? (
                <div className="flex flex-col gap-3 px-3 pt-1 pb-2">
                  <div className="flex flex-col gap-1.5">
                    <span className="block text-[12px] text-muted">Вид индикатора</span>
                    <div
                      className="inline-flex w-fit gap-0.5 rounded-[10px] bg-surface p-0.5"
                      role="group"
                      aria-label="Вид индикатора громкости"
                    >
                      {(
                        [
                          { id: "bar", label: "Полоска" },
                          { id: "notch", label: "Вырез у края" },
                        ] as const
                      ).map((item) => (
                        <button
                          key={item.id}
                          type="button"
                          className="rounded-lg border-0 bg-transparent px-2.5 py-1.5 text-[12px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
                          aria-pressed={state.audioVolumeOsdStyle === item.id}
                          onClick={() => {
                            if (state.audioVolumeOsdStyle === item.id) return;
                            runAction(applyAudioVolumeOsdStyle(state, item.id));
                          }}
                        >
                          {item.label}
                        </button>
                      ))}
                    </div>
                  </div>

                  {state.audioVolumeOsdStyle === "notch" ? (
                    <div className="flex flex-col gap-1.5">
                      <span className="block text-[12px] text-muted">Сторона экрана</span>
                      <div
                        className="inline-flex w-fit gap-0.5 rounded-[10px] bg-surface p-0.5"
                        role="group"
                        aria-label="Сторона экрана"
                      >
                        {(
                          [
                            { id: "left", label: "Слева" },
                            { id: "right", label: "Справа" },
                            { id: "top", label: "Сверху" },
                            { id: "bottom", label: "Снизу" },
                          ] as const
                        ).map((item) => (
                          <button
                            key={item.id}
                            type="button"
                            className="rounded-lg border-0 bg-transparent px-2.5 py-1.5 text-[12px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
                            aria-pressed={state.audioVolumeOsdSide === item.id}
                            onClick={() => {
                              if (state.audioVolumeOsdSide === item.id) return;
                              runAction(applyAudioVolumeOsdSide(state, item.id));
                            }}
                          >
                            {item.label}
                          </button>
                        ))}
                      </div>
                    </div>
                  ) : null}
                </div>
              ) : null}
            </div>
          ) : null}

          {featureId === "load" ? (
            <div className="-mx-1.5 flex flex-col gap-0.5 border-t border-line pt-3">
              <button
                type="button"
                className={rowButtonClass}
                aria-pressed={state.loadColorApps}
                onClick={() => runAction(applyLoadColorApps(state, !state.loadColorApps))}
              >
                <span className="min-w-0">
                  <span className="block text-[13px] text-ink">Цвет приложений</span>
                  <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                    У каждого приложения свой цвет: кружок слева от названия и его доля на полосе.
                    Полоса по умолчанию белая.
                  </span>
                </span>
                <span className={statusBadgeClass(state.loadColorApps)}>
                  {state.loadColorApps ? "вкл" : "выкл"}
                </span>
              </button>
            </div>
          ) : null}

          {featureId === "obsidian" ? (
            <div className="flex flex-col gap-0.5 border-t border-line pt-3">
              <span className="block text-[13px] text-ink">Путь к vault Obsidian</span>
              <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                Локальная папка с заметками. Из буфера можно создать новую заметку (текст или фото)
                и дописать в последнюю.
              </span>
              <div className="mt-2 flex items-center gap-2">
                <input
                  className={`${settingsInputClass} min-w-0 flex-1`}
                  spellCheck={false}
                  placeholder={String.raw`C:\Users\...\Obsidian Vault`}
                  value={obsidianDraft}
                  onChange={(event) => setObsidianDraft(event.target.value)}
                  onBlur={() => {
                    const next = obsidianDraft.trim();
                    if (next === state.obsidianPath.trim()) return;
                    runAction(applyObsidianPath(state, next));
                  }}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") event.currentTarget.blur();
                  }}
                />
                <button
                  type="button"
                  onClick={() =>
                    runAction(
                      (async () => {
                        const picked = await api.pickObsidianFolder();
                        if (!picked) return;
                        setObsidianDraft(picked);
                        await applyObsidianPath(state, picked);
                      })(),
                    )
                  }
                  className="shrink-0 rounded-xl border border-line bg-panel px-3 py-2 text-[12px] text-ink hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] disabled:opacity-45"
                >
                  Выбрать…
                </button>
              </div>
              <div className="-mx-1.5 mt-1">
                <button
                  type="button"
                  className={rowButtonClass}
                  aria-pressed={state.obsidianAppendLast}
                  onClick={() =>
                    runAction(applyObsidianAppendLast(state, !state.obsidianAppendLast))
                  }
                >
                  <span className="min-w-0">
                    <span className="block text-[13px] text-ink">В последнюю заметку</span>
                    <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                      Кнопка в карточке буфера: дописать текст или фото в самую свежую .md.
                    </span>
                  </span>
                  <span className={statusBadgeClass(state.obsidianAppendLast)}>
                    {state.obsidianAppendLast ? "вкл" : "выкл"}
                  </span>
                </button>
              </div>
            </div>
          ) : null}

          {featureId === "panel" ? (
            <div
              className={
                showNavToggle
                  ? "flex flex-col gap-2.5 border-t border-line pt-3"
                  : "flex flex-col gap-2.5"
              }
            >
              <span className="block text-[13px] text-ink">Игнорируемые COM-порты</span>
              <span className="block text-[12px] leading-relaxed text-faint">
                Порты, которые Lumen не опрашивает при поиске платы (например, COM13 от другого
                устройства).
              </span>
              <div className="flex items-center gap-2">
                <input
                  className={settingsInputClass}
                  spellCheck={false}
                  placeholder="COM13"
                  value={portDraft}
                  onChange={(event) => setPortDraft(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      event.preventDefault();
                      addIgnoredPort();
                    }
                  }}
                />
                <button
                  type="button"
                  className={`${primaryButtonClass} shrink-0`}
                  disabled={portDraft.trim().length === 0}
                  onClick={addIgnoredPort}
                >
                  Добавить
                </button>
              </div>
              {state.panelIgnoredPorts.length > 0 ? (
                <div className="flex flex-wrap gap-1.5">
                  {state.panelIgnoredPorts.map((port) => (
                    <span
                      key={port}
                      className="inline-flex items-center gap-1 rounded-full border border-line bg-surface px-2.5 py-1 font-mono text-[11px] text-ink"
                    >
                      {port}
                      <button
                        type="button"
                        className="inline-flex size-4 items-center justify-center rounded-full border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                        aria-label={`Удалить ${port}`}
                        onClick={() =>
                          runAction(
                            applyPanelIgnoredPorts(
                              state,
                              state.panelIgnoredPorts.filter((item) => item !== port),
                            ),
                          )
                        }
                      >
                        ×
                      </button>
                    </span>
                  ))}
                </div>
              ) : (
                <p className="m-0 text-[11px] text-faint">Список пуст.</p>
              )}
              <p className="m-0 border-t border-line pt-2.5 text-[11px] leading-relaxed text-faint">
                Город, язык погоды, метод расчёта намаза и настройки принтера Bambu Lab находятся в
                окне «Кастомизация экрана» (Studio).
              </p>
            </div>
          ) : null}

          {featureId === "zones" ? (
            <div className="border-t border-line pt-3">
              <ZonesSettingsFields compact onError={setLocalError} />
            </div>
          ) : null}

          {featureId === "phone" ? (
            <div className="border-t border-line pt-3">
              <PhoneSettingsFields />
            </div>
          ) : null}

          {featureId === "media" ? (
            <div className="border-t border-line pt-3">
              <MediaSettingsFields />
            </div>
          ) : null}

          {featureId === "capture" ? (
            <div className="border-t border-line pt-3">
              <CaptureSettingsFields onError={setLocalError} />
            </div>
          ) : null}

          {featureId === "dictation" ? (
            <div className="border-t border-line pt-3">
              <DictationSettingsFields onError={setLocalError} />
            </div>
          ) : null}

          {featureId === "prayer" ? (
            <div className="border-t border-line pt-3">
              <PrayerSettingsFields />
            </div>
          ) : null}

          {featureId === "weather" ? (
            <div className="border-t border-line pt-3">
              <WeatherSettingsFields />
            </div>
          ) : null}

          {featureId === "sensors" ? (
            <div className="border-t border-line pt-3">
              <SensorsSettingsFields />
            </div>
          ) : null}

          {featureId === "hub" ? (
            <div className="border-t border-line pt-3">
              <HubSettingsFields />
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}
