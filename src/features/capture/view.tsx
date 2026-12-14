import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import { ago, formatBytes } from "@shared/lib/format";
import { formatHotkey, resolveHotkey, type Hotkeys } from "@shared/lib/hotkeys";
import { notify } from "@shared/notifications";
import type { OcrResult, ScreenshotHistory, ScreenshotItem } from "@shared/model/types";

type Props = {
  hotkeys: Hotkeys;
  screenshotDir: string;
  canTranslate: boolean;
  onTranslate: (text: string) => void;
  onCopyText: (text: string) => void;
  onOpenSettings: () => void;
};

export function CaptureView({
  hotkeys,
  screenshotDir,
  canTranslate,
  onTranslate,
  onCopyText,
  onOpenSettings,
}: Props) {
  const [history, setHistory] = useState<ScreenshotHistory | null>(null);
  const [loading, setLoading] = useState(true);
  const [starting, setStarting] = useState(false);
  const [busyPath, setBusyPath] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [ocr, setOcr] = useState<OcrResult | null>(null);

  const [lightboxIndex, setLightboxIndex] = useState<number | null>(null);
  const [lightboxSrc, setLightboxSrc] = useState<string>("");
  const [lightboxLoading, setLightboxLoading] = useState(false);

  const hotkey = resolveHotkey(hotkeys, "capture.region");
  const hotkeyText = hotkey ? formatHotkey(hotkey) : "";

  const refresh = useCallback(async () => {
    try {
      const next = await api.screenshotList(60);
      setHistory(next);
      setError("");
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "Не удалось загрузить историю");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh, screenshotDir]);

  useEffect(() => {
    if (!desktop()) return;
    const subs = [
      listen("screenshot-history-changed", () => {
        void refresh();
      }),
      listen<OcrResult>("screenshot-ocr-result", (event) => {
        if (event.payload) setOcr(event.payload);
      }),
    ];
    return () => {
      void Promise.all(subs).then((stops) => stops.forEach((stop) => stop()));
    };
  }, [refresh]);

  const items = history?.items ?? [];
  const activeItem: ScreenshotItem | null =
    lightboxIndex !== null && lightboxIndex >= 0 && lightboxIndex < items.length
      ? items[lightboxIndex]
      : null;

  useEffect(() => {
    if (!activeItem) {
      setLightboxSrc("");
      return;
    }
    let alive = true;
    setLightboxLoading(true);
    setLightboxSrc(activeItem.thumb);
    void api
      .screenshotRead(activeItem.path)
      .then((src) => {
        if (alive && src) setLightboxSrc(src);
      })
      .catch(() => undefined)
      .finally(() => {
        if (alive) setLightboxLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [activeItem]);

  useEffect(() => {
    if (lightboxIndex === null) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        setLightboxIndex(null);
      } else if (event.key === "ArrowLeft") {
        event.preventDefault();
        setLightboxIndex((idx) => (idx !== null && idx > 0 ? idx - 1 : idx));
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        setLightboxIndex((idx) => (idx !== null && idx < items.length - 1 ? idx + 1 : idx));
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [items.length, lightboxIndex]);

  const handleStartCapture = () => {
    if (starting) return;
    setStarting(true);
    setError("");
    void api
      .screenshotBegin()
      .catch((reason: unknown) => {
        setError(reason instanceof Error ? reason.message : "Не удалось запустить скриншот");
      })
      .finally(() => setStarting(false));
  };

  const handleCopyImage = (item: ScreenshotItem) => {
    setBusyPath(item.path);
    void api
      .screenshotCopyFile(item.path)
      .then(() => notify.success("Скриншот скопирован", item.name, { source: "Скриншот" }))
      .catch((reason: unknown) => {
        notify.fromError(reason, "Не удалось скопировать", { source: "Скриншот" });
      })
      .finally(() => setBusyPath(null));
  };

  const handleOcrFile = (item: ScreenshotItem) => {
    setBusyPath(item.path);
    void api
      .screenshotOcrFile(item.path)
      .then((result) => {
        setOcr(result);
        if (result.error && !result.text) {
          notify.error("OCR не удался", result.error, { source: "Скриншот" });
        }
      })
      .catch((reason: unknown) => {
        notify.fromError(reason, "OCR не удался", { source: "Скриншот" });
      })
      .finally(() => setBusyPath(null));
  };

  const handleRevealFile = (item: ScreenshotItem) => {
    void api.screenshotOpenFile(item.path, true).catch((reason: unknown) => {
      notify.fromError(reason, "Не удалось открыть файл", { source: "Скриншот" });
    });
  };

  const handleDeleteFile = (item: ScreenshotItem) => {
    setBusyPath(item.path);
    void api
      .screenshotDeleteFile(item.path)
      .then(() => {
        if (activeItem?.path === item.path) setLightboxIndex(null);
        void refresh();
      })
      .catch((reason: unknown) => {
        notify.fromError(reason, "Не удалось удалить", { source: "Скриншот" });
      })
      .finally(() => setBusyPath(null));
  };

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-2">
      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <button
            type="button"
            disabled={starting}
            onClick={handleStartCapture}
            className="inline-flex items-center justify-center gap-2 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
          >
            <span>{starting ? "Готовлю экран…" : "Снять скриншот"}</span>
            {hotkeyText ? (
              <span className="rounded-md border border-line bg-panel/70 px-1.5 py-0.5 font-mono text-[10px] text-muted">
                {hotkeyText}
              </span>
            ) : null}
          </button>

          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() =>
                void api.screenshotOpenDir().catch((reason: unknown) => {
                  notify.fromError(reason, "Не удалось открыть папку", { source: "Скриншот" });
                })
              }
              className="inline-flex items-center justify-center rounded-[10px] border border-transparent bg-transparent px-2.5 py-[6px] text-[12px] text-muted transition-[background-color,color] duration-150 hover:bg-[var(--color-hover)] hover:text-ink"
            >
              Папка
            </button>
            <button
              type="button"
              onClick={onOpenSettings}
              className="inline-flex items-center justify-center rounded-[10px] border border-transparent bg-transparent px-2.5 py-[6px] text-[12px] text-muted transition-[background-color,color] duration-150 hover:bg-[var(--color-hover)] hover:text-ink"
            >
              Настройки
            </button>
          </div>
        </div>

        <div className="mt-2.5 flex items-center justify-between gap-2 text-[11px] text-faint">
          <span className="shrink-0">
            {history ? `${history.total} снимков` : loading ? "Загрузка…" : "0 снимков"}
          </span>
          {history?.dir ? (
            <button
              type="button"
              title={history.dir}
              onClick={() => void api.screenshotOpenDir().catch(() => undefined)}
              className="min-w-0 truncate border-0 bg-transparent p-0 text-right font-mono text-[11px] text-faint transition-colors hover:text-muted"
            >
              {history.dir}
            </button>
          ) : null}
        </div>
      </section>

      {error && (
        <section className="rounded-[14px] border border-[color-mix(in_srgb,var(--color-warn)_28%,transparent)] bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <p className="m-0 text-[12px] text-muted">{error}</p>
        </section>
      )}

      {ocr && (
        <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <div className="mb-2 flex items-center justify-between gap-2">
            <span className="text-[11px] font-medium uppercase tracking-wider text-faint">
              Распознанный текст
            </span>
            <button
              type="button"
              aria-label="Скрыть OCR"
              onClick={() => setOcr(null)}
              className="inline-flex size-5 items-center justify-center rounded-md border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink"
            >
              ×
            </button>
          </div>
          {ocr.preview && (
            <img
              src={ocr.preview}
              alt="Область OCR"
              className="mb-2 max-h-28 rounded-[10px] border border-line object-contain"
            />
          )}
          <p className="m-0 text-[12.5px] leading-relaxed whitespace-pre-wrap text-ink">
            {ocr.text || "Текст не распознан."}
          </p>
          {ocr.error && <p className="mt-1.5 mb-0 text-[11px] text-faint">{ocr.error}</p>}
          <div className="mt-2.5 flex flex-wrap gap-1.5">
            {ocr.text && (
              <button
                type="button"
                onClick={() => onCopyText(ocr.text)}
                className="inline-flex items-center justify-center rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-1.5 text-[12px] text-ink hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
              >
                Копировать текст
              </button>
            )}
            {canTranslate && ocr.text && (
              <button
                type="button"
                onClick={() => onTranslate(ocr.text)}
                className="inline-flex items-center justify-center rounded-[10px] border border-transparent bg-transparent px-3 py-1.5 text-[12px] text-muted hover:bg-[var(--color-hover)] hover:text-ink"
              >
                Перевести
              </button>
            )}
          </div>
        </section>
      )}

      {!loading && items.length === 0 ? (
        <section className="rounded-[14px] border border-dashed border-line bg-surface/50 px-4 py-8 text-center">
          <p className="m-0 text-[13px] text-muted">Пока нет сохранённых скриншотов</p>
          <p className="mt-1.5 mb-0 text-[12px] leading-relaxed text-faint">
            Нажмите {hotkeyText || "PrintScreen"} или «Снять скриншот», наведите на окно или блок и
            отметьте нужное.
          </p>
        </section>
      ) : (
        <div className="grid grid-cols-2 gap-2">
          {items.map((item, idx) => {
            const disabled = busyPath === item.path;
            return (
              <article
                key={item.id}
                className="group flex flex-col overflow-hidden rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-2 transition-[border-color] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))]"
              >
                <button
                  type="button"
                  onClick={() => setLightboxIndex(idx)}
                  className="relative aspect-video w-full overflow-hidden rounded-[10px] border border-line/70 bg-panel p-0 text-left"
                >
                  {item.thumb ? (
                    <img
                      src={item.thumb}
                      alt={item.name}
                      loading="lazy"
                      className="h-full w-full object-cover transition-transform duration-200 group-hover:scale-[1.02]"
                    />
                  ) : (
                    <div className="flex h-full w-full items-center justify-center text-[11px] text-faint">
                      PNG
                    </div>
                  )}
                  <span className="pointer-events-none absolute right-1.5 bottom-1.5 rounded-md bg-panel/85 px-1.5 py-0.5 font-mono text-[10px] text-ink">
                    {item.width}×{item.height}
                  </span>
                </button>

                <div className="mt-2 flex items-center justify-between gap-1 px-0.5 text-[11px] text-faint">
                  <span className="truncate text-muted" title={item.name}>
                    {ago(item.createdAt)}
                  </span>
                  <span className="shrink-0 font-mono text-[10px]">
                    {formatBytes(item.sizeBytes)}
                  </span>
                </div>

                <div className="mt-1.5 flex items-center justify-between gap-0.5 border-t border-line/70 pt-1.5">
                  <button
                    type="button"
                    disabled={disabled}
                    onClick={() => handleCopyImage(item)}
                    className="rounded-lg border-0 bg-transparent px-1.5 py-1 text-[11px] text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                  >
                    Копия
                  </button>
                  <button
                    type="button"
                    disabled={disabled}
                    onClick={() => handleOcrFile(item)}
                    className="rounded-lg border-0 bg-transparent px-1.5 py-1 text-[11px] text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                  >
                    OCR
                  </button>
                  <button
                    type="button"
                    disabled={disabled}
                    onClick={() => handleRevealFile(item)}
                    className="rounded-lg border-0 bg-transparent px-1.5 py-1 text-[11px] text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                  >
                    Папка
                  </button>
                  <button
                    type="button"
                    disabled={disabled}
                    aria-label={`Удалить ${item.name}`}
                    title="Удалить"
                    onClick={() => handleDeleteFile(item)}
                    className="rounded-lg border-0 bg-transparent px-1.5 py-1 text-[11px] text-faint hover:bg-[var(--color-hover)] hover:text-warn"
                  >
                    ✕
                  </button>
                </div>
              </article>
            );
          })}
        </div>
      )}

      {activeItem && (
        <div
          className="fixed inset-0 z-40 flex items-center justify-center p-4"
          role="dialog"
          aria-modal="true"
          aria-label={activeItem.name}
        >
          <button
            type="button"
            aria-label="Закрыть просмотр"
            onClick={() => setLightboxIndex(null)}
            className="modal-backdrop-enter absolute inset-0 cursor-default border-0 bg-void/80 backdrop-blur-sm"
          />
          <div className="modal-enter relative z-[1] flex max-h-[88vh] w-full max-w-[420px] flex-col overflow-hidden rounded-2xl border border-line bg-panel shadow-[0_20px_54px_rgba(0,0,0,0.55)]">
            <div className="flex items-center justify-between gap-2 border-b border-line px-3 py-2.5">
              <div className="min-w-0">
                <p className="m-0 truncate font-mono text-[11.5px] text-ink">{activeItem.name}</p>
                <p className="m-0 text-[10.5px] text-faint">
                  {activeItem.width}×{activeItem.height} · {formatBytes(activeItem.sizeBytes)} ·{" "}
                  {ago(activeItem.createdAt)}
                </p>
              </div>
              <button
                type="button"
                aria-label="Закрыть"
                onClick={() => setLightboxIndex(null)}
                className="inline-flex size-6 shrink-0 items-center justify-center rounded-md border-0 bg-transparent text-muted hover:bg-[var(--color-hover)] hover:text-ink"
              >
                ×
              </button>
            </div>

            <div className="relative flex min-h-[200px] items-center justify-center overflow-auto bg-void/50 p-2">
              {lightboxSrc ? (
                <img
                  src={lightboxSrc}
                  alt={activeItem.name}
                  className="max-h-[58vh] w-auto rounded-lg object-contain"
                />
              ) : null}
              {lightboxLoading && (
                <span className="absolute right-2 bottom-2 rounded-md bg-panel/85 px-2 py-0.5 text-[10px] text-muted">
                  Загрузка…
                </span>
              )}
            </div>

            <div className="flex flex-wrap items-center justify-between gap-1.5 border-t border-line px-3 py-2">
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  disabled={lightboxIndex === 0}
                  onClick={() => setLightboxIndex((idx) => (idx && idx > 0 ? idx - 1 : idx))}
                  className="rounded-lg border border-line bg-surface px-2 py-1 text-[11px] text-ink"
                >
                  ←
                </button>
                <button
                  type="button"
                  disabled={lightboxIndex === items.length - 1}
                  onClick={() =>
                    setLightboxIndex((idx) =>
                      idx !== null && idx < items.length - 1 ? idx + 1 : idx,
                    )
                  }
                  className="rounded-lg border border-line bg-surface px-2 py-1 text-[11px] text-ink"
                >
                  →
                </button>
              </div>
              <div className="flex flex-wrap items-center gap-1">
                <button
                  type="button"
                  onClick={() => handleCopyImage(activeItem)}
                  className="rounded-lg border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-1 text-[11px] text-ink"
                >
                  Копировать
                </button>
                <button
                  type="button"
                  onClick={() => handleOcrFile(activeItem)}
                  className="rounded-lg border-0 bg-transparent px-2 py-1 text-[11px] text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                >
                  OCR
                </button>
                <button
                  type="button"
                  onClick={() => handleRevealFile(activeItem)}
                  className="rounded-lg border-0 bg-transparent px-2 py-1 text-[11px] text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                >
                  В папке
                </button>
                <button
                  type="button"
                  onClick={() => handleDeleteFile(activeItem)}
                  className="rounded-lg border-0 bg-transparent px-2 py-1 text-[11px] text-warn hover:bg-[var(--color-hover)]"
                >
                  Удалить
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
