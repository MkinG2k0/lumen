import { useState } from "react";

import type { PrayerName, PrayerPrefs, PrayerStatus } from "@shared/model/types";
import { computePrayerProgress, formatRemaining, PRAYER_LABELS, PRAYER_ORDER } from "./model";
import { PrayerSettingsFields } from "./settings-fields";

type Props = {
  status: PrayerStatus;
  prefs: PrayerPrefs;
  loading: boolean;
  onRefresh: () => void;
  onChangePrefs: (next: PrayerPrefs) => void;
  onTestNotify: () => void;
};

export function PrayerView({
  status,
  prefs,
  loading,
  onRefresh,
  onChangePrefs,
  onTestNotify,
}: Props) {
  const [tab, setTab] = useState<"schedule" | "settings">("schedule");
  const next = status.nextPrayer;
  const progress = computePrayerProgress(status.timings, next, status.remainingSeconds);

  const togglePrayerNotification = (name: PrayerName) => {
    onChangePrefs({
      ...prefs,
      enabledPrayers: {
        ...prefs.enabledPrayers,
        [name]: !prefs.enabledPrayers[name],
      },
    });
  };

  return (
    <div className="flex h-full flex-col gap-3 overflow-y-auto p-3.5 text-ink">
      {/* Шапка */}
      <div className="flex items-center justify-between gap-2">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <h1 className="m-0 truncate text-[15px] font-semibold tracking-[-0.01em] text-ink">
              {status.place || prefs.city || "Время намаза"}
            </h1>
            {prefs.priorityNotify ? (
              <span className="shrink-0 rounded-full border border-signal/40 bg-signal/12 px-2 py-0.5 text-[10px] font-medium text-signal">
                Приоритет
              </span>
            ) : null}
          </div>
          <p className="m-0 mt-0.5 truncate text-[11.5px] text-faint">
            {status.hijriDate ? `${status.hijriDate} · ` : ""}
            {status.sunrise ? `Восход ${status.sunrise}` : status.dateKey}
          </p>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            onClick={onRefresh}
            disabled={loading}
            title="Обновить расписание"
            className="rounded-[10px] border border-line bg-surface px-2.5 py-1.5 text-[11.5px] text-muted transition-colors hover:border-line-strong hover:text-ink disabled:opacity-50"
          >
            {loading ? "…" : "Обновить"}
          </button>
          <button
            type="button"
            onClick={() => setTab((cur) => (cur === "schedule" ? "settings" : "schedule"))}
            aria-pressed={tab === "settings"}
            className={`rounded-[10px] border px-2.5 py-1.5 text-[11.5px] font-medium transition-colors ${
              tab === "settings"
                ? "border-signal/60 bg-signal/15 text-ink"
                : "border-line bg-surface text-muted hover:text-ink"
            }`}
          >
            {tab === "settings" ? "Расписание" : "Настройки"}
          </button>
        </div>
      </div>

      {status.error ? (
        <div className="rounded-xl border border-warn/40 bg-warn/10 px-3 py-2 text-[12px] text-warn-soft">
          {status.error}
        </div>
      ) : null}

      {tab === "settings" ? (
        <PrayerSettingsFields
          prefs={prefs}
          resolvedTimezone={status.timezone}
          onChange={onChangePrefs}
        />
      ) : (
        <>
          {/* Карточка следующего намаза */}
          <div className="lumen-card relative overflow-hidden rounded-[16px] border border-line bg-[linear-gradient(135deg,color-mix(in_srgb,var(--color-signal)_14%,transparent),transparent_60%),var(--color-surface)] p-4">
            <div className="flex items-start justify-between gap-3">
              <div>
                <span className="text-[11px] font-medium tracking-[0.04em] text-muted uppercase">
                  Следующий намаз
                </span>
                <div className="mt-1 flex items-baseline gap-2.5">
                  <span className="text-[22px] font-semibold tracking-[-0.02em] text-ink">
                    {next ? PRAYER_LABELS[next] : "—"}
                  </span>
                  <span className="font-mono text-[20px] font-medium text-signal">
                    {status.nextTime || "—"}
                  </span>
                </div>
              </div>
              <div className="text-right">
                <span className="text-[11px] text-faint">Осталось</span>
                <div className="mt-0.5 font-mono text-[15px] font-medium text-ink">
                  {next ? formatRemaining(status.remainingSeconds) : "—"}
                </div>
              </div>
            </div>

            <div className="mt-3 h-1.5 w-full overflow-hidden rounded-full bg-[var(--color-hover)]">
              <div
                className="h-full rounded-full bg-signal transition-[width] duration-500"
                style={{ width: `${progress}%` }}
              />
            </div>

            <div className="mt-3 flex flex-wrap items-center justify-between gap-2 text-[11px] text-muted">
              <span>
                Напоминание:{" "}
                <strong className="font-medium text-ink">
                  {prefs.remindBeforeMin > 0 ? `за ${prefs.remindBeforeMin} мин` : "выкл"}
                </strong>
              </span>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() =>
                    onChangePrefs({ ...prefs, showInToolbar: !prefs.showInToolbar })
                  }
                  className={`rounded-md border px-2 py-0.5 text-[10.5px] transition-colors ${
                    prefs.showInToolbar
                      ? "border-signal/50 bg-signal/12 text-signal"
                      : "border-line bg-transparent text-faint hover:text-ink"
                  }`}
                >
                  {prefs.showInToolbar ? "В тулбаре: вкл" : "В тулбаре: выкл"}
                </button>
                <button
                  type="button"
                  onClick={onTestNotify}
                  className="rounded-md border border-line bg-transparent px-2 py-0.5 text-[10.5px] text-muted transition-colors hover:text-ink"
                >
                  Тест уведы
                </button>
              </div>
            </div>
          </div>

          {/* Список пяти намазов */}
          <div className="flex flex-col gap-1.5">
            {PRAYER_ORDER.map((name) => {
              const isNext = next === name;
              const enabled = prefs.enabledPrayers[name];
              const time = status.timings[name] || "—";
              return (
                <div
                  key={name}
                  className={`flex items-center justify-between gap-3 rounded-xl border px-3.5 py-2.5 transition-colors ${
                    isNext
                      ? "border-signal/55 bg-[color-mix(in_srgb,var(--color-signal)_10%,var(--color-surface))]"
                      : "border-line bg-surface"
                  }`}
                >
                  <div className="flex items-center gap-2.5">
                    <span
                      className={`size-2 rounded-full ${
                        isNext ? "bg-signal shadow-[0_0_8px_var(--color-signal)]" : "bg-line-strong"
                      }`}
                    />
                    <span className={`text-[13.5px] ${isNext ? "font-semibold text-ink" : "text-ink"}`}>
                      {PRAYER_LABELS[name]}
                    </span>
                    {isNext ? (
                      <span className="rounded-md bg-signal/15 px-1.5 py-0.5 text-[10px] font-medium text-signal">
                        скоро
                      </span>
                    ) : null}
                  </div>

                  <div className="flex items-center gap-3">
                    <span
                      className={`font-mono text-[14px] ${
                        isNext ? "font-semibold text-signal" : "text-ink"
                      }`}
                    >
                      {time}
                    </span>
                    <button
                      type="button"
                      onClick={() => togglePrayerNotification(name)}
                      title={enabled ? "Уведомления включены" : "Уведомления отключены"}
                      aria-label={`Уведомления для ${PRAYER_LABELS[name]}`}
                      aria-pressed={enabled}
                      className={`rounded-lg border px-2 py-1 text-[10.5px] transition-colors ${
                        enabled
                          ? "border-line bg-panel text-muted hover:text-ink"
                          : "border-transparent bg-transparent text-faint line-through hover:text-muted"
                      }`}
                    >
                      {enabled ? "уведа" : "без"}
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        </>
      )}
    </div>
  );
}
