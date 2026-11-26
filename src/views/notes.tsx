import { useState } from "react";

import { ago } from "../lib/format";
import type { Note } from "../types";

type Props = {
  notes: Note[];
  onAdd: (text: string) => Promise<void>;
  onDelete: (id: string) => void;
  onCopy: (text: string) => void;
};

export function NotesView({ notes, onAdd, onDelete, onCopy }: Props) {
  const [text, setText] = useState("");
  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
        <textarea
          className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] min-h-20 resize-none"
          placeholder="Короткая заметка"
          value={text}
          onChange={(event) => setText(event.target.value)}
        />
        <button
          className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] mt-3"
          disabled={!text.trim()}
          onClick={() => {
            const next = text;
            void onAdd(next).then(() => setText(""));
          }}
        >
          Добавить
        </button>
      </section>

      {notes.length === 0 && <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">Заметок пока нет.</p>}

      {notes.length > 0 && (
        <div className="flex items-baseline justify-between gap-3 px-0.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
          <span>
            {notes.length}{" "}
            {notes.length === 1 ? "заметка" : notes.length < 5 ? "заметки" : "заметок"}
          </span>
        </div>
      )}

      {notes.map((note) => (
        <article key={note.id} className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <p className="text-[13px] leading-relaxed whitespace-pre-wrap text-ink">{note.text}</p>
          <div className="mt-3 flex items-center gap-3">
            <span className="font-mono text-[11px] text-faint">{ago(note.createdAt)}</span>
            <div className="ml-auto flex gap-1">
              <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink" onClick={() => onCopy(note.text)}>
                Копировать
              </button>
              <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink" onClick={() => onDelete(note.id)}>
                Удалить
              </button>
            </div>
          </div>
        </article>
      ))}
    </div>
  );
}
