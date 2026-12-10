import { useEffect, useState } from "react";

import { formatRemaining, PRAYER_LABELS, PRAYER_ORDER } from "@features/prayer";
import { api, desktop } from "@shared/api";
import { samplePrayerStatus } from "@shared/api/mocks";
import type { PrayerStatus } from "@shared/model/types";
import { FlyoutCard } from "./shell";

export const PRAYER_FLYOUT_WIDTH = 272;
export const PRAYER_FLYOUT_HEIGHT = 278;

export function PrayerFlyout({ seq }: { seq: number }) {
  const [status, setStatus] = useState<PrayerStatus>(samplePrayerStatus);

  useEffect(() => {
    let stop = false;
    void api.dockFlyoutResize(PRAYER_FLYOUT_WIDTH, PRAYER_FLYOUT_HEIGHT);
    void api
      .prayerStatus()
      .then((next) => {
        if (!stop) setStatus(next);
      })
      .catch(() => undefined);

    const tick = window.setInterval(() => {
      setStatus((cur) =>
        cur.remainingSeconds > 0
          ? { ...cur, remainingSeconds: cur.remainingSeconds - 1 }
          : cur,
      );
    }, 1000);

    return () => {
      stop = true;
      window.clearInterval(tick);
    };
  }, [seq]);

  return (
    <FlyoutCard style={{ width: PRAYER_FLYOUT_WIDTH }}>
      <div className="flyout-head">
        <span className="flyout-title">{status.place || "Время намаза"}</span>
        <span className="flyout-ups-mode">
          {status.nextPrayer ? `через ${formatRemaining(status.remainingSeconds)}` : "—"}
        </span>
      </div>

      <div className="flyout-ups-charge">
        <b>{status.nextTime || "—"}</b>
        <span>
          {status.nextPrayer ? `следующий: ${PRAYER_LABELS[status.nextPrayer]}` : "нет данных"}
        </span>
      </div>

      <dl className="flyout-ups-rows">
        {PRAYER_ORDER.map((name) => {
          const isNext = status.nextPrayer === name;
          return (
            <div key={name} style={isNext ? { color: "var(--dock-accent, #7cb4ff)" } : undefined}>
              <dt>{PRAYER_LABELS[name]}</dt>
              <dd>{status.timings[name] || "—"}</dd>
            </div>
          );
        })}
      </dl>

      {desktop() ? (
        <button
          type="button"
          className="mt-2.5 w-full rounded-lg border border-white/10 bg-white/5 py-1.5 text-[11.5px] font-medium text-inherit transition-colors hover:bg-white/10"
          onClick={() => {
            void api.show("prayer");
          }}
        >
          Открыть расписание и настройки
        </button>
      ) : null}
    </FlyoutCard>
  );
}
