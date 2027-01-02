import { useEffect, useMemo, useState } from "react";

import { modeAllowed, type Features } from "@entities/feature";
import { evaluateExpression } from "@shared/lib/math";
import type { Mode } from "@shared/model/types";

type Command = { title: string; hint: string; mode: Mode };

const COMMANDS: Command[] = [
  { title: "Панель", hint: "все включённые фичи", mode: "hub" },
  { title: "Чат", hint: "ИИ и фото", mode: "chat" },
  { title: "Буфер", hint: "история · Alt+V попап", mode: "clipboard" },
  { title: "Нагрузка", hint: "процессор и память", mode: "load" },
  { title: "Датчики", hint: "температуры, вольтаж, частоты (мин/макс)", mode: "sensors" },
  { title: "Вентиляторы", hint: "кривые, обороты и калибровка", mode: "fans" },
  { title: "Подсветка", hint: "2D-холст, эффекты и OpenRGB", mode: "rgb" },
  { title: "Амбилайт", hint: "лента Adalight, конструктор и цвета", mode: "ambilight" },
  { title: "Оверлей", hint: "FPS, фреймтайм и конструктор сцен поверх игр", mode: "hud" },
  { title: "Устройства", hint: "заряд мыши и наушников", mode: "devices" },
  { title: "ИБП", hint: "сеть, батарея, нагрузка", mode: "ups" },
  { title: "Климат", hint: "кондиционер · в разработке", mode: "climate" },
  { title: "Время намаза", hint: "расписание и напоминания", mode: "prayer" },
  { title: "Погода", hint: "сегодня по часам, УФ, дождь и неделя", mode: "weather" },
  { title: "Телефон", hint: "несколько устройств, фото, заряд и файлы", mode: "phone" },
  { title: "Экран телефона", hint: "второй экран по Wi-Fi · FPS, ПК, медиа и конструктор", mode: "phone_panel" },
  { title: "Аудио", hint: "выход и громкость · Alt+A попап", mode: "audio" },
  { title: "Медиа", hint: "плеер, перемотка и громкость", mode: "media" },
  { title: "Диспетчер", hint: "node и порты", mode: "dispatcher" },
  { title: "Перевести текст", hint: "язык", mode: "translate" },
  { title: "Снять область", hint: "текст с экрана", mode: "capture" },
  { title: "Заметки", hint: "короткие", mode: "notes" },
  { title: "Obsidian", hint: "локальный vault", mode: "obsidian" },
  { title: "Таймер, единицы", hint: "инструменты", mode: "tools" },
  { title: "Debug", hint: "память, процессы, логи", mode: "debug" },
  { title: "Тулбар", hint: "свой тулбар и меню Пуск", mode: "taskbar" },
  { title: "Панель", hint: "экран на столе", mode: "panel" },
  { title: "Зоны", hint: "плавное перемещение окон · Win+стрелки", mode: "zones" },
  { title: "Магазин расширений", hint: "установка и управление фичами", mode: "store" },
];

type Row = { key: string; title: string; hint: string; run: () => void };

function toolTitle(features: Features) {
  return [features.timer ? "Таймер" : "", features.units ? "Единицы" : ""]
    .filter((item) => item.length > 0)
    .join(", ");
}

type Props = {
  features: Features;
  onMode: (mode: Mode) => void;
  onCopy: (text: string) => void;
};

export function HomeView({ features, onMode, onCopy }: Props) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);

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
    return list;
  }, [features, onCopy, onMode, query]);

  useEffect(() => {
    setActive(0);
  }, [query]);

  const selected = Math.min(active, Math.max(rows.length - 1, 0));

  return (
    <div className="flex h-full flex-col gap-3">
      <input
        className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
        autoFocus
        aria-label="Команда"
        placeholder="Команда или выражение"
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
      <div className="flex items-baseline justify-between gap-3 px-0.5 pb-0.5 text-[11px] tracking-[0.01em] text-muted">
        <span>{query.trim() ? "результаты" : "команды"}</span>
        <span className="text-faint">{rows.length}</span>
      </div>
      <div className="flex flex-col gap-0.5">
        {rows.length === 0 && (
          <p className="px-1 pt-[22px] pb-2 text-[13px] leading-normal text-muted">
            Ничего не нашлось.
          </p>
        )}
        {rows.map((row, index) => (
          <button
            key={row.key}
            className="lumen-cmd-row flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)]"
            aria-selected={index === selected}
            onMouseEnter={() => setActive(index)}
            onClick={row.run}
          >
            <span className="truncate text-[13px] tracking-tight text-ink">{row.title}</span>
            <span className="font-mono text-[11px] text-faint truncate">{row.hint}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
