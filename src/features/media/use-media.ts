import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import type { MediaAction, MediaSessionInfo, MediaSnapshot } from "@shared/model/types";

export function formatMediaTime(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return "0:00";
  const totalSec = Math.floor(ms / 1000);
  const hours = Math.floor(totalSec / 3600);
  const mins = Math.floor((totalSec % 3600) / 60);
  const secs = totalSec % 60;
  if (hours > 0) {
    return `${hours}:${mins.toString().padStart(2, "0")}:${secs.toString().padStart(2, "0")}`;
  }
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

export function useMedia(active = true) {
  const live = desktop();
  const [snapshot, setSnapshot] = useState<MediaSnapshot | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [nowMs, setNowMs] = useState(() => Date.now());
  const draggingSeekRef = useRef(false);

  const refresh = useCallback(async () => {
    try {
      const next = await api.mediaSnapshot();
      setSnapshot(next);
      setError("");
      setNowMs(Date.now());
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось получить статус медиа");
    }
  }, []);

  useEffect(() => {
    if (!active) return;
    let stop = false;
    void refresh();
    const timer = window.setInterval(() => {
      if (!stop) void refresh();
    }, 2000);
    const sub = live
      ? listen("media-changed", () => {
          if (!stop) void refresh();
        })
      : null;
    return () => {
      stop = true;
      window.clearInterval(timer);
      if (sub) void sub.then((drop) => drop());
    };
  }, [active, live, refresh]);

  const sessions = snapshot?.sessions ?? [];
  const currentSession: MediaSessionInfo | null =
    sessions.find((s) => s.id === selectedId) ??
    sessions.find((s) => s.id === snapshot?.activeId) ??
    sessions[0] ??
    null;

  const isPlaying = currentSession?.status === "playing";

  useEffect(() => {
    if (!active || !isPlaying) return;
    const tick = window.setInterval(() => {
      if (!draggingSeekRef.current) {
        setNowMs(Date.now());
      }
    }, 350);
    return () => window.clearInterval(tick);
  }, [active, isPlaying]);

  const livePositionMs = (() => {
    if (!currentSession) return 0;
    const base = currentSession.positionMs;
    if (currentSession.status !== "playing" || !snapshot?.updatedAtMs) {
      return base;
    }
    const elapsed = Math.max(0, nowMs - snapshot.updatedAtMs);
    const estimated = base + elapsed;
    if (currentSession.durationMs > 0) {
      return Math.min(currentSession.endMs || currentSession.durationMs, estimated);
    }
    return estimated;
  })();

  const runAction = useCallback(
    async (action: MediaAction, sessionId?: string) => {
      const targetId = sessionId ?? currentSession?.id;
      if (!targetId) return;
      try {
        const next = await api.mediaAction(targetId, action);
        setSnapshot(next);
        setNowMs(Date.now());
        setError("");
      } catch (err) {
        setError(err instanceof Error ? err.message : "Не удалось выполнить команду");
      }
    },
    [currentSession?.id],
  );

  const seekTo = useCallback(
    async (positionMs: number, sessionId?: string) => {
      const targetId = sessionId ?? currentSession?.id;
      if (!targetId) return;
      setSnapshot((cur) => {
        if (!cur) return cur;
        return {
          ...cur,
          updatedAtMs: Date.now(),
          sessions: cur.sessions.map((s) =>
            s.id === targetId ? { ...s, positionMs } : s,
          ),
        };
      });
      try {
        const next = await api.mediaSeek(targetId, Math.round(positionMs));
        setSnapshot(next);
        setNowMs(Date.now());
        setError("");
      } catch (err) {
        setError(err instanceof Error ? err.message : "Не удалось перемотать");
      }
    },
    [currentSession?.id],
  );

  const setVolume = useCallback(async (target: string, level: number) => {
    const clamped = Math.max(0, Math.min(100, Math.round(level)));
    setSnapshot((cur) => {
      if (!cur) return cur;
      if (target === "master") {
        return { ...cur, masterVolume: clamped };
      }
      return {
        ...cur,
        audioSessions: cur.audioSessions.map((a) =>
          a.id === target ? { ...a, volume: clamped } : a,
        ),
        sessions: cur.sessions.map((s) =>
          s.audioSessionId === target ? { ...s, appVolume: clamped } : s,
        ),
      };
    });
    try {
      await api.mediaSetVolume(target, clamped);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось изменить громкость");
    }
  }, []);

  const setMuted = useCallback(async (target: string, muted: boolean) => {
    setSnapshot((cur) => {
      if (!cur) return cur;
      if (target === "master") {
        return { ...cur, masterMuted: muted };
      }
      return {
        ...cur,
        audioSessions: cur.audioSessions.map((a) =>
          a.id === target ? { ...a, muted } : a,
        ),
        sessions: cur.sessions.map((s) =>
          s.audioSessionId === target ? { ...s, appMuted: muted } : s,
        ),
      };
    });
    try {
      await api.mediaSetMuted(target, muted);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Не удалось изменить звук");
    }
  }, []);

  return {
    snapshot,
    sessions,
    currentSession,
    selectedId,
    setSelectedId,
    livePositionMs,
    draggingSeekRef,
    error,
    refresh,
    runAction,
    seekTo,
    setVolume,
    setMuted,
  };
}
