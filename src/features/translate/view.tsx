import { useEffect, useState, type KeyboardEvent } from "react";

const LANGS = [
  ["auto", "Авто"],
  ["ru", "Русский"],
  ["en", "English"],
  ["de", "Deutsch"],
  ["fr", "Français"],
  ["es", "Español"],
  ["uk", "Українська"],
  ["zh-CN", "中文"],
  ["ja", "日本語"],
] as const;

type Props = {
  draft: string;
  onDraft: (value: string) => void;
  onTranslate: (text: string, source: string, target: string) => Promise<string>;
  onCopy: (text: string) => void;
  hotkeyHint?: string;
  onScreenCapture?: () => void;
  onScreenRepeat?: () => void;
  onScreenWatch?: () => void;
};

export function TranslateView({
  draft,
  onDraft,
  onTranslate,
  onCopy,
  hotkeyHint,
  onScreenCapture,
  onScreenRepeat,
  onScreenWatch,
}: Props) {
  const [source, setSource] = useState("auto");
  const [target, setTarget] = useState("ru");
  const [result, setResult] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [hint, setHint] = useState(hotkeyHint ?? "");

  useEffect(() => {
    if (hotkeyHint) setHint(hotkeyHint);
  }, [hotkeyHint]);

  const runTranslate = () => {
    const text = draft.trim();
    if (!text || busy) return;
    setBusy(true);
    setError("");
    void onTranslate(draft, source, target)
      .then(setResult)
      .catch((reason: unknown) => setError(reason instanceof Error ? reason.message : "Перевод не получился"))
      .finally(() => setBusy(false));
  };

  const onSourceKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Enter") return;
    if (event.ctrlKey || event.metaKey) {
      event.preventDefault();
      const el = event.currentTarget;
      const start = el.selectionStart;
      const end = el.selectionEnd;
      const next = `${draft.slice(0, start)}\n${draft.slice(end)}`;
      onDraft(next);
      requestAnimationFrame(() => {
        el.selectionStart = el.selectionEnd = start + 1;
      });
      return;
    }
    event.preventDefault();
    runTranslate();
  };

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1 h-full">
      <div className="flex items-center gap-2 text-[12px]">
        <select className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]" aria-label="Язык оригинала" value={source} onChange={(event) => setSource(event.target.value)}>
          {LANGS.map(([code, label]) => (
            <option key={code} value={code}>
              {label}
            </option>
          ))}
        </select>
        <button
          className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink shrink-0"
          onClick={() => {
            if (source === "auto") return;
            const nextSource = target;
            const nextTarget = source;
            setSource(nextSource);
            setTarget(nextTarget);
            onDraft(result);
            setResult(draft);
          }}
        >
          ↔
        </button>
        <select className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]" aria-label="Язык перевода" value={target} onChange={(event) => setTarget(event.target.value)}>
          {LANGS.filter(([code]) => code !== "auto").map(([code, label]) => (
            <option key={code} value={code}>
              {label}
            </option>
          ))}
        </select>
      </div>
      {(onScreenCapture || hint) && (
        <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <p className="m-0 text-[12px] leading-relaxed text-muted">
            Перевод прямо на экране: выделите область — русский текст наложится поверх английского.
          </p>
          {hint && <p className="mt-1 font-mono text-[11px] text-faint">{hint}</p>}
          <div className="mt-3 flex flex-wrap gap-2">
            {onScreenCapture && (
              <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]" onClick={onScreenCapture}>
                Область на экране
              </button>
            )}
            {onScreenRepeat && (
              <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink" onClick={onScreenRepeat}>
                Повтор
              </button>
            )}
            {onScreenWatch && (
              <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink" onClick={onScreenWatch}>
                Наблюдение
              </button>
            )}
          </div>
        </section>
      )}
      <div className="flex min-h-0 flex-1 gap-2">
        <textarea
          className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] min-h-28 flex-1 resize-none"
          placeholder="Текст для перевода"
          aria-label="Исходный текст"
          value={draft}
          onChange={(event) => onDraft(event.target.value)}
          onKeyDown={onSourceKeyDown}
        />
        <div className="relative flex min-h-28 min-w-0 flex-1">
          <textarea
            className="w-full rounded-xl border border-line bg-surface px-3 py-2.5 text-[13px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] h-full min-h-0 w-full resize-none"
            placeholder="Перевод"
            aria-label="Перевод"
            aria-busy={busy}
            value={result}
            readOnly={busy}
            onChange={(event) => setResult(event.target.value)}
          />
          {busy ? (
            <div className="translate-skeleton" aria-hidden="true">
              <span />
              <span />
              <span />
              <span />
              <span />
            </div>
          ) : null}
        </div>
      </div>
      <div className="flex gap-2">
        <button
          type="button"
          className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
          disabled={busy || !draft.trim()}
          onMouseDown={(event) => event.preventDefault()}
          onClick={runTranslate}
        >
          {busy ? "Перевожу…" : "Перевести"}
        </button>
        <button
          type="button"
          className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
          disabled={!result}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => onCopy(result)}
        >
          Копировать
        </button>
      </div>
      {error && <p className="text-[12px] text-muted">{error}</p>}
      <p className="m-0 text-[11px] text-faint">Enter — перевести · Ctrl+Enter — новая строка</p>
    </div>
  );
}
