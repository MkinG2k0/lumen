import { useEffect, useRef, useState, type ClipboardEvent, type KeyboardEvent } from "react";

import { ago } from "@shared/lib/format";
import { toJpeg } from "@shared/lib/image";
import type { Note } from "@shared/model/types";
import type { NoteImageUpdate } from "./screen";

const DRAFT_KEY = "lumen.notes.draft";

const fieldClass =
  "w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] resize-none";

const primaryClass =
  "inline-flex items-center justify-center rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-1.5 text-[12px] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

const quietClass =
  "inline-flex items-center justify-center rounded-[10px] border border-transparent bg-transparent px-2.5 py-1.5 text-[12px] text-muted transition-[background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink";

type EditImage = "keep" | "clear" | string;

type Props = {
  notes: Note[];
  onAdd: (text: string, image?: string) => Promise<void>;
  onUpdate: (id: string, text: string, imageUpdate?: NoteImageUpdate) => Promise<void>;
  onDelete: (id: string) => void;
  onCopy: (text: string) => void;
};

function jpegPreview(data: string) {
  return data.startsWith("data:") ? data : `data:image/jpeg;base64,${data}`;
}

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

function clipboardImages(data: DataTransfer | null): File[] {
  if (!data) return [];
  const fromFiles = [...data.files].filter((file) => file.type.startsWith("image/"));
  if (fromFiles.length > 0) return fromFiles;
  return [...data.items]
    .filter((item) => item.kind === "file" && item.type.startsWith("image/"))
    .map((item) => item.getAsFile())
    .filter((file): file is File => file != null);
}

function enterSends(event: KeyboardEvent<HTMLTextAreaElement>) {
  return event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing;
}

function editHasImage(state: EditImage, note: Note) {
  if (state === "clear") return false;
  if (state === "keep") return Boolean(note.image);
  return true;
}

export function NotesView({ notes, onAdd, onUpdate, onDelete, onCopy }: Props) {
  const [text, setText] = useState(readDraft);
  const [pendingImage, setPendingImage] = useState<string | null>(null);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editText, setEditText] = useState("");
  const [editImage, setEditImage] = useState<EditImage>("keep");
  const fileRef = useRef<HTMLInputElement>(null);
  const editFileRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    writeDraft(text);
  }, [text]);

  const pickFiles = (files: File[], onPicked: (data: string) => void) => {
    void (async () => {
      const file = files.find((item) => item.type.startsWith("image/"));
      if (!file) return;
      try {
        onPicked(await toJpeg(file));
      } catch {
        /* ignore */
      }
    })();
  };

  const pasteImage = (event: ClipboardEvent<HTMLTextAreaElement>, onPicked: (data: string) => void) => {
    const files = clipboardImages(event.clipboardData);
    if (files.length === 0) return;
    event.preventDefault();
    pickFiles(files, onPicked);
  };

  const canAdd = Boolean(text.trim() || pendingImage);

  const add = () => {
    if (!canAdd) return;
    void onAdd(text.trim(), pendingImage ?? undefined).then(() => {
      setText("");
      setPendingImage(null);
    });
  };

  const editingNote = editingId ? notes.find((note) => note.id === editingId) : undefined;

  const editPreview = (() => {
    if (!editingNote || editImage === "clear") return null;
    if (editImage === "keep") return editingNote.image ?? null;
    return jpegPreview(editImage);
  })();

  const saveEdit = () => {
    if (!editingId || !editingNote) return;
    const next = editText.trim();
    if (!next && !editHasImage(editImage, editingNote)) return;
    const id = editingId;
    const imageUpdate: NoteImageUpdate | undefined =
      editImage === "keep"
        ? undefined
        : editImage === "clear"
          ? { removeImage: true }
          : { image: editImage };
    void onUpdate(id, next, imageUpdate).then(() => {
      setEditingId((current) => (current === id ? null : current));
    });
  };

  const canSaveEdit = Boolean(editText.trim() || (editingNote && editHasImage(editImage, editingNote)));

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
        {pendingImage && (
          <div className="mb-2 flex items-start gap-2">
            <button
              type="button"
              className="relative shrink-0"
              title="Убрать фото"
              onClick={() => setPendingImage(null)}
            >
              <img alt="" src={jpegPreview(pendingImage)} className="h-14 w-14 rounded-lg object-cover" />
            </button>
          </div>
        )}
        <div className="relative">
          <textarea
            className={`${fieldClass} min-h-[4.5rem] pb-10`}
            placeholder="Заметка, Enter — сохранить"
            value={text}
            onChange={(event) => setText(event.target.value)}
            onPaste={(event) => pasteImage(event, setPendingImage)}
            onKeyDown={(event) => {
              if (!enterSends(event)) return;
              event.preventDefault();
              add();
            }}
          />
          <div className="absolute right-2 bottom-2 flex items-center gap-1">
            <button type="button" className={quietClass} onClick={() => fileRef.current?.click()}>
              Фото
            </button>
            <button
              className={primaryClass}
              disabled={!canAdd}
              aria-label="Добавить"
              onClick={add}
            >
              Добавить
            </button>
          </div>
        </div>
        <input
          ref={fileRef}
          className="hidden"
          type="file"
          accept="image/*"
          onChange={(event) => {
            const files = [...(event.target.files ?? [])];
            event.target.value = "";
            pickFiles(files, setPendingImage);
          }}
        />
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
              <>
                {editPreview && (
                  <div className="mb-2">
                    <button
                      type="button"
                      className="relative"
                      title="Убрать фото"
                      onClick={() => setEditImage("clear")}
                    >
                      <img alt="" src={editPreview} className="h-14 w-14 rounded-lg object-cover" />
                    </button>
                  </div>
                )}
                <textarea
                  className={`${fieldClass} min-h-20`}
                  value={editText}
                  autoFocus
                  onChange={(event) => setEditText(event.target.value)}
                  onPaste={(event) => pasteImage(event, (data) => setEditImage(data))}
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
                <div className="mt-2 flex gap-1">
                  <button
                    type="button"
                    className={quietClass}
                    onClick={() => editFileRef.current?.click()}
                  >
                    Фото
                  </button>
                </div>
                <input
                  ref={editFileRef}
                  className="hidden"
                  type="file"
                  accept="image/*"
                  onChange={(event) => {
                    const files = [...(event.target.files ?? [])];
                    event.target.value = "";
                    pickFiles(files, (data) => setEditImage(data));
                  }}
                />
              </>
            ) : (
              <>
                {note.image && (
                  <img
                    alt=""
                    src={note.image}
                    className="mb-2 max-h-40 w-full rounded-xl object-cover"
                  />
                )}
                {note.text ? (
                  <p className="text-[13px] leading-relaxed whitespace-pre-wrap text-ink">{note.text}</p>
                ) : null}
              </>
            )}
            <div className="mt-3 flex items-center gap-1">
              <span className="shrink-0 font-mono text-[11px] whitespace-nowrap text-faint">{ago(note.createdAt)}</span>
              <div className="ml-auto flex gap-1">
                {editing ? (
                  <>
                    <button className={quietClass} onClick={() => setEditingId(null)}>
                      Отмена
                    </button>
                    <button className={primaryClass} disabled={!canSaveEdit} onClick={saveEdit}>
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
                        setEditImage("keep");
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