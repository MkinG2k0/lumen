import { useEffect, useRef, useState } from "react";

import { applyNotifications, useMainState } from "@entities/app";
import { api } from "@shared/api";
import {
  MAX_NOTIFICATION_DURATION_MS,
  MAX_NOTIFICATION_MARGIN,
  MIN_NOTIFICATION_DURATION_MS,
  MIN_NOTIFICATION_MARGIN,
  NOTIFICATION_POSITIONS,
  WINDOW_MONITORS,
  type NotificationPosition,
  type NotificationTarget,
  type PairedDeviceSummary,
} from "@shared/model/types";
import { NoticeCard, notify, type NoticeTone } from "@shared/notifications";
import { ExpandIcon } from "@shared/ui";
import {
  ghostButtonClass,
  primaryButtonClass,
  rowButtonClass,
  SettingToggle,
  settingsCardClass,
  settingsInputClass,
} from "./controls";

const POSITION_GRID: {
  id: NotificationPosition;
  label: string;
  alignClass: string;
}[] = [
  { id: "top-left", label: "Сверху слева", alignClass: "items-start justify-start" },
  { id: "top-center", label: "Сверху по центру", alignClass: "items-start justify-center" },
  { id: "top-right", label: "Сверху справа", alignClass: "items-start justify-end" },
  { id: "bottom-left", label: "Снизу слева", alignClass: "items-end justify-start" },
  { id: "bottom-center", label: "Снизу по центру", alignClass: "items-end justify-center" },
  { id: "bottom-right", label: "Снизу справа", alignClass: "items-end justify-end" },
];

const DURATION_PRESETS = [
  { ms: 2000, label: "2 с" },
  { ms: 3200, label: "3.2 с" },
  { ms: 5000, label: "5 с" },
  { ms: 8000, label: "8 с" },
] as const;

const PREVIEW_SAMPLES: Record<
  NoticeTone,
  { label: string; title: string; body: string; source: string }
> = {
  success: {
    label: "Успех",
    title: "Скриншот сохранён",
    body: "lumen_2026-12-09_22-03-40.png · скопировано",
    source: "Скриншот",
  },
  info: {
    label: "Инфо",
    title: "Наблюдение за областью",
    body: "Автоперевод включён для выделенной зоны",
    source: "Перевод",
  },
  warning: {
    label: "Внимание",
    title: "Перевод занят",
    body: "Дождитесь завершения предыдущего запроса",
    source: "Перевод",
  },
  error: {
    label: "Ошибка",
    title: "Не удалось сохранить",
    body: "Проверьте права доступа к выбранной папке",
    source: "Система",
  },
};

function formatDuration(ms: number): string {
  const sec = ms / 1000;
  return `${Number.isInteger(sec) ? sec.toFixed(0) : sec.toFixed(1)} с`;
}

