import { useEffect, useRef, useState, type KeyboardEvent, type MouseEvent } from "react";

import { ExtensionSlot } from "@entities/extension";
import { ago } from "@shared/lib/format";
import type { Clip, ClipboardLayout } from "@shared/model/types";
import { ExpandIcon, PinIcon, SaveIcon, TrashIcon } from "@shared/ui";

const iconButtonClass =
  "inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted outline-none focus-visible:outline-none hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink";

export function ClipCard({
  clip,
  layout,
  open,
  selected = false,
  onPaste,
  onToggle,
  onPin,
  onRemove,
  onSave,
  showSave = true,
  onToast,
  popup = false,
}: {
  clip: Clip;
  layout: ClipboardLayout;
  open: boolean;
  selected?: boolean;
  onPaste: () => void;
  onToggle: () => void;
  onPin: () => void;
  onRemove: () => void;
  onSave?: () => void;
  showSave?: boolean;
  onToast: (text: string) => void;
  popup?: boolean;
}) {
  const textRef = useRef<HTMLParagraphElement>(null);
  const [overflows, setOverflows] = useState(false);
  const showExpand = clip.kind !== "image" && (overflows || open);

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

  const timeLabel = ago(clip.createdAt);
  const isJustNow = timeLabel === "только что";

  return (
    <article
      data-clip-id={clip.id}
      data-selected={selected ? "true" : undefined}
      aria-selected={selected}
      className={[
        "cursor-pointer rounded-[14px] border outline-none transition-[border-color,background-color,box-shadow] duration-150",
        selected
          ? "bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-panel)]"
          : "bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)]",
        "hover:bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-panel)]",
        "focus-visible:bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-panel)]",
        layout === "grid"
          ? "flex min-w-0 flex-col px-2 pt-2.5 pb-1.5"
          : popup
            ? "px-3 pt-2.5 pb-2"
            : "px-3 pt-3 pb-2",
        open && layout === "grid" ? "col-span-full" : "",
        selected
          ? "border-[color-mix(in_srgb,var(--color-signal)_65%,var(--color-line))] ring-1 ring-[color-mix(in_srgb,var(--color-signal)_35%,transparent)]"
          : clip.pinned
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
          layout === "grid"
            ? "mt-auto flex min-w-0 items-center gap-1 pt-1.5"
            : "mt-2 flex min-w-0 items-center gap-1"
        }
      >
        {isJustNow ? (
          <span
            className="inline-flex size-3.5 shrink-0 items-center justify-center text-faint"
            title="только что"
            aria-label="только что"
          >
            <svg className="size-1.5 fill-current" viewBox="0 0 8 8" aria-hidden="true">
              <circle cx="4" cy="4" r="4" />
            </svg>
          </span>
        ) : (
          <span className="shrink-0 whitespace-nowrap font-mono text-[10.5px] leading-none text-faint">
            {timeLabel}
          </span>
        )}
        <span
          className={
            layout === "grid"
              ? "ml-auto flex shrink-0 items-center [&_button]:size-[21px] [&_svg]:size-3.5"
              : "ml-auto flex shrink-0 items-center"
          }
        >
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
          <ExtensionSlot name="clipboard.item.actions" payload={{ clip, onToast }} />
          {showSave && onSave && (
            <button
              type="button"
              className={iconButtonClass}
              title="Сохранить на диск"
              aria-label="Сохранить на диск"
              onClick={(event) => {
                stop(event);
                onSave();
              }}
            >
              <SaveIcon />
            </button>
          )}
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
