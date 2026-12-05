import { useEffect, useState } from "react";

import { api, desktop } from "@shared/api";
import type { Note } from "@shared/model/types";
import { NotesView } from "./view";

export type NoteImageUpdate = { image?: string; removeImage?: boolean };

export function NotesScreen({ onCopy }: { onCopy: (text: string) => void }) {
  const [notes, setNotes] = useState<Note[]>([]);

  useEffect(() => {
    void api.notes().then(setNotes).catch(() => undefined);
  }, []);

  return (
    <NotesView
      notes={notes}
      onAdd={async (text, image) => {
        if (!desktop()) {
          const next = text.trim();
          const item: Note = {
            id: `n-${Date.now()}`,
            text: next,
            createdAt: Date.now(),
            ...(image ? { image: `data:image/jpeg;base64,${image}` } : {}),
          };
          setNotes((current) => [item, ...current]);
          return;
        }
        setNotes(await api.addNote(text, image));
      }}
      onUpdate={async (id, text, imageUpdate) => {
        if (!desktop()) {
          setNotes((current) =>
            current.map((note) => {
              if (note.id !== id) return note;
              const next: Note = { ...note, text: text.trim() };
              if (imageUpdate?.removeImage) {
                const { image: _drop, imageFile: _dropFile, ...rest } = next;
                return rest;
              }
              if (imageUpdate?.image) {
                return { ...next, image: `data:image/jpeg;base64,${imageUpdate.image}` };
              }
              return next;
            }),
          );
          return;
        }
        setNotes(await api.updateNote(id, text, imageUpdate));
      }}
      onDelete={(id) => void api.deleteNote(id).then(setNotes)}
      onCopy={onCopy}
    />
  );
}