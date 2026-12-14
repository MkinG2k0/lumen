import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { desktop } from "@shared/api";
import { useEscapeClose } from "@shared/lib/escape-stack";
import { notify } from "@shared/notifications";
import type { Clip, ClipboardLayout } from "@shared/model/types";
import { HideIcon, ReloadButton, TrashIcon } from "@shared/ui";
import { ClipCard } from "./clip-card";
import { stepClipIndex, type ClipNavCommand, type ClipNavDir } from "./nav";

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
  const [activeId, setActiveId] = useState<string | null>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const shouldScrollRef = useRef(false);

  useEscapeClose(Boolean(pendingSaveDir && onDismissRememberDir), () => {
    onDismissRememberDir?.();
  });
  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return clips;
    return clips.filter((clip) => {
      if (clip.kind === "image") return "изображение снимок".includes(q) || q.length < 2;
      return (clip.text ?? "").toLowerCase().includes(q);
    });
  }, [clips, query]);

  const effectiveActiveId = useMemo(() => {
    if (visible.length === 0) return null;
    if (activeId && visible.some((clip) => clip.id === activeId)) return activeId;
    return popup ? visible[0].id : null;
  }, [activeId, popup, visible]);

  const measureColumns = useCallback(() => {
    if (layout !== "grid") return 1;
    const node = listRef.current;
    if (!node) return 1;
    const template = window.getComputedStyle(node).gridTemplateColumns.trim();
    if (!template || template === "none") return 1;
    return Math.max(1, template.split(/\s+/).length);
  }, [layout]);

  const handleNav = useCallback(
    (cmd: ClipNavCommand) => {
      if (pendingSaveDir || visible.length === 0) return;
      if (cmd === "enter") {
        const targetId = effectiveActiveId ?? visible[0]?.id;
        if (targetId) onCopy(targetId);
        return;
      }
      const currentIdx = effectiveActiveId
        ? visible.findIndex((clip) => clip.id === effectiveActiveId)
        : -1;
      const nextIdx = stepClipIndex(currentIdx, visible.length, cmd as ClipNavDir, measureColumns());
      const nextClip = nextIdx >= 0 ? visible[nextIdx] : undefined;
      if (!nextClip) return;
      shouldScrollRef.current = true;
      setActiveId(nextClip.id);
    },
    [effectiveActiveId, measureColumns, onCopy, pendingSaveDir, visible],
  );

  const handleNavRef = useRef(handleNav);
  handleNavRef.current = handleNav;

  useEffect(() => {
    if (!shouldScrollRef.current || !effectiveActiveId) return;
    shouldScrollRef.current = false;
    const list = listRef.current;
    if (!list) return;
    const cards = list.querySelectorAll<HTMLElement>("[data-clip-id]");
    for (const card of cards) {
      if (card.dataset.clipId === effectiveActiveId) {
        card.scrollIntoView({ block: "nearest", inline: "nearest" });
        break;
      }
    }
  }, [effectiveActiveId]);

  useEffect(() => {
    if (!popup || !desktop()) return;
    let alive = true;
    const stops: Array<() => void> = [];
    const keep = (unlisten: () => void) => {
      if (!alive) unlisten();
      else stops.push(unlisten);
    };
    void listen<ClipNavCommand>("clipboard-nav", (event) => {
      handleNavRef.current(event.payload);
    }).then(keep);
    void listen("clipboard-open", () => {
      setActiveId(null);
      if (listRef.current) listRef.current.scrollTop = 0;
    }).then(keep);
    return () => {
      alive = false;
      stops.forEach((unlisten) => unlisten());
    };
  }, [popup]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || pendingSaveDir) return;
      if (event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return;

      const target = event.target as HTMLElement | null;
      const inInput =
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        Boolean(target?.isContentEditable);

      let cmd: ClipNavCommand | null = null;
      if (event.key === "ArrowDown") cmd = "down";
      else if (event.key === "ArrowUp") cmd = "up";
      else if (event.key === "ArrowLeft" && !inInput) cmd = "left";
      else if (event.key === "ArrowRight" && !inInput) cmd = "right";
      else if (event.key === "Enter") {
        if (target instanceof HTMLButtonElement) return;
        if (!inInput && !effectiveActiveId) return;
        cmd = "enter";
      }

      if (!cmd) return;
      event.preventDefault();
      handleNavRef.current(cmd);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [effectiveActiveId, pendingSaveDir]);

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
          <span className="ml-auto flex shrink-0 items-center gap-0.5">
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
          </span>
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
        ref={listRef}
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
            selected={effectiveActiveId === clip.id}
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
    </div>
  );
}
