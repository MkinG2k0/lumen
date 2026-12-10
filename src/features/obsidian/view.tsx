import { useCallback, useEffect, useMemo, useState } from "react";

import { api } from "@shared/api";
import { Markdown } from "@shared/lib/md";
import { ago } from "@shared/lib/format";
import type { ObsidianNote } from "@shared/model/types";

type NoteMode = "read" | "edit";

type Props = {
  notes: ObsidianNote[];
  busy: boolean;
  error: string;
  vaultPath: string;
  onRefresh: () => void;
  onOpenSettings: () => void;
  onSetVaultPath: (path: string) => Promise<void>;
  onRead: (path: string) => Promise<string>;
  onWrite: (path: string, text: string) => Promise<void>;
  onAsset: (name: string, fromNote: string) => Promise<string>;
};

export function ObsidianView({
  notes,
  busy,
  error,
  vaultPath,
  onRefresh,
  onOpenSettings,
  onSetVaultPath,
  onRead,
  onWrite,
  onAsset,
}: Props) {
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<string | null>(null);
  const [content, setContent] = useState("");
  const [readError, setReadError] = useState("");
  const [reading, setReading] = useState(false);
  const [mode, setMode] = useState<NoteMode>("read");
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [writeError, setWriteError] = useState("");
  const [savedFlash, setSavedFlash] = useState(false);
  const [vaultDraft, setVaultDraft] = useState(vaultPath);
  const [vaultSaving, setVaultSaving] = useState(false);
  const [vaultError, setVaultError] = useState("");

  useEffect(() => {
    setVaultDraft(vaultPath);
  }, [vaultPath]);

  const dirty = mode === "edit" && draft !== content;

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
    setMode("read");
    setDraft("");
    setWriteError("");
    setSavedFlash(false);
  }, [notes, selected]);

  useEffect(() => {
    if (!savedFlash) return;
    const timer = window.setTimeout(() => setSavedFlash(false), 2200);
    return () => window.clearTimeout(timer);
  }, [savedFlash]);

  const openNote = (path: string) => {
    setSelected(path);
    setMode("read");
    setDraft("");
    setWriteError("");
    setSavedFlash(false);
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

  const enterEdit = () => {
    setDraft(content);
    setWriteError("");
    setSavedFlash(false);
    setMode("edit");
  };

  const saveNote = () => {
    if (!selected || !dirty || saving) return;
    setSaving(true);
    setWriteError("");
    void onWrite(selected, draft)
      .then(() => {
        setContent(draft);
        setSavedFlash(true);
      })
      .catch((reason: unknown) => {
        setWriteError(reason instanceof Error ? reason.message : "Не сохранить заметку");
      })
      .finally(() => setSaving(false));
  };

  const applyVaultPath = async (nextPath: string) => {
    const trimmed = nextPath.trim();
    if (!trimmed || vaultSaving) return;
    setVaultSaving(true);
    setVaultError("");
    try {
      await onSetVaultPath(trimmed);
    } catch (reason: unknown) {
      setVaultError(reason instanceof Error ? reason.message : "Не удалось открыть папку");
    } finally {
      setVaultSaving(false);
    }
  };

  const pickVaultFolder = async () => {
    if (vaultSaving) return;
    setVaultError("");
    try {
      const picked = await api.pickObsidianFolder();
      if (!picked) return;
      setVaultDraft(picked);
      await applyVaultPath(picked);
    } catch (reason: unknown) {
      setVaultError(reason instanceof Error ? reason.message : "Не удалось выбрать папку");
    }
  };

  if (!vaultPath.trim()) {
    return (
      <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
        <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <p className="m-0 mb-1.5 text-[13px] text-ink">Выбери папку хранилища Obsidian</p>
          <p className="m-0 text-[12px] leading-[1.55] text-faint">
            Укажи путь к локальной папке vault или выбери её через проводник для инициализации.
          </p>
          <div className="mt-3 flex items-center gap-2">
            <input
              className="min-w-0 flex-1 rounded-xl border border-line bg-panel px-3 py-2 font-mono text-[12px] text-ink outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
              spellCheck={false}
              placeholder={String.raw`C:\Users\...\Obsidian Vault`}
              value={vaultDraft}
              onChange={(event) => {
                setVaultDraft(event.target.value);
                setVaultError("");
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") void applyVaultPath(vaultDraft);
              }}
            />
            <button
              type="button"
              disabled={vaultSaving}
              onClick={() => void pickVaultFolder()}
              className="inline-flex shrink-0 items-center justify-center rounded-[10px] border border-line bg-panel px-3 py-2 text-[12px] text-ink transition-[border-color,background-color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] disabled:opacity-45"
            >
              Выбрать…
            </button>
          </div>
          {vaultError ? <p className="m-0 mt-2 text-[12px] text-warn-soft">{vaultError}</p> : null}
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={!vaultDraft.trim() || vaultSaving}
              onClick={() => void applyVaultPath(vaultDraft)}
              className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] disabled:opacity-45"
            >
              {vaultSaving ? "Открываю…" : "Инициализировать"}
            </button>
            <button
              type="button"
              className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
              onClick={onOpenSettings}
            >
              Настройки
            </button>
          </div>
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
          <button type="button" className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink shrink-0" onClick={() => setSelected(null)}>
            Назад
          </button>
          <div className="min-w-0 flex-1">
            <p className="m-0 truncate text-[13px] tracking-tight text-ink">{note?.name ?? selected}</p>
            <p className="m-0 truncate font-mono text-[11px] text-faint">{selected}</p>
          </div>
          {savedFlash ? (
            <span className="shrink-0 text-[11px] tracking-[0.02em] text-muted">Сохранено</span>
          ) : null}
        </div>
        {!reading && !readError ? (
          <div className="flex flex-wrap items-center gap-2 px-0.5">
            <ModeToggle
              mode={mode}
              onPick={(next) => {
                if (next === "edit") enterEdit();
                else setMode("read");
              }}
            />
            {mode === "edit" ? (
              <button
                type="button"
                className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] shrink-0 disabled:opacity-45"
                disabled={!dirty || saving}
                onClick={saveNote}
              >
                {saving ? "Сохраняю…" : "Сохранить"}
              </button>
            ) : null}
          </div>
        ) : null}
        {writeError ? (
          <p className="m-0 px-1 text-[13px] leading-normal text-muted">{writeError}</p>
        ) : null}
        {reading && <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">Читаю…</p>}
        {readError ? <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">{readError}</p> : null}
        {!reading && !readError && mode === "read" ? (
          content.trim() ? (
            <div className="min-h-0 flex-1 overflow-auto rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] px-4 py-3">
              <Markdown source={content} resolveAsset={resolveAsset} />
            </div>
          ) : (
            <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">Заметка пустая.</p>
          )
        ) : null}
        {!reading && !readError && mode === "edit" ? (
          <textarea
            className="min-h-[220px] w-full flex-1 resize-y rounded-[14px] border border-line bg-surface px-3 py-2.5 font-mono text-[12px] leading-[1.55] text-ink outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
            aria-label="Сырое markdown"
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
          />
        ) : null}
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <div className="flex items-center gap-3">
        <input
          className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
          aria-label="Поиск по заметкам"
          placeholder="Поиск по заметкам"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
        <button type="button" className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] shrink-0" onClick={onRefresh} disabled={busy}>
          Обновить
        </button>
      </div>
      <div className="flex items-baseline justify-between gap-3 px-0.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
        <span className="truncate font-mono" title={vaultPath}>
          {vaultPath}
        </span>
        <span className="shrink-0 text-faint">{visible.length}</span>
      </div>
      {error ? (
        <section className="rounded-[14px] border border-[color-mix(in_srgb,var(--color-warn)_28%,transparent)] bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <p className="m-0 text-[13px] text-muted">{error}</p>
        </section>
      ) : null}
      {busy && notes.length === 0 ? <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">Загрузка…</p> : null}
      {!busy && !error && visible.length === 0 ? (
        <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">{notes.length === 0 ? "В vault нет .md заметок." : "Ничего не нашлось."}</p>
      ) : null}
      <div className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3 !p-1.5">
        {visible.map((note) => (
          <button
            key={note.path}
            type="button"
            className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)]"
            onClick={() => openNote(note.path)}
          >
            <span className="min-w-0 flex-1 truncate text-left">
              <span className="block truncate text-[13px] tracking-tight text-ink">{note.name}</span>
              <span className="mt-0.5 block truncate font-mono text-[11px] text-faint">
                {note.path}
              </span>
            </span>
            <span className="font-mono text-[11px] text-faint shrink-0">{ago(note.modifiedAt)}</span>
          </button>
        ))}
      </div>
    </div>
  );
}

function ModeToggle({
  mode,
  onPick,
}: {
  mode: NoteMode;
  onPick: (mode: NoteMode) => void;
}) {
  return (
    <div className="inline-flex rounded-[10px] border border-line bg-surface p-0.5">
      {(
        [
          ["read", "Чтение"],
          ["edit", "Правка"],
        ] as const
      ).map(([value, label]) => (
        <button
          key={value}
          type="button"
          className="rounded-[8px] border-0 bg-transparent px-2.5 py-1 text-[12px] tracking-[0.01em] text-muted transition-[background-color,color] duration-150 enabled:hover:text-ink aria-selected:bg-[var(--color-hover-strong)] aria-selected:text-ink"
          aria-selected={mode === value}
          onClick={() => onPick(value)}
        >
          {label}
        </button>
      ))}
    </div>
  );
}