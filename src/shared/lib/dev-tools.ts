export function formatJsonText(raw: string, indent = 2): { ok: true; text: string } | { ok: false; error: string } {
  const trimmed = raw.trim();
  if (!trimmed) return { ok: false, error: "Вставь JSON" };
  try {
    const parsed: unknown = JSON.parse(trimmed);
    return { ok: true, text: JSON.stringify(parsed, null, indent) };
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : "Некорректный JSON" };
  }
}

export function minifyJsonText(raw: string): { ok: true; text: string } | { ok: false; error: string } {
  return formatJsonText(raw, 0);
}

export function encodeBase64Utf8(raw: string): string {
  const bytes = new TextEncoder().encode(raw);
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary);
}

export function decodeBase64Utf8(raw: string): { ok: true; text: string } | { ok: false; error: string } {
  const cleaned = raw.trim().replace(/-/g, "+").replace(/_/g, "/");
  if (!cleaned) return { ok: false, error: "Пустая строка" };
  const pad = cleaned.length % 4;
  const padded = pad === 0 ? cleaned : cleaned + "=".repeat(4 - pad);
  try {
    const binary = atob(padded);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i += 1) {
      bytes[i] = binary.charCodeAt(i);
    }
    return { ok: true, text: new TextDecoder("utf-8", { fatal: true }).decode(bytes) };
  } catch {
    return { ok: false, error: "Некорректный Base64" };
  }
}

export type DecodedJwt = {
  header: Record<string, unknown>;
  payload: Record<string, unknown>;
  issuedAt: string | null;
  expiresAt: string | null;
  expired: boolean | null;
};

export function decodeJwtToken(raw: string, nowMs = Date.now()): { ok: true; jwt: DecodedJwt } | { ok: false; error: string } {
  const parts = raw.trim().split(".");
  if (parts.length !== 3 || !parts[0] || !parts[1]) {
    return { ok: false, error: "Нужен формат header.payload.signature" };
  }
  const h = decodeBase64Utf8(parts[0]);
  const p = decodeBase64Utf8(parts[1]);
  if (!h.ok || !p.ok) {
    return { ok: false, error: "Не удалось декодировать Base64Url сегменты JWT" };
  }
  try {
    const header = JSON.parse(h.text) as Record<string, unknown>;
    const payload = JSON.parse(p.text) as Record<string, unknown>;
    const iat = typeof payload.iat === "number" ? new Date(payload.iat * 1000).toISOString() : null;
    const expMs = typeof payload.exp === "number" ? payload.exp * 1000 : null;
    const exp = expMs != null ? new Date(expMs).toISOString() : null;
    const expired = expMs != null ? expMs < nowMs : null;
    return {
      ok: true,
      jwt: {
        header,
        payload,
        issuedAt: iat,
        expiresAt: exp,
        expired,
      },
    };
  } catch {
    return { ok: false, error: "Сегменты JWT не содержат валидный JSON" };
  }
}

export function looksLikeJwt(raw: string): boolean {
  const trimmed = raw.trim();
  const parts = trimmed.split(".");
  return parts.length === 3 && parts[0].startsWith("eyJ") && parts[1].length > 4;
}

export type ParsedTimestamp = {
  unixSec: number;
  unixMs: number;
  isoUtc: string;
  localText: string;
};

export function parseTimestampInput(raw: string): { ok: true; value: ParsedTimestamp } | { ok: false; error: string } {
  const trimmed = raw.trim();
  if (!trimmed) return { ok: false, error: "Введи Unix timestamp или ISO-дату" };
  let ms: number;
  if (/^-?\d+(\.\d+)?$/.test(trimmed)) {
    const num = Number(trimmed);
    if (!Number.isFinite(num)) return { ok: false, error: "Некорректное число" };
    ms = Math.abs(num) < 1e11 ? Math.round(num * 1000) : Math.round(num);
  } else {
    const parsed = Date.parse(trimmed);
    if (!Number.isFinite(parsed)) return { ok: false, error: "Дата не распознана" };
    ms = parsed;
  }
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return { ok: false, error: "Дата вне диапазона" };
  return {
    ok: true,
    value: {
      unixSec: Math.floor(ms / 1000),
      unixMs: ms,
      isoUtc: date.toISOString(),
      localText: date.toLocaleString("ru-RU"),
    },
  };
}

export function generateUuidV4(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  const bytes = new Uint8Array(16);
  if (typeof crypto !== "undefined" && typeof crypto.getRandomValues === "function") {
    crypto.getRandomValues(bytes);
  } else {
    for (let i = 0; i < 16; i += 1) {
      bytes[i] = Math.floor(Math.random() * 256);
    }
  }
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

export function generateHexSecret(byteLength = 24): string {
  const len = Math.max(8, Math.min(64, byteLength));
  const bytes = new Uint8Array(len);
  if (typeof crypto !== "undefined" && typeof crypto.getRandomValues === "function") {
    crypto.getRandomValues(bytes);
  } else {
    for (let i = 0; i < len; i += 1) {
      bytes[i] = Math.floor(Math.random() * 256);
    }
  }
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}
