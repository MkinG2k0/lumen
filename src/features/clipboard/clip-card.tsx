import { useEffect, useRef, useState, type KeyboardEvent, type MouseEvent } from "react";

import { ago } from "@shared/lib/format";
import type { Clip, ClipboardLayout } from "@shared/model/types";
import {
  AppendNoteIcon,
  CheckIcon,
  ExpandIcon,
  ObsidianIcon,
  PinIcon,
  TrashIcon,
} from "@shared/ui";

type Feedback = "idle" | "busy" | "ok" | "err";

function feedbackClass(state: Feedback) {
  if (state === "ok") return " text-[#86efac] hover:text-[#86efac] animate-[icon-pop_420ms_ease]";
  if (state === "err") return " text-[#fca5a5] hover:text-[#fca5a5] animate-[icon-shake_420ms_ease]";
  return "";
}

const iconButtonClass =
  "inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted outline-none focus-visible:outline-none hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink";

export function ClipCard({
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
        layout === "grid"
          ? "flex min-w-0 flex-col px-2.5 pt-2.5 pb-1.5"
          : popup
            ? "px-3 pt-2.5 pb-2"
            : "px-3 pt-3 pb-2",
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
            open
              ? "line-clamp-none block max-h-none"
              : layout === "grid" && popup
                ? "line-clamp-4"
                : "line-clamp-5",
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
      <div
        className={
          layout === "grid" ? "mt-auto flex items-center gap-1 pt-1.5" : "mt-2 flex items-center gap-1"
        }
      >
        <span className="font-mono text-[11px] text-faint">{ago(clip.createdAt)}</span>
        <span className="ml-auto flex items-center">
          {showExpand && (
            <button
              type="button"
              className={iconButtonClass}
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
              className={`${iconButtonClass}${feedbackClass(newState)}`}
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
              className={`${iconButtonClass}${feedbackClass(lastState)}`}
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
            className={iconButtonClass}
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
            className={iconButtonClass}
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
