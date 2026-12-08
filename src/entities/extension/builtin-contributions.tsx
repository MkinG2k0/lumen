import { useState, type MouseEvent } from "react";

import { api } from "@shared/api";
import type { Clip } from "@shared/model/types";
import { AppendNoteIcon, CheckIcon, ObsidianIcon } from "@shared/ui";
import { registerSlotContribution } from "./registry";

type Feedback = "idle" | "busy" | "ok" | "err";

function feedbackClass(state: Feedback) {
  if (state === "ok") return " text-[#86efac] hover:text-[#86efac] animate-[icon-pop_420ms_ease]";
  if (state === "err") return " text-[#fca5a5] hover:text-[#fca5a5] animate-[icon-shake_420ms_ease]";
  return "";
}

const iconButtonClass =
  "inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted outline-none focus-visible:outline-none hover:bg-[var(--color-hover)] hover:text-ink aria-pressed:bg-[var(--color-hover-strong)] aria-pressed:text-ink hover:aria-pressed:bg-[var(--color-hover-strong)] hover:aria-pressed:text-ink";

function clipHasPayload(clip: Clip) {
  return clip.kind === "image" ? Boolean(clip.thumb) : Boolean(clip.text?.trim());
}

function ObsidianClipActionButton({
  clip,
  appendLast,
  onToast,
}: {
  clip: Clip;
  appendLast: boolean;
  onToast: (text: string) => void;
}) {
  const [state, setState] = useState<Feedback>("idle");
  const idleTitle = appendLast ? "В последнюю заметку" : "Новая заметка Obsidian";
  const label =
    state === "ok" ? "Добавлено" : state === "err" ? "Не добавилось" : idleTitle;

  const onClick = (event: MouseEvent) => {
    event.stopPropagation();
    setState("busy");
    void api
      .obsidianFromClip(clip.id, appendLast)
      .then(() => {
        setState("ok");
        window.setTimeout(() => setState("idle"), 1400);
      })
      .catch((reason: unknown) => {
        setState("err");
        onToast(
          reason instanceof Error
            ? reason.message
            : appendLast
              ? "Не дописалось"
              : "Не сохранилось",
        );
        window.setTimeout(() => setState("idle"), 1400);
      });
  };

  return (
    <button
      type="button"
      className={`${iconButtonClass}${feedbackClass(state)}`}
      title={label}
      aria-label={label}
      disabled={state === "busy" || state === "ok"}
      onClick={onClick}
    >
      {state === "ok" ? (
        <CheckIcon />
      ) : appendLast ? (
        <AppendNoteIcon />
      ) : (
        <ObsidianIcon />
      )}
    </button>
  );
}

let registered = false;

export function registerBuiltinExtensions() {
  if (registered) return;
  registered = true;

  registerSlotContribution({
    id: "obsidian.new-note",
    extensionId: "obsidian",
    slot: "clipboard.item.actions",
    order: 10,
    render: ({ clip, onToast }) => {
      if (!clipHasPayload(clip)) return null;
      return <ObsidianClipActionButton clip={clip} appendLast={false} onToast={onToast} />;
    },
  });

  registerSlotContribution({
    id: "obsidian.append-last",
    extensionId: "obsidian",
    slot: "clipboard.item.actions",
    order: 20,
    render: ({ clip, onToast }, host) => {
      if (!clipHasPayload(clip)) return null;
      if (host.getSetting<boolean>("obsidian", "appendLast") !== true) return null;
      return <ObsidianClipActionButton clip={clip} appendLast onToast={onToast} />;
    },
  });
}
