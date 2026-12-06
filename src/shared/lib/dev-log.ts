import { api, desktop } from "@shared/api";

/** Строка в `lumen.log` рядом с exe. И в dev, и в собранном приложении. */
export function devLog(message: string) {
  if (!desktop()) return;
  const line = message.slice(0, 400);
  void api.debugLog("debug", line).catch(() => undefined);
}
