import { useMainState } from "@entities/app";
import { formatUpdateBytes, updatePercent } from "@shared/lib/updater";
import {
  ghostButtonClass,
  primaryButtonClass,
  settingsCardClass,
  statusBadgeClass,
} from "./controls";

export function UpdatesSection() {
  const { updater } = useMainState();

  if (!updater.supported) return null;

  const percent = updatePercent(updater.progress);
  const downloaded = updater.progress?.downloaded ?? 0;
  const installing = updater.phase === "downloading" && percent === 100;

  return (
    <section className={settingsCardClass}>
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-baseline gap-2">
          <span className="text-[13px] tracking-tight text-ink">Обновления</span>
          <span className="font-mono text-[11px] text-muted">
            v{updater.currentVersion ?? "…"}
          </span>
        </div>
        {updater.phase === "available" && updater.availableVersion ? (
          <span className={statusBadgeClass(true)}>v{updater.availableVersion}</span>
        ) : updater.phase === "up-to-date" ? (
          <span className={statusBadgeClass(false)}>актуально</span>
        ) : updater.phase === "downloading" && percent != null ? (
          <span className={statusBadgeClass(true)}>{percent}%</span>
        ) : null}
      </div>

      {updater.phase === "idle" ? (
        <p className="mt-1 mb-0 text-[12px] leading-relaxed text-faint">
          Проверка релизов на GitHub. Установка — только по кнопке.
        </p>
      ) : null}

      {updater.phase === "checking" ? (
        <p className="mt-1 mb-0 text-[12px] leading-relaxed text-muted">
          Проверяем обновления…
        </p>
      ) : null}

      {updater.phase === "up-to-date" ? (
        <p className="mt-1 mb-0 text-[12px] leading-relaxed text-signal">Уже последняя</p>
      ) : null}

      {updater.phase === "available" ? (
        <div className="mt-1">
          <p className="m-0 text-[12px] leading-relaxed text-ink">
            Доступна версия v{updater.availableVersion}
          </p>
          {updater.notes ? (
            <p className="mt-1 mb-0 line-clamp-2 text-[11px] leading-relaxed text-faint">
              {updater.notes}
            </p>
          ) : null}
        </div>
      ) : null}

      {updater.phase === "downloading" ? (
        <div className="mt-1.5">
          <p className="m-0 text-[12px] leading-relaxed text-muted">
            {installing
              ? "Установка…"
              : percent != null
                ? `Скачивание… ${percent}%`
                : `Скачивание… ${formatUpdateBytes(downloaded)}`}
          </p>
          <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-[var(--color-hover)]">
            <div
              className={`h-full rounded-full bg-signal transition-[width] duration-150 ${
                percent == null ? "w-1/2 animate-pulse" : ""
              }`}
              style={percent != null ? { width: `${percent}%` } : undefined}
            />
          </div>
        </div>
      ) : null}

      {updater.phase === "error" ? (
        <p className="mt-1 mb-0 text-[12px] leading-relaxed text-warn">
          {updater.error ?? "Не удалось проверить обновления"}
        </p>
      ) : null}

      <div className="mt-3 flex items-center gap-2">
        {updater.phase === "available" ? (
          <>
            <button
              type="button"
              className={primaryButtonClass}
              onClick={() => void updater.installUpdate()}
            >
              Скачать и установить
            </button>
            <button
              type="button"
              className={ghostButtonClass}
              onClick={() => void updater.checkForUpdate()}
            >
              Проверить
            </button>
          </>
        ) : updater.phase === "downloading" ? (
          <button
            type="button"
            className={`${primaryButtonClass} disabled:opacity-55`}
            disabled
          >
            {installing ? "Установка…" : "Скачивание…"}
          </button>
        ) : (
          <button
            type="button"
            className={`${primaryButtonClass} disabled:opacity-55`}
            disabled={updater.phase === "checking"}
            onClick={() => void updater.checkForUpdate()}
          >
            {updater.phase === "checking" ? "Проверка…" : "Проверить обновления"}
          </button>
        )}
      </div>
    </section>
  );
}
