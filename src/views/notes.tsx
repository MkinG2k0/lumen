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
    <div className="flex h-full flex-col gap-3">
      <textarea
        className="field min-h-20 resize-none"
        placeholder="Короткая заметка"
        value={text}
        onChange={(event) => setText(event.target.value)}
      />
      <button
        className="quiet self-start"
        onClick={() => {
          const next = text;
          void onAdd(next).then(() => setText(""));
        }}
      >
        Добавить
      </button>
      {notes.length === 0 && <p className="text-[13px] text-muted">Заметок пока нет.</p>}
      {notes.map((note) => (
        <article key={note.id} className="border-b border-[#222226] py-2">
          <p className="text-[13px] leading-relaxed whitespace-pre-wrap">{note.text}</p>
          <div className="mt-2 flex gap-3">
            <span className="hint">{ago(note.createdAt)}</span>
            <button className="quiet" onClick={() => onCopy(note.text)}>
              Копировать
            </button>
            <button className="quiet" onClick={() => onDelete(note.id)}>
              Удалить
            </button>
          </div>
        </article>
      ))}
    </div>
  );
}
