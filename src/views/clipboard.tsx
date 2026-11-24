import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent } from "react";

import {
  AppendNoteIcon,
  CheckIcon,
  ExpandIcon,
  HideIcon,
  ObsidianIcon,
  PinIcon,
  TrashIcon,
} from "../icons";
import { ago } from "../lib/format";
import type { Clip, ClipboardLayout } from "../types";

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
    <div className={popup ? "clipboard-popup" : "view-stack"}>
      {popup ? (
        <header className="clipboard-popup-head">
          <span className="text-[13px] font-medium tracking-tight text-ink">Буфер обмена</span>
          <button
            type="button"
            className="soft-btn is-ghost"
            onClick={onClear}
            disabled={clearDisabled}
          >
            Очистить все
          </button>
          {onHide && (
            <button className="icon-btn" title="Скрыть" aria-label="Скрыть" onClick={onHide}>
              <HideIcon />
            </button>
          )}
        </header>
      ) : (
        <>
          <div className="flex items-center gap-3">
            <input
              className="field"
              aria-label="Поиск по буферу"
              placeholder="Поиск по буферу"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
            />
            <button
              className="icon-btn shrink-0"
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
        <input
          className="field clipboard-popup-search"
          aria-label="Поиск по буферу"
          placeholder="Поиск"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
      )}
      {visible.length === 0 && (
        <p className="empty">
          {clips.length === 0
            ? "Скопируйте текст или картинку. История появится здесь."
            : "В истории нет такой записи."}
        </p>
      )}
      <div
        className={
          popup
            ? `clipboard-popup-list${layout === "grid" ? " is-grid" : ""}`
            : layout === "grid"
              ? "clipboard-grid"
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
          />
        ))}
      </div>
    </div>
  );
}

type Feedback = "idle" | "busy" | "ok" | "err";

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
      className={`clip${layout === "grid" ? " is-grid" : ""}${open ? " is-open" : ""}${clip.pinned ? " is-pinned" : ""}`}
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
              ? "clip-thumb"
              : "max-h-36 w-full rounded-lg object-contain"
          }
          draggable={false}
        />
      ) : (
        <p ref={textRef}>{clip.text}</p>
      )}
      <div className="clip-meta">
        <span className="hint">{ago(clip.createdAt)}</span>
        <span className="clip-actions">
          {showExpand && (
            <button
              type="button"
              className="icon-btn"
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
              className={`icon-btn${newState === "ok" ? " is-ok" : ""}${newState === "err" ? " is-err" : ""}`}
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
              className={`icon-btn${lastState === "ok" ? " is-ok" : ""}${lastState === "err" ? " is-err" : ""}`}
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
            className="icon-btn"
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
            className="icon-btn"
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
