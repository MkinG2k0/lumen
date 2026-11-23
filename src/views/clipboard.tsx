import { useMemo, useState } from "react";

import { ExpandIcon, PinIcon, TrashIcon } from "../icons";
import { ago } from "../lib/format";
import type { Clip } from "../types";

type Props = {
  clips: Clip[];
  onCopy: (id: string) => void;
  onPin: (id: string) => void;
  onRemove: (id: string) => void;
  onClear: () => void;
};

export function ClipboardView({ clips, onCopy, onPin, onRemove, onClear }: Props) {
  const [query, setQuery] = useState("");
  const [openId, setOpenId] = useState<string | null>(null);
  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return clips;
    return clips.filter((clip) => {
      if (clip.kind === "image") return "изображение снимок".includes(q) || q.length < 2;
      return (clip.text ?? "").toLowerCase().includes(q);
    });
  }, [clips, query]);

  return (
    <div className="flex h-full flex-col gap-2">
      <div className="flex items-center gap-3">
        <input
          className="field"
          aria-label="Поиск по буферу"
          placeholder="Поиск по буферу"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
        <button
          className="icon-btn shrink-0"
          title="Очистить"
          aria-label="Очистить"
          onClick={onClear}
          disabled={clips.every((clip) => clip.pinned)}
        >
          <TrashIcon />
        </button>
      </div>
      {visible.length === 0 && (
        <p className="px-1 pt-6 text-[13px] leading-relaxed text-muted">
          {clips.length === 0
            ? "Скопируйте текст или картинку. История появится здесь."
            : "В истории нет такой записи."}
        </p>
      )}
      <div>
        {visible.map((clip) => (
          <article key={clip.id} className={clip.id === openId ? "clip open" : "clip"}>
            <button className="block w-full text-left" onClick={() => onCopy(clip.id)}>
              {clip.kind === "image" && clip.thumb ? (
                <img src={clip.thumb} alt="Снимок из буфера" className="max-h-36 w-full rounded-lg object-contain" draggable={false} />
              ) : (
                <p>{clip.text}</p>
              )}
            </button>
            <div className="mt-2 flex items-center gap-1">
              <span className="hint">{ago(clip.createdAt)}</span>
              <span className="ml-auto flex items-center">
                {clip.kind !== "image" && (
                  <button
                    className="icon-btn"
                    title={openId === clip.id ? "Свернуть" : "Весь текст"}
                    aria-label={openId === clip.id ? "Свернуть" : "Весь текст"}
                    onClick={() => setOpenId((value) => (value === clip.id ? null : clip.id))}
                  >
                    <ExpandIcon open={openId === clip.id} />
                  </button>
                )}
                <button
                  className="icon-btn"
                  title={clip.pinned ? "Открепить" : "Закрепить"}
                  aria-label={clip.pinned ? "Открепить" : "Закрепить"}
                  aria-pressed={clip.pinned}
                  onClick={() => onPin(clip.id)}
                >
                  <PinIcon filled={clip.pinned} />
                </button>
                <button className="icon-btn" title="Удалить" aria-label="Удалить" onClick={() => onRemove(clip.id)}>
                  <TrashIcon />
                </button>
              </span>
            </div>
          </article>
        ))}
      </div>
    </div>
  );
}
