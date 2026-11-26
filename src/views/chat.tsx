import { useEffect, useRef, useState } from "react";

import { api } from "../api";
import { toJpeg } from "../lib/image";
import type { ChatMessage, ChatThread } from "../types";

const MAX_IMAGES = 4;

function jpegUrl(data: string) {
  return `data:image/jpeg;base64,${data}`;
}

type Pending = { chatId: string; text: string; images: string[] };

export function ChatView({
  keySaved,
  keyKnown,
  onSettings,
}: {
  keySaved: boolean;
  keyKnown: boolean;
  onSettings: () => void;
}) {
  const [chats, setChats] = useState<ChatThread[]>([]);
  const [activeId, setActiveId] = useState("");
  const [text, setText] = useState("");
  const [images, setImages] = useState<string[]>([]);
  const [pending, setPending] = useState<Pending | null>(null);
  const [error, setError] = useState("");
  const scroller = useRef<HTMLDivElement>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const fieldRef = useRef<HTMLTextAreaElement>(null);
  const active = chats.find((chat) => chat.id === activeId) ?? chats[0];
  const busy = pending != null;

  useEffect(() => {
    void api
      .chats()
      .then((list) => {
        setChats(list);
        setActiveId((current) => current || list[0]?.id || "");
      })
      .catch((reason: unknown) => {
        setError(reason instanceof Error ? reason.message : "Чаты не прочитались");
      });
  }, []);

  useEffect(() => {
    const node = scroller.current;
    if (node) node.scrollTop = node.scrollHeight;
  }, [active?.id, active?.messages.length, pending]);

  const addFiles = (files: File[]) => {
    void (async () => {
      const next = [...images];
      try {
        for (const file of files) {
          if (next.length >= MAX_IMAGES) break;
          if (!file.type.startsWith("image/")) continue;
          next.push(await toJpeg(file));
        }
        setImages(next);
        setError(next.length >= MAX_IMAGES ? "Дальше четырёх фото не берём" : "");
      } catch {
        setImages(next);
        setError("Фото не прочиталось");
      }
    })();
  };

  const send = () => {
    const body = text.trim();
    if ((!body && images.length === 0) || busy || !active) return;
    const sent = images;
    const chatId = active.id;
    void (async () => {
      await api.holdDismiss(true);
      setPending({ chatId, text: body, images: sent });
      setText("");
      setImages([]);
      setError("");
      // readOnly вместо disabled — иначе фокус уходит, окно ловит blur и клики «проваливаются» назад
      requestAnimationFrame(() => {
        fieldRef.current?.focus();
        void api.focusWindow();
      });
      try {
        const turn = await api.chatSend(chatId, body, sent);
        setChats(turn.chats);
        setActiveId((current) => (turn.chats.some((chat) => chat.id === current) ? current : turn.activeId));
      } catch (reason: unknown) {
        setText(body);
        setImages(sent);
        setError(reason instanceof Error ? reason.message : "Не отправилось");
      } finally {
        setPending(null);
        await api.holdDismiss(false);
        requestAnimationFrame(() => fieldRef.current?.focus());
      }
    })();
  };

  const create = () => {
    void api
      .chatNew()
      .then((turn) => {
        setChats(turn.chats);
        setActiveId(turn.activeId);
        setError("");
      })
      .catch((reason: unknown) => {
        setError(reason instanceof Error ? reason.message : "Чат не создался");
      });
  };

  const remove = (id: string) => {
    void api
      .chatDelete(id)
      .then((turn) => {
        setChats(turn.chats);
        setActiveId(turn.activeId);
        setError("");
      })
      .catch((reason: unknown) => {
        setError(reason instanceof Error ? reason.message : "Чат не удалился");
      });
  };

  const shownPending = pending?.chatId === active?.id ? pending : null;

  return (
    <div className="flex h-full min-h-0 flex-col gap-2">
      <div className="flex items-center gap-1 overflow-x-auto pb-0.5">
        <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink shrink-0" onClick={create}>
          новый
        </button>
        {chats.map((chat) => {
          const on = chat.id === active?.id;
          return (
            <button
              key={chat.id}
              className="inline-flex max-w-36 shrink-0 items-center gap-1 rounded-full border border-transparent bg-transparent px-2.5 py-[5px] text-[12px] text-muted aria-[current=true]:border-line aria-[current=true]:bg-white/[0.06] aria-[current=true]:text-ink"
              title={chat.title}
              aria-current={on ? "true" : undefined}
              onClick={() => setActiveId(chat.id)}
            >
              <span className="truncate">{chat.title}</span>
              {on && (
                <span
                  className="text-faint"
                  aria-label="Удалить чат"
                  onClick={(event) => {
                    event.stopPropagation();
                    remove(chat.id);
                  }}
                >
                  ×
                </span>
              )}
            </button>
          );
        })}
      </div>
      <div ref={scroller} className="flex flex-col gap-2 pt-0.5 pb-2 min-h-0 flex-1 overflow-auto pr-1">
        {active && active.messages.length === 0 && !shownPending && (
          <div className="rounded-[14px] border border-line bg-[color-mix(in_srgb,var(--color-void)_70%,var(--color-surface))] p-3">
            <p className="m-0 text-[12px] leading-[1.55] text-faint">
              Напиши или вставь фото. Enter отправляет, Shift+Enter переносит строку.
            </p>
          </div>
        )}
        {active?.messages.map((message) => (
          <Message key={message.id} message={message} />
        ))}
        {shownPending && (
          <Message
            message={{
              id: "pending",
              role: "user",
              text: shownPending.text,
              images: shownPending.images,
              createdAt: Date.now(),
            }}
          />
        )}
        {shownPending && <p className="font-mono text-[11px] text-faint px-1 py-1">думает…</p>}
      </div>
      {keyKnown && !keySaved && (
        <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] self-start" onClick={onSettings}>
          Нужен ключ Grok в настройках
        </button>
      )}
      {images.length > 0 && (
        <div className="flex gap-2">
          {images.map((image, index) => (
            <button
              key={`${index}-${image.slice(0, 12)}`}
              className="relative"
              title="Убрать фото"
              onClick={() => setImages((current) => current.filter((_, item) => item !== index))}
            >
              <img alt="" src={jpegUrl(image)} className="h-12 w-12 rounded-lg object-cover" />
            </button>
          ))}
        </div>
      )}
      <textarea
        ref={fieldRef}
        className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] min-h-16 resize-none"
        placeholder="Сообщение"
        value={text}
        readOnly={busy}
        autoFocus
        onChange={(event) => setText(event.target.value)}
        onPaste={(event) => {
          if (busy) return;
          const files = [...event.clipboardData.files].filter((file) => file.type.startsWith("image/"));
          if (files.length === 0) return;
          event.preventDefault();
          addFiles(files);
        }}
        onKeyDown={(event) => {
          if (busy) {
            event.preventDefault();
            return;
          }
          if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
            event.preventDefault();
            send();
          }
        }}
      />
      <div className="flex items-center gap-2">
        <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink" disabled={busy} onClick={() => fileRef.current?.click()}>
          Фото
        </button>
        <button
          className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
          disabled={busy || (!text.trim() && images.length === 0)}
          onClick={send}
        >
          Отправить
        </button>
        {error && (
          <span className="truncate text-[12px] text-muted" title={error}>
            {error}
          </span>
        )}
      </div>
      <input
        ref={fileRef}
        className="hidden"
        type="file"
        accept="image/*"
        multiple
        onChange={(event) => {
          const files = [...(event.target.files ?? [])];
          event.target.value = "";
          addFiles(files);
        }}
      />
    </div>
  );
}

function Message({ message }: { message: ChatMessage }) {
  const mine = message.role === "user";
  return (
    <article className={mine ? "rounded-[14px] border border-[color-mix(in_srgb,var(--color-ink)_12%,var(--color-line))] bg-[linear-gradient(180deg,var(--color-sheen),transparent_50%),var(--color-glyph)] px-3 py-2.5" : "rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_50%),var(--color-surface)] px-3 py-2.5"}>
      <p className="m-0 mb-1 font-mono text-[11px] text-faint">{mine ? "ты" : "grok"}</p>
      {message.images.length > 0 && (
        <div className="mt-1 flex flex-wrap gap-1">
          {message.images.map((image, index) => (
            <img key={index} alt="фото" src={jpegUrl(image)} className="max-h-28 rounded-lg" />
          ))}
        </div>
      )}
      {message.text && (
        <p className="m-0 text-[13px] leading-relaxed whitespace-pre-wrap text-ink">{message.text}</p>
      )}
    </article>
  );
}
