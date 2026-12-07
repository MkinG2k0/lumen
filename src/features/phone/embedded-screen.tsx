import { useEffect, useRef, useState } from "react";

import { api } from "@shared/api";
import type { PhoneStreamMeta } from "@shared/model/types";
import { PhoneVideoPlayer } from "./h264-decoder";

const SPECIAL_KEYCODES: Record<string, number> = {
  Backspace: 67,
  Enter: 66,
  Escape: 4,
  Tab: 61,
  Delete: 112,
  ArrowUp: 19,
  ArrowDown: 20,
  ArrowLeft: 21,
  ArrowRight: 22,
  Home: 122,
  End: 123,
};

const ACTION_DOWN = 0;
const ACTION_UP = 1;
const ACTION_MOVE = 2;
const POINTER_ID_MOUSE = -1;
const BUTTON_PRIMARY = 1;

type Props = {
  meta: PhoneStreamMeta;
  initialScreenOff: boolean;
  registerPacketHandler: (handler: ((raw: ArrayBuffer) => void) | null) => void;
  onStop: () => void;
  onPopOut?: () => void;
  onError: (message: string) => void;
};

export function PhoneEmbeddedScreen({
  meta,
  initialScreenOff,
  registerPacketHandler,
  onStop,
  onPopOut,
  onError,
}: Props) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const frameRef = useRef<HTMLDivElement | null>(null);
  const pressedRef = useRef(false);

  const [size, setSize] = useState({ width: meta.width, height: meta.height });
  const [expanded, setExpanded] = useState(false);
  const [screenOff, setScreenOff] = useState(initialScreenOff);
  const [hasFrame, setHasFrame] = useState(false);

  useEffect(() => {
    setSize({ width: meta.width, height: meta.height });
    setHasFrame(false);
  }, [meta.width, meta.height, meta.serial]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const player = new PhoneVideoPlayer(canvas, {
      onResize: (w, h) => {
        setSize({ width: w, height: h });
        setHasFrame(true);
      },
      onError,
    });
    registerPacketHandler((raw) => {
      setHasFrame(true);
      player.pushPacket(raw);
    });
    return () => {
      registerPacketHandler(null);
      player.close();
    };
  }, [onError, registerPacketHandler]);

  const mapPoint = (clientX: number, clientY: number) => {
    const canvas = canvasRef.current;
    if (!canvas || size.width <= 0 || size.height <= 0) return null;
    const rect = canvas.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return null;
    const x = Math.max(
      0,
      Math.min(size.width - 1, Math.round(((clientX - rect.left) / rect.width) * size.width)),
    );
    const y = Math.max(
      0,
      Math.min(size.height - 1, Math.round(((clientY - rect.top) / rect.height) * size.height)),
    );
    return { x, y };
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    frameRef.current?.focus();
    if (e.button === 2) {
      e.preventDefault();
      void api.phoneInputAction("back");
      return;
    }
    if (e.button !== 0) return;
    const pt = mapPoint(e.clientX, e.clientY);
    if (!pt) return;
    pressedRef.current = true;
    e.currentTarget.setPointerCapture(e.pointerId);
    void api.phoneInputTouch({
      action: ACTION_DOWN,
      pointerId: POINTER_ID_MOUSE,
      x: pt.x,
      y: pt.y,
      width: size.width,
      height: size.height,
      buttons: BUTTON_PRIMARY,
    });
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!pressedRef.current) return;
    const pt = mapPoint(e.clientX, e.clientY);
    if (!pt) return;
    void api.phoneInputTouch({
      action: ACTION_MOVE,
      pointerId: POINTER_ID_MOUSE,
      x: pt.x,
      y: pt.y,
      width: size.width,
      height: size.height,
      buttons: BUTTON_PRIMARY,
    });
  };

  const endPointer = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!pressedRef.current) return;
    pressedRef.current = false;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    const pt = mapPoint(e.clientX, e.clientY);
    if (!pt) return;
    void api.phoneInputTouch({
      action: ACTION_UP,
      pointerId: POINTER_ID_MOUSE,
      x: pt.x,
      y: pt.y,
      width: size.width,
      height: size.height,
      buttons: 0,
    });
  };

  const handleWheel = (e: React.WheelEvent<HTMLCanvasElement>) => {
    e.preventDefault();
    const pt = mapPoint(e.clientX, e.clientY);
    if (!pt) return;
    const vscroll =
      e.deltaY === 0 ? 0 : -Math.sign(e.deltaY) * Math.min(4, Math.max(1, Math.abs(e.deltaY) / 60));
    const hscroll =
      e.deltaX === 0 ? 0 : -Math.sign(e.deltaX) * Math.min(4, Math.max(1, Math.abs(e.deltaX) / 60));
    if (vscroll === 0 && hscroll === 0) return;
    void api.phoneInputScroll({
      x: pt.x,
      y: pt.y,
      width: size.width,
      height: size.height,
      hscroll,
      vscroll,
      buttons: 0,
    });
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "v") {
      e.preventDefault();
      void navigator.clipboard.readText().then((clip) => {
        if (clip) void api.phoneInputText(clip);
      });
      return;
    }

    const mapped = SPECIAL_KEYCODES[e.key];
    if (mapped !== undefined) {
      e.preventDefault();
      void api
        .phoneInputKey({ action: ACTION_DOWN, keycode: mapped, repeat: 0, metastate: 0 })
        .then(() =>
          api.phoneInputKey({ action: ACTION_UP, keycode: mapped, repeat: 0, metastate: 0 }),
        );
      return;
    }

    if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      void api.phoneInputText(e.key);
    }
  };

  const togglePhysicalScreen = () => {
    const nextOff = !screenOff;
    setScreenOff(nextOff);
    void api.phoneInputAction(nextOff ? "screen_off" : "screen_on");
  };

  return (
    <div
      ref={frameRef}
      tabIndex={0}
      onKeyDown={handleKeyDown}
      className="mt-2.5 flex flex-col gap-2 rounded-xl border border-line bg-panel p-2 outline-none focus:border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))]"
    >
      {/* Шапка встроенного экрана */}
      <div className="flex items-center justify-between gap-2 px-1">
        <div className="flex min-w-0 items-center gap-2">
          <span className="size-2 shrink-0 rounded-full bg-[#3c9a62]" aria-hidden="true" />
          <span className="truncate text-[12px] font-[520] text-ink">{meta.deviceName}</span>
          <span className="font-mono text-[10px] text-faint tabular-nums">
            {size.width}×{size.height}
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {onPopOut ? (
            <button
              type="button"
              onClick={onPopOut}
              title="Открыть в отдельном окне scrcpy"
              className="rounded-lg border border-line bg-surface px-2 py-0.5 text-[10.5px] text-muted transition-colors hover:text-ink"
            >
              В окне
            </button>
          ) : null}
          <button
            type="button"
            onClick={() => setExpanded((v) => !v)}
            className="rounded-lg border border-line bg-surface px-2 py-0.5 text-[10.5px] text-muted transition-colors hover:text-ink"
          >
            {expanded ? "Компактно" : "Крупнее"}
          </button>
          <button
            type="button"
            onClick={onStop}
            className="rounded-lg border border-[color-mix(in_srgb,var(--color-warn)_40%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-warn)_14%,var(--color-surface))] px-2 py-0.5 text-[10.5px] font-[500] text-warn-soft hover:bg-[color-mix(in_srgb,var(--color-warn)_22%,var(--color-surface))]"
          >
            Закрыть
          </button>
        </div>
      </div>

      {/* Экран телефона (Canvas) */}
      <div className="relative flex justify-center overflow-hidden rounded-[18px] border border-line bg-black p-1.5">
        <canvas
          ref={canvasRef}
          width={size.width}
          height={size.height}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={endPointer}
          onPointerCancel={endPointer}
          onWheel={handleWheel}
          onContextMenu={(e) => e.preventDefault()}
          style={{ aspectRatio: `${size.width} / ${size.height}` }}
          className={`block w-auto max-w-full cursor-pointer touch-none select-none rounded-[12px] ${
            expanded ? "max-h-[680px]" : "max-h-[460px]"
          }`}
        />
        {!hasFrame ? (
          <div className="pointer-events-none absolute inset-0 flex items-center justify-center bg-black/55 text-[11.5px] text-white/80">
            Ожидание первого кадра…
          </div>
        ) : null}
      </div>

      {/* Панель управления телефоном */}
      <div className="grid grid-cols-4 gap-1">
        <button
          type="button"
          onClick={() => void api.phoneInputAction("back_key")}
          className="rounded-lg border border-line bg-surface px-2 py-1 text-[11px] text-ink transition-colors hover:bg-[var(--color-hover)]"
        >
          Назад
        </button>
        <button
          type="button"
          onClick={() => void api.phoneInputAction("home")}
          className="rounded-lg border border-line bg-surface px-2 py-1 text-[11px] text-ink transition-colors hover:bg-[var(--color-hover)]"
        >
          Домой
        </button>
        <button
          type="button"
          onClick={() => void api.phoneInputAction("recents")}
          className="rounded-lg border border-line bg-surface px-2 py-1 text-[11px] text-ink transition-colors hover:bg-[var(--color-hover)]"
        >
          Недавние
        </button>
        <button
          type="button"
          aria-pressed={screenOff}
          onClick={togglePhysicalScreen}
          className={
            screenOff
              ? "rounded-lg border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-surface))] px-2 py-1 text-[11px] font-[500] text-signal"
              : "rounded-lg border border-line bg-surface px-2 py-1 text-[11px] text-muted transition-colors hover:text-ink"
          }
        >
          {screenOff ? "Экран выкл" : "Гасить"}
        </button>

        <button
          type="button"
          onClick={() => void api.phoneInputAction("vol_down")}
          className="rounded-lg border border-line bg-surface px-2 py-1 text-[11px] text-muted transition-colors hover:text-ink"
        >
          Громк. −
        </button>
        <button
          type="button"
          onClick={() => void api.phoneInputAction("vol_up")}
          className="rounded-lg border border-line bg-surface px-2 py-1 text-[11px] text-muted transition-colors hover:text-ink"
        >
          Громк. +
        </button>
        <button
          type="button"
          onClick={() => void api.phoneInputAction("rotate")}
          className="rounded-lg border border-line bg-surface px-2 py-1 text-[11px] text-muted transition-colors hover:text-ink"
        >
          Повернуть
        </button>
        <button
          type="button"
          onClick={() => void api.phoneInputAction("power")}
          className="rounded-lg border border-line bg-surface px-2 py-1 text-[11px] text-muted transition-colors hover:text-ink"
        >
          Питание
        </button>
      </div>

      <p className="m-0 px-0.5 text-[10.5px] text-faint">
        Клик и свайпы работают мышкой, колесо — прокрутка, ПКМ — «Назад», клавиатура и Ctrl+V — ввод
        текста.
      </p>
    </div>
  );
}
