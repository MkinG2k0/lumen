import { useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";

import { api } from "@shared/api";
import { notify } from "@shared/notifications";
import type { Clip, ClipboardLayout } from "@shared/model/types";
import { HideIcon, ReloadButton, TrashIcon } from "@shared/ui";
import { ClipCard } from "./clip-card";

const CLIP_DEFAULT_W = 360;
const CLIP_DEFAULT_H = 480;
const CLIP_EXPANDED_W = 560;
const CLIP_EXPANDED_H = 640;
const CLIP_MIN_W = 320;
const CLIP_MIN_H = 360;
const CLIP_MAX_W = 960;
const CLIP_MAX_H = 900;

function clampClipboardDim(value: number, min: number, max: number) {
  return Math.round(Math.max(min, Math.min(max, value)));
}

type Props = {
  clips: Clip[];
  layout?: ClipboardLayout;
  popup?: boolean;
  showSaveButton?: boolean;
  pendingSaveDir?: string | null;
  onCopy: (id: string) => void;
  onPin: (id: string) => void;
  onRemove: (id: string) => void;
  onSave?: (id: string) => void;
  onConfirmRememberDir?: () => void;
  onDismissRememberDir?: () => void;
  onClear: () => void;
  onHide?: () => void;
  onToast?: (text: string) => void;
};

export function ClipboardView({
  clips,
  layout = "grid",
  popup = false,
  showSaveButton = true,
  pendingSaveDir = null,
  onCopy,
  onPin,
  onRemove,
  onSave,
  onConfirmRememberDir,
  onDismissRememberDir,
  onClear,
  onHide,
  onToast = (text) => notify.info(text, undefined, { source: "Буфер" }),
}: Props) {
  const [query, setQuery] = useState("");
  const [openId, setOpenId] = useState<string | null>(null);
  const [expanded, setExpanded] = useState(
    () => typeof window !== "undefined" && (window.innerWidth >= 460 || window.innerHeight >= 560),
  );
  const dragRef = useRef<{
    pointerId: number;
    startX: number;
    startY: number;
    startW: number;
    startH: number;
    lastW: number;
    lastH: number;
    raf: number | null;
  } | null>(null);

  useEffect(() => {
    if (!popup) return;
    const onResize = () => {
      setExpanded(window.innerWidth >= 460 || window.innerHeight >= 560);
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [popup]);

  const togglePopupSize = () => {
    const targetW = expanded ? CLIP_DEFAULT_W : CLIP_EXPANDED_W;
    const targetH = expanded ? CLIP_DEFAULT_H : CLIP_EXPANDED_H;
    void api.setClipboardSize(targetW, targetH);
  };

  const onResizePointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    const target = event.currentTarget;
    target.setPointerCapture(event.pointerId);
    dragRef.current = {
      pointerId: event.pointerId,
      startX: event.screenX,
      startY: event.screenY,
      startW: window.innerWidth,
      startH: window.innerHeight,
      lastW: window.innerWidth,
      lastH: window.innerHeight,
      raf: null,
    };
  };

  const onResizePointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    const nextW = clampClipboardDim(drag.startW + (event.screenX - drag.startX), CLIP_MIN_W, CLIP_MAX_W);
    const nextH = clampClipboardDim(drag.startH + (event.screenY - drag.startY), CLIP_MIN_H, CLIP_MAX_H);
    if (nextW === drag.lastW && nextH === drag.lastH) return;
    drag.lastW = nextW;
    drag.lastH = nextH;
    if (drag.raf !== null) return;
    drag.raf = window.requestAnimationFrame(() => {
      const current = dragRef.current;
      if (!current) return;
      current.raf = null;
      void api.resizeClipboardWindow(current.lastW, current.lastH);
    });
  };

  const finishResizeDrag = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    if (drag.raf !== null) window.cancelAnimationFrame(drag.raf);
    dragRef.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    void api.setClipboardSize(drag.lastW, drag.lastH);
  };

  useEffect(() => {
    if (!pendingSaveDir || !onDismissRememberDir) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onDismissRememberDir();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pendingSaveDir, onDismissRememberDir]);
  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return clips;
    return clips.filter((clip) => {
      if (clip.kind === "image") return "изображение снимок".includes(q) || q.length < 2;
      return (clip.text ?? "").toLowerCase().includes(q);
    });
  }, [clips, query]);

  const clearDisabled = clips.length === 0 || clips.every((clip) => clip.pinned);
  const searchInputClass =
    "w-full rounded-xl border border-line bg-surface px-2.5 py-1.5 text-[12px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

  return (
    <div
      className={
        popup
          ? "relative flex h-full min-h-0 flex-col overflow-hidden rounded-xl border-0 bg-panel"
          : "flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1"
      }
    >
      {popup ? (
        <header className="flex items-center gap-1.5 px-3 pt-2.5 pb-1.5">
          <span className="truncate text-[13px] font-medium tracking-tight text-ink">
            Буфер обмена
          </span>
          <button
            type="button"
            className="inline-flex shrink-0 items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-2.5 py-[6px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
            onClick={onClear}
            disabled={clearDisabled}
          >
            Очистить все
          </button>
          <button
            type="button"
            className="ml-auto inline-flex size-[26px] shrink-0 items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted outline-none focus-visible:outline-none hover:bg-[var(--color-hover)] hover:text-ink"
            title={expanded ? "Компактный размер" : "Увеличить окно"}
            aria-label={expanded ? "Компактный размер" : "Увеличить окно"}
            aria-pressed={expanded}
            onClick={togglePopupSize}
          >
            <svg
              width="14"
              height="14"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.8"
              strokeLinecap="round"
              strokeLinejoin="round"
              aria-hidden="true"
            >
              {expanded ? (
                <>
                  <path d="M4 14h6v6" />
                  <path d="M20 10h-6V4" />
                  <path d="m14 10 7-7" />
                  <path d="m3 21 7-7" />
                </>
              ) : (
                <>
                  <path d="M15 3h6v6" />
                  <path d="M9 21H3v-6" />
                  <path d="m21 3-7 7" />
                  <path d="m3 21 7-7" />
                </>
              )}
            </svg>
          </button>
          <ReloadButton />
          {onHide && (
            <button
              className="inline-flex size-[26px] shrink-0 items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted outline-none focus-visible:outline-none hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
              title="Скрыть"
              aria-label="Скрыть"
              onClick={onHide}
            >
              <HideIcon />
            </button>
          )}
        </header>
      ) : (
        <div className="flex items-center gap-3">
          <input
            className={searchInputClass}
            aria-label="Поиск по буферу"
            placeholder="Поиск по буферу"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
          <button
            className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted outline-none focus-visible:outline-none hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink shrink-0"
            title="Очистить"
            aria-label="Очистить"
            onClick={onClear}
            disabled={clearDisabled}
          >
            <TrashIcon />
          </button>
        </div>
      )}
      {popup && (
        <div className="px-3 pb-1.5">
          <input
            className={searchInputClass}
            aria-label="Поиск по буферу"
            placeholder="Поиск"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
        </div>
      )}
      {visible.length === 0 && (
        <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">
          {clips.length === 0
            ? "Скопируйте текст или картинку. История появится здесь."
            : "В истории нет такой записи."}
        </p>
      )}
      <div
        className={
          popup
            ? layout === "grid"
              ? "grid min-h-0 flex-1 auto-rows-max grid-cols-[repeat(auto-fill,minmax(160px,1fr))] content-start gap-2 overflow-auto px-2.5 pt-0.5 pb-3"
              : "flex min-h-0 flex-1 flex-col gap-2 overflow-auto px-2.5 pt-0.5 pb-3"
            : layout === "grid"
              ? "grid auto-rows-max grid-cols-[repeat(auto-fill,minmax(180px,1fr))] content-start gap-2"
              : "flex flex-col gap-2"
        }
      >
        {visible.map((clip) => (
          <ClipCard
            key={clip.id}
            clip={clip}
            layout={layout}
            open={openId === clip.id}
            onPaste={() => onCopy(clip.id)}
            onToggle={() => setOpenId((value) => (value === clip.id ? null : clip.id))}
            onPin={() => onPin(clip.id)}
            onRemove={() => onRemove(clip.id)}
            onSave={onSave ? () => onSave(clip.id) : undefined}
            showSave={showSaveButton}
            onToast={onToast}
            popup={popup}
          />
        ))}
      </div>
      {pendingSaveDir && (
        <div
          className="fixed inset-0 z-40 flex items-center justify-center p-[18px]"
          role="presentation"
        >
          <button
            type="button"
            className="modal-backdrop-enter absolute inset-0 cursor-default border-0 bg-void/70 backdrop-blur-[2px]"
            aria-label="Закрыть"
            onClick={onDismissRememberDir}
          />
          <div
            className="modal-enter relative z-[1] flex w-full max-w-[360px] flex-col overflow-hidden rounded-2xl border-2 border-line bg-panel shadow-[0_18px_48px_rgba(0,0,0,0.45)]"
            role="dialog"
            aria-modal="true"
            aria-label="Запомнить путь?"
          >
            <div className="flex items-center justify-between gap-2 border-b border-line px-3.5 pt-3 pb-2.5">
              <span className="text-[13px] font-medium text-ink">Запомнить путь?</span>
              <button
                type="button"
                className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                title="Закрыть"
                aria-label="Закрыть"
                onClick={onDismissRememberDir}
              >
                ×
              </button>
            </div>
            <div className="flex flex-col gap-2.5 p-3.5">
              <p className="m-0 text-[12px] leading-relaxed text-faint">
                Сохранять следующие записи в эту папку без выбора пути? Изменить или сбросить можно в
                настройках буфера.
              </p>
              <div className="rounded-xl border border-line bg-surface px-2.5 py-2 font-mono text-[11px] break-all text-muted">
                {pendingSaveDir}
              </div>
              <div className="mt-1 flex items-center justify-end gap-2">
                <button
                  type="button"
                  className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                  onClick={onDismissRememberDir}
                >
                  Нет
                </button>
                <button
                  type="button"
                  className="lumen-btn inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
                  onClick={onConfirmRememberDir}
                >
                  Запомнить
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
      {popup && (
        <div
          role="separator"
          aria-orientation="horizontal"
          title="Потяните, чтобы изменить размер (двойной клик — сбросить)"
          className="absolute right-0.5 bottom-0.5 z-20 flex size-4 cursor-nwse-resize touch-none items-end justify-end p-0.5 text-faint/60 transition-colors hover:text-ink"
          onPointerDown={onResizePointerDown}
          onPointerMove={onResizePointerMove}
          onPointerUp={finishResizeDrag}
          onPointerCancel={finishResizeDrag}
          onDoubleClick={() => void api.setClipboardSize(CLIP_DEFAULT_W, CLIP_DEFAULT_H)}
        >
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
            <path d="M9 3 3 9M9 6.5 6.5 9" stroke="currentColor" strokeWidth="1.25" strokeLinecap="round" />
          </svg>
        </div>
      )}
    </div>
  );
}
