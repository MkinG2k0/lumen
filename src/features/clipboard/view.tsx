import { useMemo, useState } from "react";

import type { Clip, ClipboardLayout } from "@shared/model/types";
import { HideIcon, ReloadButton, TrashIcon } from "@shared/ui";
import { ClipCard } from "./clip-card";

type Props = {
  clips: Clip[];
  layout?: ClipboardLayout;
  popup?: boolean;
  showObsidian?: boolean;
  showAppendLast?: boolean;
  onCopy: (id: string) => void;
  onPin: (id: string) => void;
  onRemove: (id: string) => void;
  onSaveToObsidian?: (id: string) => Promise<void>;
  onAppendToLast?: (id: string) => Promise<void>;
  onClear: () => void;
  onHide?: () => void;
};

export function ClipboardView({
  clips,
  layout = "grid",
  popup = false,
  showObsidian = false,
  showAppendLast = false,
  onCopy,
  onPin,
  onRemove,
  onSaveToObsidian,
  onAppendToLast,
  onClear,
  onHide,
}: Props) {
  const [query, setQuery] = useState("");
  const [openId, setOpenId] = useState<string | null>(null);
  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return clips;
    return clips.filter((clip) => {
      if (clip.kind === "image") return "изображение снимок".includes(q) || q.length < 2;
      return (clip.text ?? "").toLowerCase().includes(q);
    });
  }, [clips, query]);

  const clearDisabled = clips.length === 0 || clips.every((clip) => clip.pinned);

  return (
    <div
      className={
        popup
          ? "relative flex h-full min-h-0 flex-col overflow-hidden rounded-xl border-0 bg-panel"
          : "flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1"
      }
    >
      {popup ? (
        <header className="flex items-center gap-2 px-3 pt-2.5 pb-1.5">
          <span className="text-[13px] font-medium tracking-tight text-ink">Буфер обмена</span>
          <button
            type="button"
            className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
            onClick={onClear}
            disabled={clearDisabled}
          >
            Очистить все
          </button>
          <ReloadButton className="ml-auto" />
          {onHide && (
            <button
              className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted outline-none focus-visible:outline-none hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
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
            className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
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
            className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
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
              ? "grid min-h-0 flex-1 grid-cols-2 content-start gap-2 overflow-auto px-2.5 pt-0.5 pb-3"
              : "flex min-h-0 flex-1 flex-col gap-2 overflow-auto px-2.5 pt-0.5 pb-3"
            : layout === "grid"
              ? "grid grid-cols-2 content-start gap-2"
              : "flex flex-col gap-2"
        }
      >
        {visible.map((clip) => (
          <ClipCard
            key={clip.id}
            clip={clip}
            layout={layout}
            open={openId === clip.id}
            showObsidian={showObsidian && Boolean(onSaveToObsidian)}
            showAppendLast={showAppendLast && Boolean(onAppendToLast)}
            onPaste={() => onCopy(clip.id)}
            onToggle={() => setOpenId((value) => (value === clip.id ? null : clip.id))}
            onPin={() => onPin(clip.id)}
            onSaveToObsidian={onSaveToObsidian ? () => onSaveToObsidian(clip.id) : undefined}
            onAppendToLast={onAppendToLast ? () => onAppendToLast(clip.id) : undefined}
            onRemove={() => onRemove(clip.id)}
            popup={popup}
          />
        ))}
      </div>
    </div>
  );
}
