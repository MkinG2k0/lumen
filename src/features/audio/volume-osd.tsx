import { useCallback, useEffect, useRef, useState, type PointerEvent, type WheelEvent } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import { isString } from "@shared/lib/guards";
import { applyTheme, restoreThemeOnStartup } from "@shared/lib/theme";
import { isUiTheme } from "@shared/model/types";

type VolumeOsdPayload = {
  id: number;
  volume: number;
  muted: boolean;
  fresh: boolean;
  kind?: "volume" | "mic";
  label?: string;
};

const PREVIEW_STATE: VolumeOsdPayload = {
  id: 0,
  volume: 42,
  muted: false,
  fresh: false,
  kind: "volume",
  label: "",
};

export function VolumeOsdWindow() {
  const [state, setState] = useState<VolumeOsdPayload>(PREVIEW_STATE);
  const [animKey, setAnimKey] = useState(0);
  const [dragging, setDragging] = useState(false);
  const draggingRef = useRef(false);
  const trackRef = useRef<HTMLDivElement | null>(null);
  const lastSentRef = useRef<number>(-1);
  const kindRef = useRef<"volume" | "mic">("volume");
  kindRef.current = state.kind === "mic" ? "mic" : "volume";

  useEffect(() => {
    const onStorage = () => restoreThemeOnStartup();
    window.addEventListener("storage", onStorage);
    if (!desktop()) {
      return () => window.removeEventListener("storage", onStorage);
    }

    const unlistenOsd = listen<Partial<VolumeOsdPayload>>("volume-osd-show", (event) => {
      const p = event.payload;
      if (!p) return;
      const next: VolumeOsdPayload = {
        id: typeof p.id === "number" ? p.id : Date.now(),
        volume: typeof p.volume === "number" ? Math.max(0, Math.min(100, Math.round(p.volume))) : 0,
        muted: p.muted === true,
        fresh: p.fresh === true,
        kind: p.kind === "mic" ? "mic" : "volume",
        label: typeof p.label === "string" ? p.label : "",
      };
      if (!draggingRef.current) {
        setState(next);
      }
      if (next.fresh) {
        setAnimKey((k) => k + 1);
      }
    });

    const unlistenTheme = listen<string>("theme-changed", (event) => {
      if (isString(event.payload) && isUiTheme(event.payload)) {
        applyTheme(event.payload);
      } else {
        restoreThemeOnStartup();
      }
    });

    return () => {
      window.removeEventListener("storage", onStorage);
      void unlistenOsd.then((stop) => stop());
      void unlistenTheme.then((stop) => stop());
    };
  }, []);

  const applyLevel = useCallback((raw: number) => {
    const clamped = Math.max(0, Math.min(100, Math.round(raw)));
    setState((prev) => ({ ...prev, volume: clamped, muted: false }));
    if (clamped !== lastSentRef.current) {
      lastSentRef.current = clamped;
      void api.volumeOsdSetLevel(clamped, kindRef.current).catch(() => undefined);
    }
  }, []);

  const levelFromClientX = useCallback((clientX: number): number | null => {
    const el = trackRef.current;
    if (!el) return null;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) return null;
    const ratio = (clientX - rect.left) / rect.width;
    return Math.max(0, Math.min(100, Math.round(ratio * 100)));
  }, []);

  const handleTrackPointerDown = useCallback(
    (event: PointerEvent<HTMLDivElement>) => {
      if (event.button !== 0) return;
      event.preventDefault();
      event.currentTarget.setPointerCapture(event.pointerId);
      draggingRef.current = true;
      setDragging(true);
      lastSentRef.current = -1;
      void api.volumeOsdHover(true).catch(() => undefined);
      const next = levelFromClientX(event.clientX);
      if (next != null) applyLevel(next);
    },
    [applyLevel, levelFromClientX],
  );

  const handleTrackPointerMove = useCallback(
    (event: PointerEvent<HTMLDivElement>) => {
      if (!draggingRef.current) return;
      const next = levelFromClientX(event.clientX);
      if (next != null) applyLevel(next);
    },
    [applyLevel, levelFromClientX],
  );

  const handleTrackPointerUp = useCallback((event: PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return;
    draggingRef.current = false;
    setDragging(false);
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
  }, []);

  const handleToggleMute = useCallback(() => {
    setState((prev) => ({ ...prev, muted: !prev.muted }));
    void api.volumeOsdToggleMute(kindRef.current).catch(() => undefined);
  }, []);

  const handleWheel = useCallback(
    (event: WheelEvent<HTMLDivElement>) => {
      event.preventDefault();
      const step = event.deltaY < 0 ? 2 : -2;
      lastSentRef.current = -1;
      applyLevel(state.volume + step);
    },
    [applyLevel, state.volume],
  );

  const isMic = state.kind === "mic";
  const silent = state.muted || state.volume === 0;
  const fill = state.muted ? 0 : state.volume;
  const ariaLabel = isMic
    ? state.muted
      ? "Микрофон выключен"
      : `Микрофон ${state.volume}%`
    : state.muted
      ? "Звук выключен"
      : `Громкость ${state.volume}%`;

  return (
    <div className="h-full w-full p-1.5">
      <div
        key={animKey}
        role="status"
        aria-live="polite"
        aria-label={ariaLabel}
        onMouseEnter={() => void api.volumeOsdHover(true).catch(() => undefined)}
        onMouseLeave={() => {
          if (!draggingRef.current) {
            void api.volumeOsdHover(false).catch(() => undefined);
          }
        }}
        onWheel={handleWheel}
        className={`relative flex h-full w-full select-none items-center gap-2.5 overflow-hidden rounded-[14px] border-2 bg-panel bg-[linear-gradient(180deg,var(--color-sheen),transparent_56%)] px-2.5 text-ink shadow-[0_6px_18px_rgba(0,0,0,0.38)] ${
          isMic && state.muted
            ? "border-[color-mix(in_srgb,var(--color-warn)_48%,var(--color-line))]"
            : "border-[color-mix(in_srgb,var(--color-signal)_36%,var(--color-line))]"
        } ${animKey > 0 ? "notice-enter-bottom" : ""}`}
      >
        <button
          type="button"
          onClick={handleToggleMute}
          title={isMic ? (state.muted ? "Включить микрофон" : "Выключить микрофон") : state.muted ? "Включить звук" : "Выключить звук"}
          aria-label={isMic ? (state.muted ? "Включить микрофон" : "Выключить микрофон") : state.muted ? "Включить звук" : "Выключить звук"}
          aria-pressed={state.muted}
          className={`flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-lg border-0 bg-transparent p-0 transition-colors duration-150 hover:bg-[var(--color-hover)] ${
            isMic && state.muted ? "text-warn" : silent ? "text-faint hover:text-ink" : "text-ink"
          }`}
        >
          {isMic ? <MicOsdGlyph muted={state.muted} /> : <VolumeGlyph volume={state.volume} muted={state.muted} />}
        </button>

        <div
          ref={trackRef}
          role="slider"
          tabIndex={-1}
          aria-label="Громкость"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={fill}
          onPointerDown={handleTrackPointerDown}
          onPointerMove={handleTrackPointerMove}
          onPointerUp={handleTrackPointerUp}
          onPointerCancel={handleTrackPointerUp}
          className="group relative flex h-7 min-w-0 flex-1 cursor-pointer items-center touch-none"
        >
          <div className="relative h-[5px] w-full overflow-hidden rounded-full bg-[color-mix(in_srgb,var(--color-ink)_13%,transparent)] transition-[height] duration-100 group-hover:h-[6px]">
            <div
              className={`h-full rounded-full ${
                dragging ? "" : "transition-[width,background-color] duration-75 ease-out"
              } ${silent ? "bg-faint/60" : "bg-signal"}`}
              style={{ width: `${fill}%` }}
            />
          </div>
          <span
            aria-hidden="true"
            className={`pointer-events-none absolute top-1/2 size-3 -translate-x-1/2 -translate-y-1/2 rounded-full border border-panel bg-ink shadow-[0_1px_4px_rgba(0,0,0,0.45)] transition-opacity duration-100 ${
              dragging ? "opacity-100 scale-110" : "opacity-0 group-hover:opacity-100"
            }`}
            style={{ left: `${fill}%` }}
          />
        </div>

        <span
          className={`min-w-[26px] shrink-0 pr-0.5 text-right font-mono text-[13px] font-[480] leading-none tabular-nums transition-colors duration-150 ${
            silent ? "text-faint" : "text-ink"
          }`}
        >
          {state.volume}
        </span>
      </div>
    </div>
  );
}

