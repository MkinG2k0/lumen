import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent } from "react";

import {
  AppendNoteIcon,
  CheckIcon,
  ExpandIcon,
  HideIcon,
  ObsidianIcon,
  PinIcon,
  TrashIcon,
} from "../../icons";
import { ago } from "../../lib/format";
import { ReloadButton } from "../../shared/reload";
import type { Clip, ClipboardLayout } from "../../types";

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
    <div className={popup ? "relative flex h-full min-h-0 flex-col overflow-hidden rounded-xl border-0 bg-panel" : "flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1"}>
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
            <button className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted outline-none focus-visible:outline-none hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink" title="Скрыть" aria-label="Скрыть" onClick={onHide}>
              <HideIcon />
            </button>
          )}
        </header>
      ) : (
        <>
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
        </>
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

type Feedback = "idle" | "busy" | "ok" | "err";

function feedbackClass(state: Feedback) {
  if (state === "ok") return " text-[#86efac] hover:text-[#86efac] animate-[icon-pop_420ms_ease]";
  if (state === "err") return " text-[#fca5a5] hover:text-[#fca5a5] animate-[icon-shake_420ms_ease]";
  return "";
}

function ClipCard({
  clip,
  layout,
  open,
  showObsidian,
  showAppendLast,
  onPaste,
  onToggle,
  onPin,
  onSaveToObsidian,
  onAppendToLast,
  onRemove,
  popup = false,
}: {
  clip: Clip;
  layout: ClipboardLayout;
  open: boolean;
  showObsidian: boolean;
  showAppendLast: boolean;
  onPaste: () => void;
  onToggle: () => void;
  onPin: () => void;
  onSaveToObsidian?: () => Promise<void>;
  onAppendToLast?: () => Promise<void>;
  onRemove: () => void;
  popup?: boolean;
}) {
  const textRef = useRef<HTMLParagraphElement>(null);
  const [overflows, setOverflows] = useState(false);
  const [newState, setNewState] = useState<Feedback>("idle");
  const [lastState, setLastState] = useState<Feedback>("idle");
  const showExpand = clip.kind !== "image" && (overflows || open);
  const hasPayload =
    clip.kind === "image" ? Boolean(clip.thumb) : Boolean(clip.text?.trim());
  const canObsidian = showObsidian && hasPayload && Boolean(onSaveToObsidian);
  const canAppend = showAppendLast && hasPayload && Boolean(onAppendToLast);

  useEffect(() => {
    const node = textRef.current;
    if (!node || clip.kind === "image") {
      setOverflows(false);
      return;
    }
    const measure = () => {
      if (open) return;
      setOverflows(node.scrollHeight > node.clientHeight + 1);
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(node);
    return () => ro.disconnect();
  }, [clip.kind, clip.text, open]);

  const stop = (event: MouseEvent) => {
    event.stopPropagation();
  };

  const onKey = (event: KeyboardEvent<HTMLElement>) => {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    onPaste();
  };

  const runSave = (
    action: (() => Promise<void>) | undefined,
    setState: (value: Feedback) => void,
  ) => {
    if (!action) return;
    setState("busy");
    void action()
      .then(() => {
        setState("ok");
        window.setTimeout(() => setState("idle"), 1400);
      })
      .catch(() => {
        setState("err");
        window.setTimeout(() => setState("idle"), 1400);
      });
  };

  return (
    <article
      className={[
        "cursor-pointer rounded-[14px] border outline-none transition-[border-color,background-color] duration-150",
        "bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)]",
        "hover:bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-panel)]",
        "focus-visible:bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-panel)]",
        layout === "grid" ? "flex min-w-0 flex-col px-2.5 pt-2.5 pb-1.5" : popup ? "px-3 pt-2.5 pb-2" : "px-3 pt-3 pb-2",
        open && layout === "grid" ? "col-span-full" : "",
        clip.pinned
          ? "border-[color-mix(in_srgb,var(--color-signal)_28%,transparent)] hover:border-[color-mix(in_srgb,var(--color-signal)_28%,transparent)] focus-visible:border-[color-mix(in_srgb,var(--color-signal)_28%,transparent)]"
          : "border-line hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] focus-visible:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]",
      ].join(" ")}
      role="button"
      tabIndex={0}
      onClick={onPaste}
      onKeyDown={onKey}
    >
      {clip.kind === "image" && clip.thumb ? (
        <img
          src={clip.thumb}
          alt="Снимок из буфера"
          className={
            layout === "grid"
              ? "pointer-events-none aspect-[4/3] w-full rounded-[10px] bg-panel object-cover"
              : "max-h-36 w-full rounded-lg object-contain"
          }
          draggable={false}
        />
      ) : (
        <p
          ref={textRef}
          className={[
            "pointer-events-none m-0 whitespace-pre-wrap",
            open ? "line-clamp-none block max-h-none" : layout === "grid" && popup ? "line-clamp-4" : "line-clamp-5",
            layout === "grid"
              ? "min-h-[4.2em] flex-1 text-[12px] leading-[1.4]"
              : popup
                ? "max-h-[4.2em] text-[12px] leading-[1.35]"
                : "text-[13px] leading-[1.45]",
          ].join(" ")}
        >
          {clip.text}
        </p>
      )}
      <div className={layout === "grid" ? "mt-auto flex items-center gap-1 pt-1.5" : "mt-2 flex items-center gap-1"}>
        <span className="font-mono text-[11px] text-faint">{ago(clip.createdAt)}</span>
        <span className="ml-auto flex items-center">
          {showExpand && (
            <button
              type="button"
              className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted outline-none focus-visible:outline-none hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
              title={open ? "Свернуть" : "Весь текст"}
              aria-label={open ? "Свернуть" : "Весь текст"}
              onClick={(event) => {
                stop(event);
                onToggle();
              }}
            >
              <ExpandIcon open={open} />
            </button>
          )}
          {canObsidian && onSaveToObsidian ? (
            <button
              type="button"
              className={`inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted outline-none focus-visible:outline-none hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink${feedbackClass(newState)}`}
              title={
                newState === "ok"
                  ? "Добавлено"
                  : newState === "err"
                    ? "Не добавилось"
                    : "Новая заметка Obsidian"
              }
              aria-label={
                newState === "ok"
                  ? "Добавлено"
                  : newState === "err"
                    ? "Не добавилось"
                    : "Новая заметка Obsidian"
              }
              disabled={newState === "busy" || newState === "ok"}
              onClick={(event) => {
                stop(event);
                runSave(onSaveToObsidian, setNewState);
              }}
            >
              {newState === "ok" ? <CheckIcon /> : <ObsidianIcon />}
            </button>
          ) : null}
          {canAppend && onAppendToLast ? (
            <button
              type="button"
              className={`inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted outline-none focus-visible:outline-none hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink${feedbackClass(lastState)}`}
              title={
                lastState === "ok"
                  ? "Добавлено"
                  : lastState === "err"
                    ? "Не добавилось"
                    : "В последнюю заметку"
              }
              aria-label={
                lastState === "ok"
                  ? "Добавлено"
                  : lastState === "err"
                    ? "Не добавилось"
                    : "В последнюю заметку"
              }
              disabled={lastState === "busy" || lastState === "ok"}
              onClick={(event) => {
                stop(event);
                runSave(onAppendToLast, setLastState);
              }}
            >
              {lastState === "ok" ? <CheckIcon /> : <AppendNoteIcon />}
            </button>
          ) : null}
          <button
            type="button"
            className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted outline-none focus-visible:outline-none hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
            title={clip.pinned ? "Открепить" : "Закрепить"}
            aria-label={clip.pinned ? "Открепить" : "Закрепить"}
            aria-pressed={clip.pinned}
            onClick={(event) => {
              stop(event);
              onPin();
            }}
          >
            <PinIcon filled={clip.pinned} />
          </button>
          <button
            type="button"
            className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted outline-none focus-visible:outline-none hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink"
            title="Удалить"
            aria-label="Удалить"
            onClick={(event) => {
              stop(event);
              onRemove();
            }}
          >
            <TrashIcon />
          </button>
        </span>
      </div>
    </article>
  );
}
