import { useEffect, useState, type KeyboardEvent } from "react";

import { ago } from "../lib/format";
import type { Note } from "../types";

const DRAFT_KEY = "lumen.notes.draft";

const fieldClass =
  "w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] resize-none";

const primaryClass =
  "inline-flex items-center justify-center rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-1.5 text-[12px] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

const quietClass =
  "inline-flex items-center justify-center rounded-[10px] border border-transparent bg-transparent px-2.5 py-1.5 text-[12px] text-muted transition-[background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink";

type Props = {
  notes: Note[];
  onAdd: (text: string) => Promise<void>;
  onUpdate: (id: string, text: string) => Promise<void>;
  onDelete: (id: string) => void;
  onCopy: (text: string) => void;
};

function readDraft() {
  try {
    return window.localStorage.getItem(DRAFT_KEY) ?? "";
  } catch {
    return "";
  }
}

function writeDraft(value: string) {
  try {
    if (value) window.localStorage.setItem(DRAFT_KEY, value);
    else window.localStorage.removeItem(DRAFT_KEY);
  } catch {
    /* ignore */
  }
}

function enterSends(event: KeyboardEvent<HTMLTextAreaElement>) {
  return event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing;
}

export function NotesView({ notes, onAdd, onUpdate, onDelete, onCopy }: Props) {
  const [text, setText] = useState(readDraft);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editText, setEditText] = useState("");

  useEffect(() => {
    writeDraft(text);
  }, [text]);

  const add = () => {
    const next = text.trim();
    if (!next) return;
    void onAdd(next).then(() => setText(""));
  };

  const saveEdit = () => {
    const next = editText.trim();
    if (!editingId || !next) return;
    const id = editingId;
    void onUpdate(id, next).then(() => {
      setEditingId((current) => (current === id ? null : current));
    });
  };

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
        <div className="relative">
          <textarea
            className={`${fieldClass} min-h-[4.5rem] pb-10`}
            placeholder="Заметка, Enter — сохранить"
            value={text}
            onChange={(event) => setText(event.target.value)}
            onKeyDown={(event) => {
              if (!enterSends(event)) return;
              event.preventDefault();
              add();
            }}
          />
          <button
            className={`${primaryClass} absolute right-2 bottom-2`}
            disabled={!text.trim()}
            aria-label="Добавить"
            onClick={add}
          >
            Добавить
          </button>
        </div>
      </section>

      {notes.length === 0 && (
        <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">Заметок пока нет.</p>
      )}

      {notes.length > 0 && (
        <div className="flex items-baseline justify-between gap-3 px-0.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
          <span>
            {notes.length} {notes.length === 1 ? "заметка" : notes.length < 5 ? "заметки" : "заметок"}
          </span>
        </div>
      )}

      {notes.map((note) => {
        const editing = editingId === note.id;
        return (
          <article
            key={note.id}
            className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3"
          >
            {editing ? (
              <textarea
                className={`${fieldClass} min-h-20`}
                value={editText}
                autoFocus
                onChange={(event) => setEditText(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Escape") {
                    event.preventDefault();
                    setEditingId(null);
                    return;
                  }
                  if (!enterSends(event)) return;
                  event.preventDefault();
                  saveEdit();
                }}
              />
            ) : (
              <p className="text-[13px] leading-relaxed whitespace-pre-wrap text-ink">{note.text}</p>
            )}
            <div className="mt-3 flex items-center gap-1">
              <span className="shrink-0 font-mono text-[11px] whitespace-nowrap text-faint">{ago(note.createdAt)}</span>
              <div className="ml-auto flex gap-1">
                {editing ? (
                  <>
                    <button className={quietClass} onClick={() => setEditingId(null)}>
                      Отмена
                    </button>
                    <button className={primaryClass} disabled={!editText.trim()} onClick={saveEdit}>
                      Сохранить
                    </button>
                  </>
                ) : (
                  <>
                    <button className={quietClass} onClick={() => onCopy(note.text)}>
                      Копировать
                    </button>
                    <button
                      className={quietClass}
                      onClick={() => {
                        setEditingId(note.id);
                        setEditText(note.text);
                      }}
                    >
                      Изменить
                    </button>
                    <button className={quietClass} onClick={() => onDelete(note.id)}>
                      Удалить
                    </button>
                  </>
                )}
              </div>
            </div>
          </article>
        );
      })}
    </div>
  );
}
