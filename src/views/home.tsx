import { useEffect, useMemo, useState } from "react";

import { evaluateExpression } from "../lib/math";
import { modeAllowed, type Features, type Mode, type Snippet } from "../types";

type Command = { title: string; hint: string; mode: Mode };

const COMMANDS: Command[] = [
  { title: "Чат", hint: "grok и фото", mode: "chat" },
  { title: "Буфер", hint: "Alt+V", mode: "clipboard" },
  { title: "Нагрузка", hint: "процессор и память", mode: "load" },
  { title: "Перевести текст", hint: "язык", mode: "translate" },
  { title: "Снять область", hint: "текст с экрана", mode: "capture" },
  { title: "Заметки", hint: "короткие", mode: "notes" },
  { title: "Таймер, пипетка, единицы", hint: "инструменты", mode: "tools" },
  { title: "Лимиты Cursor", hint: "план и расход", mode: "cursor" },
  { title: "Панель", hint: "экран на столе", mode: "panel" },
];

type Row =
  | { key: string; title: string; hint: string; run: () => void }
  | { key: string; title: string; hint: string; run: () => void };

function toolTitle(features: Features) {
  return [features.timer ? "Таймер" : "", features.dropper ? "Пипетка" : "", features.units ? "Единицы" : ""]
    .filter((item) => item.length > 0)
    .join(", ");
}

type Props = {
  snippets: Snippet[];
  features: Features;
  onMode: (mode: Mode) => void;
  onCopy: (text: string) => void;
  onCreateSnippet: (title: string, body: string) => Promise<void>;
};

export function Home({ snippets, features, onMode, onCopy, onCreateSnippet }: Props) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const [openForm, setOpenForm] = useState(false);
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");

  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list: Row[] = [];
    const math = evaluateExpression(query);
    if (math != null) {
      list.push({
        key: "math",
        title: String(math),
        hint: "копировать",
        run: () => onCopy(String(math)),
      });
    }
    for (const command of COMMANDS) {
      if (!modeAllowed(command.mode, features)) continue;
      const title = command.mode === "tools" ? toolTitle(features) : command.title;
      if (!q || title.toLowerCase().includes(q) || command.hint.toLowerCase().includes(q)) {
        list.push({
          key: command.mode,
          title,
          hint: command.hint,
          run: () => onMode(command.mode),
        });
      }
    }
    if (!features.snippets) return list;
    for (const snippet of snippets) {
      if (!q || snippet.title.toLowerCase().includes(q) || snippet.body.toLowerCase().includes(q)) {
        list.push({
          key: snippet.id,
          title: snippet.title,
          hint: snippet.body.replace(/\s+/g, " ").slice(0, 42),
          run: () => onCopy(snippet.body),
        });
      }
    }
    return list;
  }, [features, onCopy, onMode, query, snippets]);

  useEffect(() => {
    setActive(0);
  }, [query]);

  const selected = Math.min(active, Math.max(rows.length - 1, 0));

  return (
    <div className="flex h-full flex-col gap-3">
      <input
        className="field"
        autoFocus
        aria-label="Команда"
        placeholder="Команда, выражение или сниппет"
        value={query}
        onChange={(event) => setQuery(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "ArrowDown") {
            event.preventDefault();
            setActive((value) => Math.min(value + 1, rows.length - 1));
          } else if (event.key === "ArrowUp") {
            event.preventDefault();
            setActive((value) => Math.max(value - 1, 0));
          } else if (event.key === "Enter" && rows[selected]) {
            event.preventDefault();
            rows[selected].run();
          }
        }}
      />
      <div className="flex flex-col">
        {rows.length === 0 && <p className="px-2 text-[13px] text-muted">Ничего не нашлось.</p>}
        {rows.map((row, index) => (
          <button
            key={row.key}
            className="row"
            aria-selected={index === selected}
            onMouseEnter={() => setActive(index)}
            onClick={row.run}
          >
            <span className="truncate text-[13px]">{row.title}</span>
            <span className="hint truncate">{row.hint}</span>
          </button>
        ))}
      </div>
      <div className="mt-auto pt-2">
        {features.snippets && openForm ? (
          <form
            className="flex flex-col gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              void onCreateSnippet(title, body).then(() => {
                setTitle("");
                setBody("");
                setOpenForm(false);
              });
            }}
          >
            <input className="field" placeholder="Название" value={title} onChange={(event) => setTitle(event.target.value)} />
            <textarea className="field min-h-16 resize-none" placeholder="Текст сниппета" value={body} onChange={(event) => setBody(event.target.value)} />
            <div className="flex gap-3">
              <button className="quiet" type="submit">
                Сохранить
              </button>
              <button className="quiet" type="button" onClick={() => setOpenForm(false)}>
                Отмена
              </button>
            </div>
          </form>
        ) : features.snippets ? (
          <button className="quiet" onClick={() => setOpenForm(true)}>
            Новый сниппет
          </button>
        ) : null}
      </div>
    </div>
  );
}
