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
    <div className="view-stack">
      <section className="surface">
        <textarea
          className="field min-h-20 resize-none"
          placeholder="Короткая заметка"
          value={text}
          onChange={(event) => setText(event.target.value)}
        />
        <button
          className="soft-btn mt-3"
          disabled={!text.trim()}
          onClick={() => {
            const next = text;
            void onAdd(next).then(() => setText(""));
          }}
        >
          Добавить
        </button>
      </section>

      {notes.length === 0 && <p className="empty">Заметок пока нет.</p>}

      {notes.length > 0 && (
        <div className="view-summary">
          <span>
            {notes.length}{" "}
            {notes.length === 1 ? "заметка" : notes.length < 5 ? "заметки" : "заметок"}
          </span>
        </div>
      )}

      {notes.map((note) => (
        <article key={note.id} className="note-card">
          <p className="text-[13px] leading-relaxed whitespace-pre-wrap text-ink">{note.text}</p>
          <div className="mt-3 flex items-center gap-3">
            <span className="hint">{ago(note.createdAt)}</span>
            <div className="ml-auto flex gap-1">
              <button className="soft-btn is-ghost" onClick={() => onCopy(note.text)}>
                Копировать
              </button>
              <button className="soft-btn is-ghost" onClick={() => onDelete(note.id)}>
                Удалить
              </button>
            </div>
          </div>
        </article>
      ))}
    </div>
  );
}
