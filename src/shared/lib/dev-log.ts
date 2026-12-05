import { api, desktop } from "@shared/api";

/** Строка в консоль и в `lumen.log` рядом с exe. И в dev, и в собранном приложении. */
export function devLog(message: string) {
  const line = message.slice(0, 400);
  console.debug(`[lumen] ${line}`);
  if (!desktop()) return;
  void api.debugLog("debug", line).catch(() => undefined);
}
