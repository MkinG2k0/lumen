import { api } from "@shared/api";
import type { ChatThread, ChatTurn } from "@shared/model/types";

export const CHAT_DRAFT_KEY = "lumen.chat.draft";

export type ChatDraft = { text: string; images?: string[] };

type Pending = { chatId: string; text: string; images: string[] };

export type ChatStoreState = {
  chats: ChatThread[];
  activeId: string;
  pending: Pending | null;
  error: string;
};

let state: ChatStoreState = {
  chats: [],
  activeId: "",
  pending: null,
  error: "",
};

const listeners = new Set<() => void>();

function emit() {
  listeners.forEach((listener) => listener());
}

function patch(partial: Partial<ChatStoreState>) {
  state = { ...state, ...partial };
  emit();
}

export function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function getChatStoreSnapshot(): ChatStoreState {
  return state;
}

export function readChatDraft(): ChatDraft {
  try {
    const raw = localStorage.getItem(CHAT_DRAFT_KEY);
    if (!raw) return { text: "" };
    const parsed = JSON.parse(raw) as ChatDraft;
    return {
      text: typeof parsed.text === "string" ? parsed.text : "",
      images: Array.isArray(parsed.images) ? parsed.images : [],
    };
  } catch {
    return { text: "" };
  }
}

export function writeChatDraft(draft: ChatDraft) {
  if (!draft.text.trim() && (draft.images?.length ?? 0) === 0) {
    localStorage.removeItem(CHAT_DRAFT_KEY);
    return;
  }
  localStorage.setItem(CHAT_DRAFT_KEY, JSON.stringify(draft));
}

export function clearChatDraft() {
  localStorage.removeItem(CHAT_DRAFT_KEY);
}

function mergeChatThreads(fromApi: ChatThread[], fromStore: ChatThread[]): ChatThread[] {
  if (fromStore.length === 0) return fromApi;
  const byId = new Map(fromApi.map((thread) => [thread.id, thread]));
  for (const local of fromStore) {
    const remote = byId.get(local.id);
    if (!remote) {
      byId.set(local.id, local);
      continue;
    }
    const fresher =
      local.messages.length > remote.messages.length ||
      (local.messages.length === remote.messages.length && local.updatedAt >= remote.updatedAt)
        ? local
        : remote;
    byId.set(local.id, fresher);
  }
  const ordered: ChatThread[] = [];
  const seen = new Set<string>();
  for (const thread of fromApi) {
    const merged = byId.get(thread.id);
    if (merged) {
      ordered.push(merged);
      seen.add(thread.id);
    }
  }
  for (const local of fromStore) {
    if (!seen.has(local.id)) ordered.push(local);
  }
  return ordered;
}

let hydrateSeq = 0;

export async function hydrateChatStore() {
  const seq = ++hydrateSeq;
  try {
    const list = await api.chats();
    if (seq !== hydrateSeq) return;
    patch({
      chats: mergeChatThreads(list, state.chats),
      activeId: state.activeId || list[0]?.id || "",
      error: "",
    });
  } catch (reason: unknown) {
    if (seq !== hydrateSeq) return;
    patch({
      error: reason instanceof Error ? reason.message : "Чаты не прочитались",
    });
  }
}

export function setChatActiveId(id: string) {
  patch({ activeId: id });
}

export function applyChatTurn(turn: ChatTurn) {
  patch({
    chats: turn.chats,
    activeId: turn.activeId,
    error: "",
  });
}

export function setChatError(message: string) {
  patch({ error: message });
}

export async function sendChatMessage(chatId: string, body: string, images: string[]) {
  clearChatDraft();
  patch({ pending: { chatId, text: body, images }, error: "" });
  await api.holdDismiss(true);
  try {
    const turn = await api.chatSend(chatId, body, images);
    patch({
      chats: turn.chats,
      activeId: state.activeId && turn.chats.some((chat) => chat.id === state.activeId) ? state.activeId : turn.activeId,
      pending: null,
      error: "",
    });
  } catch (reason: unknown) {
    writeChatDraft({ text: body, images });
    patch({
      pending: null,
      error: reason instanceof Error ? reason.message : "Не отправилось",
    });
  } finally {
    await api.holdDismiss(false);
  }
}