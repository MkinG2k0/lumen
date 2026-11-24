import { useCallback, useEffect, useMemo, useState } from "react";

import { Markdown } from "../lib/md";
import { ago } from "../lib/format";
import type { ObsidianNote } from "../types";

type Props = {
  notes: ObsidianNote[];
  busy: boolean;
  error: string;
  vaultPath: string;
  onRefresh: () => void;
  onOpenSettings: () => void;
  onRead: (path: string) => Promise<string>;
  onAsset: (name: string, fromNote: string) => Promise<string>;
};

export function ObsidianView({
  notes,
  busy,
  error,
  vaultPath,
  onRefresh,
  onOpenSettings,
  onRead,
  onAsset,
}: Props) {
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<string | null>(null);
  const [content, setContent] = useState("");
  const [readError, setReadError] = useState("");
  const [reading, setReading] = useState(false);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return notes;
    return notes.filter(
      (note) =>
        note.name.toLowerCase().includes(q) || note.path.toLowerCase().includes(q),
    );
  }, [notes, query]);

  useEffect(() => {
    if (selected && notes.some((note) => note.path === selected)) return;
    setSelected(null);
    setContent("");
    setReadError("");
  }, [notes, selected]);

  const openNote = (path: string) => {
    setSelected(path);
    setReading(true);
    setReadError("");
    void onRead(path)
      .then((text) => setContent(text))
      .catch((reason: unknown) => {
        setContent("");
        setReadError(reason instanceof Error ? reason.message : "Не прочитать заметку");
      })
      .finally(() => setReading(false));
  };

  if (!vaultPath.trim()) {
    return (
      <div className="view-stack">
        <section className="surface">
          <p className="empty-title">Vault не выбран</p>
          <p className="empty-copy">Укажи путь к локальному vault Obsidian в настройках.</p>
          <button type="button" className="soft-btn mt-3" onClick={onOpenSettings}>
            Открыть настройки
          </button>
        </section>
      </div>
    );
  }

  const resolveAsset = useCallback(
    (name: string) => onAsset(name, selected ?? ""),
    [onAsset, selected],
  );

  if (selected) {
    const note = notes.find((item) => item.path === selected);
    return (
      <div className="flex h-full flex-col gap-3">
        <div className="flex items-center gap-3">
          <button type="button" className="soft-btn is-ghost shrink-0" onClick={() => setSelected(null)}>
            Назад
          </button>
          <div className="min-w-0 flex-1">
            <p className="m-0 truncate text-[13px] tracking-tight text-ink">{note?.name ?? selected}</p>
            <p className="m-0 truncate font-mono text-[11px] text-faint">{selected}</p>
          </div>
        </div>
        {reading && <p className="empty">Читаю…</p>}
        {readError ? <p className="empty">{readError}</p> : null}
        {!reading && !readError ? (
          content.trim() ? (
            <div className="obsidian-preview surface">
              <Markdown source={content} resolveAsset={resolveAsset} />
            </div>
          ) : (
            <p className="empty">Заметка пустая.</p>
          )
        ) : null}
      </div>
    );
  }

  return (
    <div className="view-stack">
      <div className="flex items-center gap-3">
        <input
          className="field"
          aria-label="Поиск по заметкам"
          placeholder="Поиск по заметкам"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
        <button type="button" className="soft-btn shrink-0" onClick={onRefresh} disabled={busy}>
          Обновить
        </button>
      </div>
      <div className="view-summary">
        <span className="truncate font-mono" title={vaultPath}>
          {vaultPath}
        </span>
        <span className="shrink-0 text-faint">{visible.length}</span>
      </div>
      {error ? (
        <section className="surface is-warn">
          <p className="m-0 text-[13px] text-muted">{error}</p>
        </section>
      ) : null}
      {busy && notes.length === 0 ? <p className="empty">Загрузка…</p> : null}
      {!busy && !error && visible.length === 0 ? (
        <p className="empty">{notes.length === 0 ? "В vault нет .md заметок." : "Ничего не нашлось."}</p>
      ) : null}
      <div className="surface !p-1.5">
        {visible.map((note) => (
          <button
            key={note.path}
            type="button"
            className="row"
            onClick={() => openNote(note.path)}
          >
            <span className="min-w-0 flex-1 truncate text-left">
              <span className="block truncate text-[13px] tracking-tight text-ink">{note.name}</span>
              <span className="mt-0.5 block truncate font-mono text-[11px] text-faint">
                {note.path}
              </span>
            </span>
            <span className="hint shrink-0">{ago(note.modifiedAt)}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
