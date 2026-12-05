import { invoke } from "@tauri-apps/api/core";

import { isString } from "@shared/lib/guards";

export function desktop(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw new Error(isString(error) ? error : "Команда не выполнилась");
  }
}