function VolumeGlyph({ volume, muted }: { volume: number; muted: boolean }) {
  if (muted || volume === 0) {
    return (
      <svg className="size-[17px]" viewBox="0 0 18 18" fill="none" aria-hidden="true">
        <path
          d="M3 6.75H5.8L9.5 3.75V14.25L5.8 11.25H3C2.59 11.25 2.25 10.91 2.25 10.5V7.5C2.25 7.09 2.59 6.75 3 6.75Z"
          stroke="currentColor"
          strokeWidth="1.4"
          strokeLinejoin="round"
        />
        <path
          d="M12.25 6.75L15.75 11.25M15.75 6.75L12.25 11.25"
          stroke="currentColor"
          strokeWidth="1.45"
          strokeLinecap="round"
        />
      </svg>
    );
  }
  return (
    <svg className="size-[17px]" viewBox="0 0 18 18" fill="none" aria-hidden="true">
      <path
        d="M3 6.75H5.8L9.5 3.75V14.25L5.8 11.25H3C2.59 11.25 2.25 10.91 2.25 10.5V7.5C2.25 7.09 2.59 6.75 3 6.75Z"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
      <path
        d="M12.2 6.6C13 7.25 13.45 8.08 13.45 9C13.45 9.92 13 10.75 12.2 11.4"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinecap="round"
      />
      {volume >= 50 ? (
        <path
          d="M14.1 4.8C15.35 5.85 16 7.3 16 9C16 10.7 15.35 12.15 14.1 13.2"
          stroke="currentColor"
          strokeWidth="1.4"
          strokeLinecap="round"
        />
      ) : null}
    </svg>
  );
}

function MicOsdGlyph({ muted }: { muted: boolean }) {
  return (
    <svg className="size-[17px]" viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="6.75" y="2.25" width="4.5" height="8.25" rx="2.25" />
      <path d="M3.75 8.25a5.25 5.25 0 0 0 10.5 0" />
      <path d="M9 13.5v2.25" />
      <path d="M6.5 15.75h5" />
      {muted ? <path d="M3 3l12 12" strokeWidth="1.5" /> : null}
    </svg>
  );
}