export function NotificationsSection({ run }: { run: (action: () => Promise<void>) => void }) {
  const state = useMainState();
  const prefs = state.notifications;
  const [open, setOpen] = useState(false);
  const [previewTone, setPreviewTone] = useState<NoticeTone>("success");
  const [marginDraft, setMarginDraft] = useState(String(prefs.margin));
  const [pairedPhones, setPairedPhones] = useState<PairedDeviceSummary[]>([]);
  const marginFocus = useRef(false);

  useEffect(() => {
    if (!open) return;
    void api
      .phoneCompanionInfo()
      .then((info) => setPairedPhones(info.devices ?? []))
      .catch(() => undefined);
  }, [open]);

  useEffect(() => {
    if (!marginFocus.current) setMarginDraft(String(prefs.margin));
  }, [prefs.margin]);

  const target: NotificationTarget =
    prefs.target === "phone" || prefs.target === "both" ? prefs.target : "pc";
  const targetLabel =
    target === "phone" ? "На телефон" : target === "both" ? "ПК + телефон" : "На ПК";
  const positionLabel =
    NOTIFICATION_POSITIONS.find((item) => item.id === prefs.position)?.label ?? "Снизу справа";
  const summary = prefs.enabled
    ? `${targetLabel} · ${positionLabel} · ${formatDuration(prefs.durationMs)}${prefs.replaceSystem ? " · Windows" : ""}`
    : "Выкл";

  const applyMargin = (text: string, clamp: boolean) => {
    const parsed = Number(text);
    if (!Number.isFinite(parsed)) {
      if (clamp) setMarginDraft(String(prefs.margin));
      return;
    }
    const rounded = Math.round(parsed);
    const inRange = rounded >= MIN_NOTIFICATION_MARGIN && rounded <= MAX_NOTIFICATION_MARGIN;
    if (!inRange && !clamp) return;
    const nextMargin = Math.min(
      MAX_NOTIFICATION_MARGIN,
      Math.max(MIN_NOTIFICATION_MARGIN, rounded),
    );
    if (clamp) setMarginDraft(String(nextMargin));
    if (nextMargin === prefs.margin) return;
    run(() => applyNotifications(state, { margin: nextMargin }));
  };

  const sample = PREVIEW_SAMPLES[previewTone];

  const triggerTest = () => {
    notify.show({
      title: sample.title,
      body: sample.body,
      tone: previewTone,
      source: sample.source,
    });
  };

  return (
    <section className={`${settingsCardClass} !p-1.5`}>
      <button
        type="button"
        className={rowButtonClass}
        aria-expanded={open}
        onClick={() => setOpen((current) => !current)}
      >
        <span className="shrink-0 text-[13px] tracking-tight text-ink">Уведомления</span>
        <span className="flex min-w-0 items-center gap-2">
          <span className="truncate text-[11px] text-faint">{summary}</span>
          <span className="inline-flex shrink-0">
            <ExpandIcon open={open} />
          </span>
        </span>
      </button>

      {open ? (
        <div className="mt-1 flex flex-col gap-3 border-t border-line pt-1 pb-2">
          <SettingToggle
            label="Всплывающие уведомления"
            hint="Единые уведомления Lumen для скриншотов, буфера, перевода, телефона и настроек."
            on={prefs.enabled}
            onToggle={() => run(() => applyNotifications(state, { enabled: !prefs.enabled }))}
          />

          <div
            className={`flex flex-col gap-3 px-2.5 transition-opacity duration-150 ${
              prefs.enabled ? "" : "pointer-events-none opacity-45"
            }`}
          >
            <div className="-mx-2.5 border-b border-line pb-1">
              <SettingToggle
                label="Заменить системные уведомления"
                hint="Скрывает стандартные баннеры Windows и показывает их через уведомления Lumen."
                on={prefs.replaceSystem}
                onToggle={() =>
                  run(() => applyNotifications(state, { replaceSystem: !prefs.replaceSystem }))
                }
              />
            </div>

            {/* Куда отправлять уведомления: ПК / Телефон / Оба */}
            <div className="border-b border-line pb-3">
              <div className="flex items-baseline justify-between gap-2">
                <span className="text-[13px] tracking-tight text-ink">
                  Куда отправлять уведомления
                </span>
                <span className="text-[11px] text-faint">{targetLabel}</span>
              </div>
              <span className="mt-0.5 block text-[11.5px] leading-relaxed text-faint">
                В режиме «На телефон» уведомления Lumen уходят на смартфон (и в веб-панель), не всплывая на экране ПК.
              </span>
              <div className="mt-2 grid grid-cols-3 gap-1.5">
                {(
                  [
                    ["pc", "На ПК"],
                    ["phone", "На телефон"],
                    ["both", "ПК и телефон"],
                  ] as const
                ).map(([id, label]) => {
                  const active = target === id;
                  return (
                    <button
                      key={id}
                      type="button"
                      aria-pressed={active}
                      onClick={() => run(() => applyNotifications(state, { target: id }))}
                      className={`rounded-xl border px-2 py-1.5 text-[11.5px] font-medium transition-colors ${
                        active
                          ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-ink"
                          : "border-line bg-surface text-muted hover:text-ink"
                      }`}
                    >
                      {label}
                    </button>
                  );
                })}
              </div>

              {target !== "pc" ? (
                <div className="mt-2">
                  <label className="flex flex-col gap-1">
                    <span className="text-[11px] text-muted">Получатель на телефоне</span>
                    <select
                      value={prefs.phoneDeviceId ?? ""}
                      onChange={(e) =>
                        run(() =>
                          applyNotifications(state, {
                            phoneDeviceId: e.target.value || null,
                          }),
                        )
                      }
                      className={settingsInputClass}
                    >
                      <option value="">Все подключённые телефоны ({pairedPhones.length})</option>
                      {pairedPhones.map((dev) => (
                        <option key={dev.id} value={dev.id}>
                          {dev.deviceName} ({dev.host})
                        </option>
                      ))}
                    </select>
                  </label>
                </div>
              ) : null}
            </div>

            {/* Живое превью */}
            <div className="flex flex-col gap-2">
              <div className="flex items-center justify-between gap-2">
                <span className="text-[12px] text-muted">Предпросмотр</span>
                <div className="flex items-center gap-1">
                  {(["success", "info", "warning", "error"] as const).map((tone) => {
                    const active = previewTone === tone;
                    return (
                      <button
                        key={tone}
                        type="button"
                        aria-pressed={active}
                        className={`rounded-md border px-1.5 py-0.5 text-[10.5px] transition-[border-color,background-color,color] duration-150 ${
                          active
                            ? "border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-ink"
                            : "border-transparent bg-transparent text-faint hover:bg-[var(--color-hover)] hover:text-ink"
                        }`}
                        onClick={() => setPreviewTone(tone)}
                      >
                        {PREVIEW_SAMPLES[tone].label}
                      </button>
                    );
                  })}
                </div>
              </div>

              <div className="rounded-xl border border-line/80 bg-void/70 p-2.5">
                <NoticeCard
                  preview
                  title={sample.title}
                  body={sample.body}
                  tone={previewTone}
                  source={sample.source}
                  position={prefs.position}
                  compact={prefs.compact}
                />
              </div>

              <div className="flex items-center justify-end gap-1.5">
                <button
                  type="button"
                  className={ghostButtonClass}
                  onClick={() => notify.dismiss()}
                >
                  Скрыть
                </button>
                <button type="button" className={primaryButtonClass} onClick={triggerTest}>
                  Показать на экране
                </button>
              </div>
            </div>

            {/* Место показа */}
            <div className="border-t border-line pt-3">
              <div className="flex items-baseline justify-between gap-3">
                <span className="text-[13px] tracking-tight text-ink">Место показа</span>
                <span className="text-[11px] text-faint">{positionLabel}</span>
              </div>
              <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                Выбери угол или край экрана, где появляются уведомления.
              </span>

              <div className="mt-2.5 rounded-xl border border-line bg-panel/70 p-2">
                <div className="grid grid-cols-3 gap-1.5">
                  {POSITION_GRID.map((item) => {
                    const active = prefs.position === item.id;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        aria-pressed={active}
                        aria-label={item.label}
                        title={item.label}
                        className={`flex h-11 rounded-lg border p-1.5 transition-[border-color,background-color] duration-150 ${item.alignClass} ${
                          active
                            ? "border-[color-mix(in_srgb,var(--color-signal)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_14%,var(--color-surface))]"
                            : "border-line bg-surface enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))]"
                        }`}
                        onClick={() => {
                          if (prefs.position === item.id) return;
                          run(() => applyNotifications(state, { position: item.id }));
                        }}
                      >
                        <span
                          className={`block h-2.5 w-6 rounded-[3px] transition-colors duration-150 ${
                            active ? "bg-signal" : "bg-muted/35"
                          }`}
                        />
                      </button>
                    );
                  })}
                </div>
              </div>

              <div className="mt-3 flex items-end gap-3">
                <div className="flex min-w-0 flex-1 flex-col gap-1">
                  <span className="font-mono text-[11px] text-muted">монитор</span>
                  <div className="grid grid-cols-2 gap-1 rounded-xl border border-line bg-surface p-1">
                    {WINDOW_MONITORS.map((item) => {
                      const active = prefs.monitor === item.id;
                      return (
                        <button
                          key={item.id}
                          type="button"
                          aria-pressed={active}
                          className={`rounded-lg border px-2.5 py-1.5 text-[12px] transition-[border-color,background-color,color] duration-150 ${
                            active
                              ? "border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-ink"
                              : "border-transparent bg-transparent text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                          }`}
                          onClick={() => {
                            if (prefs.monitor === item.id) return;
                            run(() => applyNotifications(state, { monitor: item.id }));
                          }}
                        >
                          {item.label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <label className="flex w-[112px] shrink-0 flex-col gap-1">
                  <span className="font-mono text-[11px] text-muted">отступ, px</span>
                  <input
                    className={settingsInputClass}
                    type="number"
                    inputMode="numeric"
                    min={MIN_NOTIFICATION_MARGIN}
                    max={MAX_NOTIFICATION_MARGIN}
                    step={4}
                    value={marginDraft}
                    onFocus={() => {
                      marginFocus.current = true;
                    }}
                    onChange={(event) => {
                      const value = event.target.value;
                      setMarginDraft(value);
                      applyMargin(value, false);
                    }}
                    onBlur={(event) => {
                      marginFocus.current = false;
                      applyMargin(event.currentTarget.value, true);
                    }}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") event.currentTarget.blur();
                    }}
                  />
                </label>
              </div>
            </div>

            {/* Длительность показа */}
            <div className="border-t border-line pt-3">
              <div className="flex items-baseline justify-between gap-3">
                <span className="text-[13px] tracking-tight text-ink">Длительность показа</span>
                <span className="font-mono text-[11px] text-muted">
                  {formatDuration(prefs.durationMs)}
                </span>
              </div>
              <span className="mt-1 block text-[12px] leading-relaxed text-faint">
                При наведении курсора таймер ставится на паузу.
              </span>

              <div className="mt-2.5 grid grid-cols-4 gap-1 rounded-xl border border-line bg-surface p-1">
                {DURATION_PRESETS.map((preset) => {
                  const active = prefs.durationMs === preset.ms;
                  return (
                    <button
                      key={preset.ms}
                      type="button"
                      aria-pressed={active}
                      className={`rounded-lg border px-2 py-1.5 font-mono text-[11.5px] transition-[border-color,background-color,color] duration-150 ${
                        active
                          ? "border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-ink"
                          : "border-transparent bg-transparent text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                      }`}
                      onClick={() => {
                        if (prefs.durationMs === preset.ms) return;
                        run(() => applyNotifications(state, { durationMs: preset.ms }));
                      }}
                    >
                      {preset.label}
                    </button>
                  );
                })}
              </div>

              <input
                type="range"
                aria-label="Длительность показа уведомлений"
                className="mt-2.5 w-full accent-[var(--color-signal)]"
                min={MIN_NOTIFICATION_DURATION_MS}
                max={MAX_NOTIFICATION_DURATION_MS}
                step={200}
                value={prefs.durationMs}
                onChange={(event) => {
                  const nextMs = Number(event.target.value);
                  if (!Number.isFinite(nextMs) || nextMs === prefs.durationMs) return;
                  run(() => applyNotifications(state, { durationMs: nextMs }));
                }}
              />
            </div>

            {/* Поведение и вид */}
            <div className="-mx-2.5 border-t border-line pt-1">
              <SettingToggle
                label="Компактный вид"
                hint="Меньше высота и отступы, текст в одну строку."
                on={prefs.compact}
                onToggle={() => run(() => applyNotifications(state, { compact: !prefs.compact }))}
              />
              <SettingToggle
                label="Звуковой сигнал"
                hint="Короткий мягкий звук при появлении уведомления."
                on={prefs.sound}
                onToggle={() => run(() => applyNotifications(state, { sound: !prefs.sound }))}
              />
            </div>
          </div>
        </div>
      ) : null}
    </section>
  );
}
