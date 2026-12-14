import { type CSSProperties, useEffect, useState } from "react";

import { formatMediaTime, useMedia } from "@features/media";
import type { DockPrefs, StartMenuPrefs } from "@shared/model/types";
import { deriveStartMenuThemeVars } from "./themes";

export function StartMenuMediaSidebar({
  prefs,
  dockPrefs,
  open,
  width,
  height,
  showCover = true,
  showProgress: _showProgress = true,
  showVolume: _showVolume = true,
}: {
  prefs: StartMenuPrefs;
  dockPrefs: DockPrefs;
  open: boolean;
  width?: number;
  height?: number;
  showCover?: boolean;
  showProgress?: boolean;
  showVolume?: boolean;
}) {
  const {
    snapshot,
    sessions,
    currentSession,
    setSelectedId,
    livePositionMs,
    draggingSeekRef,
    runAction,
    seekTo,
    setVolume,
    setMuted,
  } = useMedia(open);

  const [seekDraft, setSeekDraft] = useState<number | null>(null);

  useEffect(() => {
    setSeekDraft(null);
    draggingSeekRef.current = false;
  }, [currentSession?.id, draggingSeekRef]);

  const themeVars = deriveStartMenuThemeVars(prefs, dockPrefs);
  const sidebarStyle: CSSProperties = {
    ...themeVars,
    "--sm-h": `${height ?? prefs.height}px`,
    "--sm-radius": `${prefs.radius}px`,
    ...(width ? { width: `${width}px`, minWidth: `${width}px` } : {}),
    ...(height ? { height: `${height}px` } : {}),
  } as CSSProperties;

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
    <aside
      className={`sm-phone-shell${prefs.blur ? " is-blur" : ""}`}
      style={sidebarStyle}
      aria-label="Медиа"
    >
      <div className="sm-phone-body justify-between">
        <div className="flex flex-col gap-3">
          <div className="sm-phone-head">
            <div className="sm-phone-title">
              <b>Медиа</b>
              <small>{currentSession ? currentSession.appName : "Ожидание плеера"}</small>
            </div>
            {currentSession ? (
              <span className="rounded-full border border-[var(--sm-border-soft)] bg-[var(--sm-surface)] px-2 py-0.5 text-[10px] font-medium text-[var(--sm-muted)]">
                {isPlaying ? "Играет" : "Пауза"}
              </span>
            ) : null}
          </div>

          {sessions.length > 1 ? (
            <div className="sm-phone-filters">
              {sessions.map((s) => {
                const active = s.id === currentSession?.id;
                return (
                  <button
                    key={s.id}
                    type="button"
                    className="sm-phone-filter"
                    aria-pressed={active}
                    onClick={() => setSelectedId(s.id)}
                  >
                    {s.appName}
                  </button>
                );
              })}
            </div>
          ) : null}

          {currentSession ? (
            <div className="flex flex-col gap-3 rounded-[16px] border border-[var(--sm-border-soft)] bg-[var(--sm-surface)] p-3">
              <div className="flex items-center gap-3">
                {!showCover ? null : currentSession.thumbnail ? (
                  <img
                    src={currentSession.thumbnail}
                    alt={currentSession.title || currentSession.appName}
                    className="size-14 shrink-0 rounded-xl border border-[var(--sm-border-soft)] object-cover"
                  />
                ) : (
                  <div className="flex size-14 shrink-0 items-center justify-center rounded-xl border border-[var(--sm-border-soft)] bg-[var(--sm-surface-strong)] text-[var(--sm-muted)]">
                    <svg
                      width="22"
                      height="22"
                      viewBox="0 0 24 24"
                      fill="none"
                      stroke="currentColor"
                      strokeWidth="1.7"
                    >
                      <circle cx="12" cy="12" r="9" />
                      <polygon points="10 8.5 16 12 10 15.5 10 8.5" fill="currentColor" stroke="none" />
                    </svg>
                  </div>
                )}
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[13px] font-semibold text-[var(--sm-ink)]">
                    {currentSession.title || "Без названия"}
                  </div>
                  {currentSession.artist ? (
                    <div className="mt-0.5 truncate text-[11.5px] text-[var(--sm-muted)]">
                      {currentSession.artist}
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
                    value={Math.min(
                      currentSession.endMs || duration,
                      Math.max(currentSession.startMs, displayPos),
                    )}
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
                    aria-label="Перемотка"
                    className="w-full disabled:cursor-default disabled:opacity-45"
                    style={
                      {
                        "--fill": `${seekPct}%`,
                        "--color-meter-fill": "var(--sm-accent)",
                        "--color-meter": "var(--sm-surface-strong)",
                      } as CSSProperties
                    }
                  />
                  <div className="flex items-center justify-between text-[10.5px] tabular-nums text-[var(--sm-muted)]">
                    <span>{formatMediaTime(displayPos)}</span>
                    <span>{formatMediaTime(duration)}</span>
                  </div>
                </div>
              ) : null}

              <div className="flex items-center justify-center gap-1.5">
                <button
                  type="button"
                  disabled={!currentSession.canPrev}
                  onClick={() => void runAction("prev")}
                  title="Предыдущий"
                  aria-label="Предыдущий"
                  className="inline-flex size-8 items-center justify-center rounded-lg border border-[var(--sm-border-soft)] bg-transparent text-[var(--sm-ink)] hover:bg-[var(--sm-hover)] disabled:cursor-not-allowed disabled:opacity-35"
                >
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
                    <path d="M6 6h2v12H6zm3.5 6 8.5 6V6z" />
                  </svg>
                </button>

                <button
                  type="button"
                  disabled={!currentSession.canSeek}
                  onClick={() => void runAction("seek_back_10")}
                  title="Назад 10 сек"
                  className="inline-flex h-8 items-center justify-center rounded-lg border border-[var(--sm-border-soft)] bg-transparent px-2 text-[10.5px] font-medium text-[var(--sm-muted)] hover:bg-[var(--sm-hover)] hover:text-[var(--sm-ink)] disabled:cursor-not-allowed disabled:opacity-35"
                >
                  −10с
                </button>

                <button
                  type="button"
                  disabled={!currentSession.canPlay && !currentSession.canPause}
                  onClick={() => void runAction("toggle")}
                  title={isPlaying ? "Пауза" : "Воспроизвести"}
                  aria-label={isPlaying ? "Пауза" : "Воспроизвести"}
                  className="inline-flex size-10 items-center justify-center rounded-full bg-[var(--sm-accent)] text-white shadow transition-transform hover:scale-[1.04] active:scale-[0.97] disabled:cursor-not-allowed disabled:opacity-40"
                >
                  {isPlaying ? (
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
                      <path d="M6 5h4v14H6zm8 0h4v14h-4z" />
                    </svg>
                  ) : (
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
                      <path d="M8 5v14l11-7z" />
                    </svg>
                  )}
                </button>

                <button
                  type="button"
                  disabled={!currentSession.canSeek}
                  onClick={() => void runAction("seek_fwd_10")}
                  title="Вперёд 10 сек"
                  className="inline-flex h-8 items-center justify-center rounded-lg border border-[var(--sm-border-soft)] bg-transparent px-2 text-[10.5px] font-medium text-[var(--sm-muted)] hover:bg-[var(--sm-hover)] hover:text-[var(--sm-ink)] disabled:cursor-not-allowed disabled:opacity-35"
                >
                  +10с
                </button>

                <button
                  type="button"
                  disabled={!currentSession.canNext}
                  onClick={() => void runAction("next")}
                  title="Следующий"
                  aria-label="Следующий"
                  className="inline-flex size-8 items-center justify-center rounded-lg border border-[var(--sm-border-soft)] bg-transparent text-[var(--sm-ink)] hover:bg-[var(--sm-hover)] disabled:cursor-not-allowed disabled:opacity-35"
                >
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
                    <path d="M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z" />
                  </svg>
                </button>
              </div>
            </div>
          ) : (
            <div className="flex flex-col gap-3 rounded-[16px] border border-[var(--sm-border-soft)] bg-[var(--sm-surface)] p-3 text-center">
              <div className="flex flex-col gap-1">
                <span className="text-[12.5px] font-medium text-[var(--sm-ink)]">
                  Плеер не передаёт трек (SMTC)
                </span>
                <small className="text-[10.5px] leading-snug text-[var(--sm-muted)]">
                  Для браузера включите #hardware-media-key-handling. Кнопки ниже работают через медиа-клавиши.
                </small>
              </div>
              <div className="flex items-center justify-center gap-1.5">
                <button
                  type="button"
                  onClick={() => void runAction("prev", "global")}
                  title="Предыдущий"
                  aria-label="Предыдущий"
                  className="inline-flex size-8 items-center justify-center rounded-lg border border-[var(--sm-border-soft)] bg-transparent text-[var(--sm-ink)] hover:bg-[var(--sm-hover)]"
                >
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
                    <path d="M6 6h2v12H6zm3.5 6 8.5 6V6z" />
                  </svg>
                </button>
                <button
                  type="button"
                  onClick={() => void runAction("toggle", "global")}
                  title="Пауза / Воспроизвести"
                  aria-label="Пауза / Воспроизвести"
                  className="inline-flex size-10 items-center justify-center rounded-full bg-[var(--sm-accent)] text-white shadow transition-transform hover:scale-[1.04] active:scale-[0.97]"
                >
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
                    <path d="M6 5h4v14H6zm8 0h4v14h-4z" />
                  </svg>
                </button>
                <button
                  type="button"
                  onClick={() => void runAction("next", "global")}
                  title="Следующий"
                  aria-label="Следующий"
                  className="inline-flex size-8 items-center justify-center rounded-lg border border-[var(--sm-border-soft)] bg-transparent text-[var(--sm-ink)] hover:bg-[var(--sm-hover)]"
                >
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
                    <path d="M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z" />
                  </svg>
                </button>
              </div>
            </div>
          )}
        </div>

        <div className="flex flex-col gap-2 rounded-[14px] border border-[var(--sm-border-soft)] bg-[var(--sm-surface)] p-3">
          <div className="text-[10.5px] font-medium text-[var(--sm-muted)]">Громкость</div>

          {hasAppVolume ? (
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() =>
                  void setMuted(currentSession.audioSessionId!, !currentSession.appMuted)
                }
                title={currentSession.appMuted ? "Включить звук приложения" : "Выключить звук приложения"}
                className="inline-flex h-6 w-16 shrink-0 items-center gap-1 rounded-md border border-[var(--sm-border-soft)] bg-transparent px-1.5 text-[10.5px] text-[var(--sm-ink)] hover:bg-[var(--sm-hover)]"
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
                    "--color-meter-fill": "var(--sm-accent, #60cdff)",
                    "--color-meter": "var(--sm-surface-strong, rgba(255, 255, 255, 0.16))",
                  } as CSSProperties
                }
              />
              <span className="w-7 text-right text-[10.5px] tabular-nums text-[var(--sm-muted)]">
                {currentSession.appVolume ?? 100}%
              </span>
            </div>
          ) : (
            (snapshot?.audioSessions ?? []).slice(0, 3).map((app) => (
              <div key={app.id} className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => void setMuted(app.id, !app.muted)}
                  title={app.muted ? "Включить звук приложения" : "Выключить звук приложения"}
                  className="inline-flex h-6 w-20 shrink-0 items-center gap-1 rounded-md border border-[var(--sm-border-soft)] bg-transparent px-1.5 text-[10.5px] text-[var(--sm-ink)] hover:bg-[var(--sm-hover)]"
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
                  style={
                    {
                      "--fill": `${app.muted ? 0 : app.volume}%`,
                      "--color-meter-fill": "var(--sm-accent)",
                      "--color-meter": "var(--sm-surface-strong)",
                    } as CSSProperties
                  }
                />
                <span className="w-7 text-right text-[10.5px] tabular-nums text-[var(--sm-muted)]">
                  {app.volume}%
                </span>
              </div>
            ))
          )}

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void setMuted("master", !masterMuted)}
              title={masterMuted ? "Включить звук" : "Выключить звук"}
              className="inline-flex h-6 w-16 shrink-0 items-center gap-1 rounded-md border border-[var(--sm-border-soft)] bg-transparent px-1.5 text-[10.5px] text-[var(--sm-ink)] hover:bg-[var(--sm-hover)]"
            >
              <span>{masterMuted ? "🔇" : "🔊"}</span>
              <span>ПК</span>
            </button>
            <input
              type="range"
              min={0}
              max={100}
              value={masterVolume}
              onChange={(e) => void setVolume("master", Number(e.target.value))}
              aria-label="Громкость ПК"
              className="flex-1"
              style={
                {
                  "--fill": `${masterMuted ? 0 : masterVolume}%`,
                  "--color-meter-fill": "var(--sm-accent)",
                  "--color-meter": "var(--sm-surface-strong)",
                } as CSSProperties
              }
            />
            <span className="w-7 text-right text-[10.5px] tabular-nums text-[var(--sm-muted)]">
              {masterVolume}%
            </span>
          </div>
        </div>
      </div>
    </aside>
  );
}
