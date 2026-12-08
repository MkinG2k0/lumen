import { useEffect, useRef, useState, useSyncExternalStore } from "react";

import { api } from "@shared/api";
import { toJpeg } from "@shared/lib/image";
import type { ChatMessage } from "@shared/model/types";
import {
  applyChatTurn,
  getChatStoreSnapshot,
  hydrateChatStore,
  readChatDraft,
  sendChatMessage,
  setChatActiveId,
  setChatError,
  subscribe,
  writeChatDraft,
} from "./store";

const MAX_IMAGES = 4;

function jpegUrl(data: string) {
  return `data:image/jpeg;base64,${data}`;
}

export function ChatView({
  keySaved,
  keyKnown,
  onSettings,
}: {
  keySaved: boolean;
  keyKnown: boolean;
  onSettings: () => void;
}) {
  const store = useSyncExternalStore(subscribe, getChatStoreSnapshot, getChatStoreSnapshot);
  const [text, setText] = useState(() => readChatDraft().text);
  const [images, setImages] = useState<string[]>(() => readChatDraft().images ?? []);
  const [localError, setLocalError] = useState("");
  const scroller = useRef<HTMLDivElement>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const fieldRef = useRef<HTMLTextAreaElement>(null);
  const { chats, activeId, pending, error: storeError } = store;
  const active = chats.find((chat) => chat.id === activeId) ?? chats[0];
  const busy = pending != null;
  const error = localError || storeError;

  useEffect(() => {
    void hydrateChatStore();
  }, []);

  useEffect(() => {
    writeChatDraft({ text, images });
  }, [text, images]);

  useEffect(() => {
    if (!storeError) return;
    const draft = readChatDraft();
    setText(draft.text);
    setImages(draft.images ?? []);
  }, [storeError]);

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
        setLocalError(next.length >= MAX_IMAGES ? "Дальше четырёх фото не берём" : "");
      } catch {
        setImages(next);
        setLocalError("Фото не прочиталось");
      }
    })();
  };

  const send = () => {
    const body = text.trim();
    if ((!body && images.length === 0) || busy || !active) return;
    const sent = images;
    const chatId = active.id;
    setText("");
    setImages([]);
    setLocalError("");
    void (async () => {
      requestAnimationFrame(() => {
        fieldRef.current?.focus();
        void api.focusWindow();
      });
      await sendChatMessage(chatId, body, sent);
      requestAnimationFrame(() => fieldRef.current?.focus());
    })();
  };

  const create = () => {
    void api
      .chatNew()
      .then((turn) => applyChatTurn(turn))
      .catch((reason: unknown) => {
        setChatError(reason instanceof Error ? reason.message : "Чат не создался");
      });
  };

  const remove = (id: string) => {
    void api
      .chatDelete(id)
      .then((turn) => applyChatTurn(turn))
      .catch((reason: unknown) => {
        setChatError(reason instanceof Error ? reason.message : "Чат не удалился");
      });
  };

  const shownPending = pending?.chatId === active?.id ? pending : null;

  return (
    <div className="flex h-full min-h-0 flex-col gap-2">
      <div className="flex items-center gap-1 overflow-x-auto pb-0.5">
        <button
          className="inline-flex shrink-0 items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
          onClick={create}
        >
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
              onClick={() => setChatActiveId(chat.id)}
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
      <div ref={scroller} className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto -mx-1.5 pb-2 pt-0.5">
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
        {shownPending && <p className="px-1 py-1 font-mono text-[11px] text-faint">думает…</p>}
      </div>
      {keyKnown && !keySaved && (
        <button
          className="inline-flex items-center justify-center gap-1.5 self-start rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
          onClick={onSettings}
        >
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
        className="min-h-16 w-full resize-none rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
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
        <button
          className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
          disabled={busy}
          onClick={() => fileRef.current?.click()}
        >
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
    <article
      className={
        mine
          ? "rounded-[14px] border border-[color-mix(in_srgb,var(--color-signal)_50%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_22%,var(--color-surface))] px-3 py-2.5 shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--color-signal)_18%,transparent)]"
          : "rounded-[14px] border border-line bg-surface px-3 py-2.5"
      }
    >
      <p className={`m-0 mb-1 font-mono text-[11px] ${mine ? "text-signal" : "text-faint"}`}>{mine ? "ты" : "grok"}</p>
      {message.images.length > 0 && (
        <div className="mt-1 flex flex-wrap gap-1">
          {message.images.map((image, index) => (
            <img key={index} alt="фото" src={jpegUrl(image)} className="max-h-28 rounded-lg" />
          ))}
        </div>
      )}
      {message.text && (
        <p className="m-0 whitespace-pre-wrap text-[13px] leading-relaxed text-ink">{message.text}</p>
      )}
    </article>
  );
}