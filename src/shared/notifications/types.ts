import type { NotificationPosition } from "@shared/model/types";

export type NoticeTone = "info" | "success" | "warning" | "error";

export type NoticeOptions = {
  /** Источник/модуль уведомления, например «Скриншот», «Буфер», «Устройства». */
  source?: string;
  /** Переопределение длительности показа (мс). Если не задано — берётся из настроек. */
  durationMs?: number;
  /** Приоритетное уведомление: держится поверх обычных, выделяется визуально и показывается дольше. */
  priority?: boolean;
};

export type NoticeInput = NoticeOptions & {
  title: string;
  body?: string;
  tone?: NoticeTone;
};

export type NoticePayload = {
  id: number;
  title: string;
  body: string;
  tone: NoticeTone;
  source?: string | null;
  priority?: boolean;
  durationMs: number;
  position: NotificationPosition;
  showProgress: boolean;
  compact: boolean;
  sound: boolean;
};

export type NoticeStackPayload = {
  items: NoticePayload[];
  expanded: boolean;
  position: NotificationPosition;
  compact: boolean;
  soundId?: number | null;
};
