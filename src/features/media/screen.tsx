import { type CSSProperties, useEffect, useState } from "react";

import { useMainState } from "@entities/app";
import { ReloadButton } from "@shared/ui";
import { formatMediaTime, useMedia } from "./use-media";

export function MediaScreen() {
  const mainState = useMainState();
  const {
    snapshot,
    sessions,
    currentSession,
    setSelectedId,
    livePositionMs,
    draggingSeekRef,
    error,
    runAction,
    seekTo,
    setVolume,
    setMuted,
  } = useMedia(true);

  const [seekDraft, setSeekDraft] = useState<number | null>(null);

  useEffect(() => {
    setSeekDraft(null);
    draggingSeekRef.current = false;
  }, [currentSession?.id, draggingSeekRef]);

  const masterVolume = snapshot?.masterVolume ?? 100;
  const masterMuted = snapshot?.masterMuted ?? false;

  const duration = currentSession?.durationMs ?? 0;
  const displayPos = seekDraft ?? livePositionMs;
  const seekMin = currentSession?.startMs ?? 0;
  const seekMax = currentSession?.endMs || duration || 1;
  const seekPct =
    seekMax > seekMin
      ? Math.max(0, Math.min(100, ((displayPos - seekMin) / (seekMax - seekMin)) * 100))
      : 0;
  const isPlaying = currentSession?.status === "playing";
  const hasAppVolume =
    currentSession?.audioSessionId != null && currentSession.appVolume != null;

  return (
    <div className="flex flex-col gap-3">
      <header className="flex items-center justify-between gap-2">
        <div>
          <h1 className="m-0 text-[15px] font-medium tracking-tight text-ink">Медиа</h1>
          <p className="m-0 mt-0.5 text-[11.5px] text-faint">
            Управление текущим воспроизведением и громкостью на ПК
          </p>
        </div>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            className="rounded-lg border border-line bg-surface px-2.5 py-1 text-[11.5px] text-muted transition-colors hover:border-line-strong hover:text-ink"
            onClick={() => mainState.setFeatureSettings("media")}
          >
            Настройки
          </button>
          <ReloadButton />
        </div>
      </header>

      {error ? (
        <div className="rounded-xl border border-[rgba(220,88,88,0.28)] bg-[rgba(220,88,88,0.08)] px-3 py-2 text-[12px] text-warn-soft">
          {error}
        </div>
      ) : null}

      {sessions.length > 1 ? (
        <div className="flex flex-wrap gap-1.5">
          {sessions.map((s) => {
            const active = s.id === currentSession?.id;
            return (
              <button
                key={s.id}
                type="button"
                onClick={() => setSelectedId(s.id)}
                className={`rounded-lg border px-2.5 py-1 text-[11.5px] transition-colors ${
                  active
                    ? "border-signal bg-[rgba(82,184,123,0.14)] text-ink"
                    : "border-line bg-surface text-muted hover:border-line-strong hover:text-ink"
                }`}
              >
                {s.appName}
                {s.status === "playing" ? " · ▶" : ""}
              </button>
            );
          })}
        </div>
      ) : null}

      {currentSession ? (
        <section className="flex flex-col gap-3 rounded-2xl border border-line bg-surface p-4">
          <div className="flex items-center gap-3.5">
            {currentSession.thumbnail ? (
              <img
                src={currentSession.thumbnail}
                alt={currentSession.title || currentSession.appName}
                className="size-16 shrink-0 rounded-xl border border-line object-cover"
              />
            ) : (
              <div className="flex size-16 shrink-0 items-center justify-center rounded-xl border border-line bg-[rgba(255,255,255,0.04)] text-faint">
                <svg
                  width="26"
                  height="26"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.7"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                >
                  <circle cx="12" cy="12" r="9" />
                  <polygon points="10 8.5 16 12 10 15.5 10 8.5" fill="currentColor" stroke="none" />
                </svg>
              </div>
            )}

            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <span className="rounded-md border border-line bg-[rgba(255,255,255,0.04)] px-1.5 py-0.5 text-[10px] font-medium text-muted">
                  {currentSession.appName}
                </span>
                <span className="text-[10.5px] text-faint">
                  {isPlaying ? "Воспроизводится" : "На паузе"}
                </span>
              </div>
              <div className="mt-1 truncate text-[14.5px] font-medium text-ink">
                {currentSession.title || "Без названия"}
              </div>
              {currentSession.artist || currentSession.album ? (
                <div className="mt-0.5 truncate text-[12px] text-muted">
                  {[currentSession.artist, currentSession.album].filter(Boolean).join(" · ")}
                </div>
              ) : null}
            </div>
          </div>

          {duration > 0 ? (
            <div className="flex flex-col gap-1">
              <input
                type="range"
                min={currentSession.startMs}
                max={currentSession.endMs || duration}
                step={500}
                value={Math.min(currentSession.endMs || duration, Math.max(currentSession.startMs, displayPos))}
                disabled={!currentSession.canSeek}
                onPointerDown={() => {
                  draggingSeekRef.current = true;
                }}
                onChange={(e) => {
                  setSeekDraft(Number(e.target.value));
                }}
                onPointerUp={(e) => {
                  draggingSeekRef.current = false;
                  const val = Number((e.target as HTMLInputElement).value);
                  setSeekDraft(null);
                  void seekTo(val);
                }}
                onKeyUp={(e) => {
                  const val = Number((e.target as HTMLInputElement).value);
                  setSeekDraft(null);
                  void seekTo(val);
                }}
                aria-label="Позиция воспроизведения"
                className="w-full disabled:cursor-default disabled:opacity-50"
                style={{ "--fill": `${seekPct}%` } as CSSProperties}
              />
              <div className="flex items-center justify-between text-[11px] tabular-nums text-faint">
                <span>{formatMediaTime(displayPos)}</span>
                <span>{formatMediaTime(duration)}</span>
              </div>
            </div>
          ) : null}

          <div className="flex items-center justify-center gap-2 pt-1">
            {currentSession.canShuffle ? (
              <button
                type="button"
                onClick={() => void runAction("shuffle")}
                title="Перемешать"
                aria-pressed={currentSession.shuffle}
                className={`inline-flex size-8 items-center justify-center rounded-lg border text-[12px] transition-colors ${
                  currentSession.shuffle
                    ? "border-signal bg-[rgba(82,184,123,0.16)] text-ink"
                    : "border-transparent bg-transparent text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                }`}
              >
                ⇄
              </button>
            ) : null}

            <button
              type="button"
              disabled={!currentSession.canPrev}
              onClick={() => void runAction("prev")}
              title="Предыдущий"
              aria-label="Предыдущий"
              className="inline-flex size-9 items-center justify-center rounded-xl border border-line bg-[rgba(255,255,255,0.03)] text-ink transition-colors hover:bg-[var(--color-hover)] disabled:cursor-not-allowed disabled:opacity-35"
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
                <path d="M6 6h2v12H6zm3.5 6 8.5 6V6z" />
              </svg>
            </button>

            <button
              type="button"
              disabled={!currentSession.canSeek}
              onClick={() => void runAction("seek_back_10")}
              title="Назад 10 сек"
              className="inline-flex h-9 items-center justify-center rounded-xl border border-line bg-[rgba(255,255,255,0.03)] px-2.5 text-[11.5px] font-medium text-muted transition-colors hover:bg-[var(--color-hover)] hover:text-ink disabled:cursor-not-allowed disabled:opacity-35"
            >
              −10с
            </button>

            <button
              type="button"
              disabled={!currentSession.canPlay && !currentSession.canPause}
              onClick={() => void runAction("toggle")}
              title={isPlaying ? "Пауза" : "Воспроизвести"}
              aria-label={isPlaying ? "Пауза" : "Воспроизвести"}
              className="inline-flex size-11 items-center justify-center rounded-full bg-signal text-white shadow transition-transform hover:scale-[1.03] active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40"
            >
              {isPlaying ? (
                <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor">
                  <path d="M6 5h4v14H6zm8 0h4v14h-4z" />
                </svg>
              ) : (
                <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor">
                  <path d="M8 5v14l11-7z" />
                </svg>
              )}
            </button>

            <button
              type="button"
              disabled={!currentSession.canSeek}
              onClick={() => void runAction("seek_fwd_10")}
              title="Вперёд 10 сек"
              className="inline-flex h-9 items-center justify-center rounded-xl border border-line bg-[rgba(255,255,255,0.03)] px-2.5 text-[11.5px] font-medium text-muted transition-colors hover:bg-[var(--color-hover)] hover:text-ink disabled:cursor-not-allowed disabled:opacity-35"
            >
              +10с
            </button>

            <button
              type="button"
              disabled={!currentSession.canNext}
              onClick={() => void runAction("next")}
              title="Следующий"
              aria-label="Следующий"
              className="inline-flex size-9 items-center justify-center rounded-xl border border-line bg-[rgba(255,255,255,0.03)] text-ink transition-colors hover:bg-[var(--color-hover)] disabled:cursor-not-allowed disabled:opacity-35"
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
                <path d="M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z" />
              </svg>
            </button>

            {currentSession.canRepeat ? (
              <button
                type="button"
                onClick={() => void runAction("repeat")}
                title={`Повтор: ${currentSession.repeat}`}
                aria-pressed={currentSession.repeat !== "none"}
                className={`inline-flex size-8 items-center justify-center rounded-lg border text-[12px] transition-colors ${
                  currentSession.repeat !== "none"
                    ? "border-signal bg-[rgba(82,184,123,0.16)] text-ink"
                    : "border-transparent bg-transparent text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                }`}
              >
                {currentSession.repeat === "track" ? "↻1" : "↻"}
              </button>
            ) : null}
          </div>
        </section>
      ) : (
        <section className="flex flex-col items-center justify-center gap-3 rounded-2xl border border-line bg-surface px-4 py-6 text-center">
          <div className="flex flex-col gap-1">
            <div className="text-[13px] font-medium text-ink">
              Активная SMTC-сессия не обнаружена
            </div>
            <div className="text-[11.5px] leading-relaxed text-faint">
              Если видео играет в браузере (например, Яндекс Браузер), включите{" "}
              <code className="rounded bg-[rgba(255,255,255,0.06)] px-1 py-0.5 text-[10.5px] text-muted">
                #hardware-media-key-handling
              </code>{" "}
              во флагах браузера — тогда появятся обложка, название и перемотка. Ниже доступны системные медиа-клавиши и громкость приложений.
            </div>
          </div>

          <div className="flex items-center justify-center gap-2">
            <button
              type="button"
              onClick={() => void runAction("prev", "global")}
              title="Предыдущий"
              aria-label="Предыдущий"
              className="inline-flex size-9 items-center justify-center rounded-xl border border-line bg-[rgba(255,255,255,0.03)] text-ink transition-colors hover:bg-[var(--color-hover)]"
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
                <path d="M6 6h2v12H6zm3.5 6 8.5 6V6z" />
              </svg>
            </button>
            <button
              type="button"
              onClick={() => void runAction("toggle", "global")}
              title="Пауза / Воспроизвести"
              aria-label="Пауза / Воспроизвести"
              className="inline-flex size-11 items-center justify-center rounded-full bg-signal text-white shadow transition-transform hover:scale-[1.03] active:scale-[0.98]"
            >
              <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor">
                <path d="M6 5h4v14H6zm8 0h4v14h-4z" />
              </svg>
            </button>
            <button
              type="button"
              onClick={() => void runAction("next", "global")}
              title="Следующий"
              aria-label="Следующий"
              className="inline-flex size-9 items-center justify-center rounded-xl border border-line bg-[rgba(255,255,255,0.03)] text-ink transition-colors hover:bg-[var(--color-hover)]"
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
                <path d="M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z" />
              </svg>
            </button>
          </div>
        </section>
      )}

      <section className="flex flex-col gap-2.5 rounded-2xl border border-line bg-surface p-3.5">
        <div className="text-[11px] font-medium text-faint">Громкость</div>

        {hasAppVolume ? (
          <div className="flex items-center gap-2.5">
            <button
              type="button"
              onClick={() =>
                void setMuted(currentSession.audioSessionId!, !currentSession.appMuted)
              }
              title={currentSession.appMuted ? "Включить звук приложения" : "Выключить звук приложения"}
              className="inline-flex h-7 min-w-[92px] items-center gap-1.5 rounded-lg border border-line bg-[rgba(255,255,255,0.03)] px-2 text-[11.5px] text-ink hover:bg-[var(--color-hover)]"
            >
              <span>{currentSession.appMuted ? "🔇" : "🔊"}</span>
              <span className="truncate">{currentSession.appName}</span>
            </button>
            <input
              type="range"
              min={0}
              max={100}
              value={currentSession.appVolume ?? 100}
              onChange={(e) =>
                void setVolume(currentSession.audioSessionId!, Number(e.target.value))
              }
              aria-label={`Громкость ${currentSession.appName}`}
              className="flex-1"
              style={
                {
                  "--fill": `${currentSession.appMuted ? 0 : (currentSession.appVolume ?? 100)}%`,
                } as CSSProperties
              }
            />
            <span className="w-8 text-right text-[11.5px] tabular-nums text-muted">
              {currentSession.appVolume ?? 100}%
            </span>
          </div>
        ) : (
          (snapshot?.audioSessions ?? []).slice(0, 4).map((app) => (
            <div key={app.id} className="flex items-center gap-2.5">
              <button
                type="button"
                onClick={() => void setMuted(app.id, !app.muted)}
                title={app.muted ? "Включить звук приложения" : "Выключить звук приложения"}
                className="inline-flex h-7 w-[110px] shrink-0 items-center gap-1.5 rounded-lg border border-line bg-[rgba(255,255,255,0.03)] px-2 text-[11.5px] text-ink hover:bg-[var(--color-hover)]"
              >
                <span>{app.muted ? "🔇" : "🔊"}</span>
                <span className="truncate">{app.name}</span>
              </button>
              <input
                type="range"
                min={0}
                max={100}
                value={app.volume}
                onChange={(e) => void setVolume(app.id, Number(e.target.value))}
                aria-label={`Громкость ${app.name}`}
                className="flex-1"
                style={{ "--fill": `${app.muted ? 0 : app.volume}%` } as CSSProperties}
              />
              <span className="w-8 text-right text-[11.5px] tabular-nums text-muted">
                {app.volume}%
              </span>
            </div>
          ))
        )}

        <div className="flex items-center gap-2.5">
          <button
            type="button"
            onClick={() => void setMuted("master", !masterMuted)}
            title={masterMuted ? "Включить общий звук" : "Выключить общий звук"}
            className="inline-flex h-7 min-w-[92px] items-center gap-1.5 rounded-lg border border-line bg-[rgba(255,255,255,0.03)] px-2 text-[11.5px] text-ink hover:bg-[var(--color-hover)]"
          >
            <span>{masterMuted ? "🔇" : "🔊"}</span>
            <span>Система</span>
          </button>
          <input
            type="range"
            min={0}
            max={100}
            value={masterVolume}
            onChange={(e) => void setVolume("master", Number(e.target.value))}
            aria-label="Общая громкость ПК"
            className="flex-1"
            style={{ "--fill": `${masterMuted ? 0 : masterVolume}%` } as CSSProperties}
          />
          <span className="w-8 text-right text-[11.5px] tabular-nums text-muted">
            {masterVolume}%
          </span>
        </div>
      </section>
    </div>
  );
}
