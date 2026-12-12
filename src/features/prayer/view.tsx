import { useState } from "react";

import type { PrayerName, PrayerPrefs, PrayerStatus } from "@shared/model/types";
import { computePrayerProgress, formatRemaining, PRAYER_LABELS, PRAYER_ORDER } from "./model";
import { PrayerSettingsFields } from "./settings-fields";
import { prayerAccent, PrayerRing, SolarDayArc } from "./widgets";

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
    <div className="flex h-full flex-col gap-2.5 overflow-y-auto px-0.5 pt-0.5 pb-1 text-ink">
      {/* Шапка */}
      <section className="aw-widget rounded-[18px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
        <div className="flex items-center justify-between gap-2">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <span
                className="size-1.5 shrink-0 rounded-full"
                style={{
                  background: "var(--color-signal)",
                  boxShadow: "0 0 6px var(--color-signal)",
                }}
                aria-hidden="true"
              />
              <h1 className="m-0 truncate text-[14.5px] font-semibold tracking-[-0.01em] text-ink">
                {status.place || prefs.city || "Время намаза"}
              </h1>
              {prefs.priorityNotify ? (
                <span
                  className="shrink-0 rounded-full px-2 py-0.5 font-mono text-[9.5px] font-semibold uppercase tracking-[0.06em]"
                  style={{
                    color: "var(--color-signal)",
                    background: "color-mix(in srgb, var(--color-signal) 14%, transparent)",
                    boxShadow: "inset 0 0 0 1px color-mix(in srgb, var(--color-signal) 28%, transparent)",
                  }}
                >
                  Приоритет
                </span>
              ) : null}
            </div>
            <p className="m-0 mt-0.5 truncate text-[11px] text-faint">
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
              className="rounded-xl border border-line bg-raised px-2.5 py-1.5 text-[11px] text-muted transition-colors hover:text-ink disabled:opacity-50"
            >
              {loading ? "…" : "Обновить"}
            </button>
            <button
              type="button"
              onClick={() => setTab((cur) => (cur === "schedule" ? "settings" : "schedule"))}
              aria-pressed={tab === "settings"}
              className={`rounded-xl border px-2.5 py-1.5 text-[11px] font-medium transition-colors ${
                tab === "settings"
                  ? "border-signal/60 bg-signal/15 text-ink"
                  : "border-line bg-raised text-muted hover:text-ink"
              }`}
            >
              {tab === "settings" ? "Расписание" : "Настройки"}
            </button>
          </div>
        </div>
      </section>

      {status.error ? (
        <div className="rounded-2xl border border-warn/40 bg-warn/10 px-3 py-2 text-[12px] text-warn-soft">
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
          {/* Главный виджет следующего намаза и солнечного цикла */}
          <section className="aw-widget rounded-[18px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_40%),var(--color-surface)] p-3">
            <div className="flex items-center justify-between gap-3">
              <div className="flex items-center gap-3.5 min-w-0">
                <PrayerRing
                  progress={progress}
                  remainingText={next ? formatRemaining(status.remainingSeconds) : "—"}
                  accent="var(--color-signal)"
                />
                <div className="min-w-0">
                  <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
                    Следующий намаз
                  </span>
                  <div className="mt-0.5 flex items-baseline gap-2">
                    <span className="truncate text-[22px] font-semibold tracking-[-0.02em] text-ink">
                      {next ? PRAYER_LABELS[next] : "—"}
                    </span>
                  </div>
                  <div className="mt-0.5 flex items-center gap-2">
                    <span
                      className="font-mono text-[16px] font-semibold tabular-nums"
                      style={{ color: "var(--color-signal)" }}
                    >
                      {status.nextTime || "—"}
                    </span>
                    <span className="font-mono text-[10.5px] text-faint tabular-nums">
                      · {progress}%
                    </span>
                  </div>
                </div>
              </div>
            </div>

            <div className="mt-3">
              <SolarDayArc
                timings={status.timings}
                sunrise={status.sunrise}
                nextPrayer={next}
                remainingSeconds={status.remainingSeconds}
              />
            </div>

            <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2 text-[11px] text-muted">
              <span>
                Напоминание:{" "}
                <strong className="font-medium text-ink">
                  {prefs.remindBeforeMin > 0 ? `за ${prefs.remindBeforeMin} мин` : "выкл"}
                </strong>
              </span>
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() =>
                    onChangePrefs({ ...prefs, showInToolbar: !prefs.showInToolbar })
                  }
                  className={`rounded-lg border px-2 py-0.5 text-[10.5px] transition-colors ${
                    prefs.showInToolbar
                      ? "border-signal/50 bg-signal/12 text-signal"
                      : "border-line bg-raised text-faint hover:text-ink"
                  }`}
                >
                  {prefs.showInToolbar ? "В тулбаре: вкл" : "В тулбаре: выкл"}
                </button>
                <button
                  type="button"
                  onClick={onTestNotify}
                  className="rounded-lg border border-line bg-raised px-2 py-0.5 text-[10.5px] text-muted transition-colors hover:text-ink"
                >
                  Тест уведы
                </button>
              </div>
            </div>
          </section>

          {/* Виджет расписания пяти намазов */}
          <section className="aw-widget rounded-[18px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_40%),var(--color-surface)] p-3">
            <div className="mb-2 flex items-center justify-between gap-2">
              <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-faint">
                Расписание дня
              </span>
              <span className="font-mono text-[10px] text-faint">5 намазов</span>
            </div>

            <div className="flex flex-col gap-1.5">
              {PRAYER_ORDER.map((name) => {
                const isNext = next === name;
                const enabled = prefs.enabledPrayers[name];
                const time = status.timings[name] || "—";
                const accent = isNext ? "var(--color-signal)" : prayerAccent(name);
                return (
                  <div
                    key={name}
                    className="aw-subcard flex items-center justify-between gap-3 rounded-[14px] border px-3 py-2 transition-colors"
                    style={
                      isNext
                        ? {
                            borderColor: "color-mix(in srgb, var(--color-signal) 50%, var(--color-line))",
                            background: "color-mix(in srgb, var(--color-signal) 10%, var(--color-raised))",
                          }
                        : undefined
                    }
                  >
                    <div className="flex items-center gap-2.5">
                      <span
                        className="size-2 shrink-0 rounded-full"
                        style={{
                          background: accent,
                          opacity: isNext ? 1 : 0.72,
                          boxShadow: isNext ? `0 0 8px ${accent}` : "none",
                        }}
                      />
                      <span className={`text-[13px] ${isNext ? "font-semibold text-ink" : "text-ink"}`}>
                        {PRAYER_LABELS[name]}
                      </span>
                      {isNext ? (
                        <span
                          className="rounded-full px-1.5 py-0.5 font-mono text-[9.5px] font-semibold uppercase tracking-[0.05em]"
                          style={{
                            color: "var(--color-signal)",
                            background: "color-mix(in srgb, var(--color-signal) 16%, transparent)",
                          }}
                        >
                          скоро
                        </span>
                      ) : null}
                    </div>

                    <div className="flex items-center gap-2.5">
                      <span
                        className="font-mono text-[13.5px] font-semibold tabular-nums"
                        style={{ color: isNext ? "var(--color-signal)" : "var(--color-ink)" }}
                      >
                        {time}
                      </span>
                      <button
                        type="button"
                        onClick={() => togglePrayerNotification(name)}
                        title={enabled ? "Уведомления включены" : "Уведомления отключены"}
                        aria-label={`Уведомления для ${PRAYER_LABELS[name]}`}
                        aria-pressed={enabled}
                        className={`rounded-lg border px-2 py-0.5 text-[10.5px] transition-colors ${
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
          </section>
        </>
      )}
    </div>
  );
}
