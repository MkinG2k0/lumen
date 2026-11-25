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
    <div className="view-stack h-full">
      <div className="flex items-center gap-2 text-[12px]">
        <select className="field" aria-label="Язык оригинала" value={source} onChange={(event) => setSource(event.target.value)}>
          {LANGS.map(([code, label]) => (
            <option key={code} value={code}>
              {label}
            </option>
          ))}
        </select>
        <button
          className="soft-btn is-ghost shrink-0"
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
        <select className="field" aria-label="Язык перевода" value={target} onChange={(event) => setTarget(event.target.value)}>
          {LANGS.filter(([code]) => code !== "auto").map(([code, label]) => (
            <option key={code} value={code}>
              {label}
            </option>
          ))}
        </select>
      </div>
      {(onScreenCapture || hint) && (
        <section className="surface">
          <p className="m-0 text-[12px] leading-relaxed text-muted">
            Перевод прямо на экране: выделите область — русский текст наложится поверх английского.
          </p>
          {hint && <p className="mt-1 font-mono text-[11px] text-faint">{hint}</p>}
          <div className="mt-3 flex flex-wrap gap-2">
            {onScreenCapture && (
              <button className="soft-btn" onClick={onScreenCapture}>
                Область на экране
              </button>
            )}
            {onScreenRepeat && (
              <button className="soft-btn is-ghost" onClick={onScreenRepeat}>
                Повтор
              </button>
            )}
            {onScreenWatch && (
              <button className="soft-btn is-ghost" onClick={onScreenWatch}>
                Наблюдение
              </button>
            )}
          </div>
        </section>
      )}
      <div className="flex min-h-0 flex-1 gap-2">
        <textarea
          className="field min-h-28 flex-1 resize-none"
          placeholder="Текст для перевода"
          aria-label="Исходный текст"
          value={draft}
          onChange={(event) => onDraft(event.target.value)}
          onKeyDown={onSourceKeyDown}
        />
        <textarea
          className="field min-h-28 flex-1 resize-none"
          placeholder="Перевод"
          aria-label="Перевод"
          value={result}
          onChange={(event) => setResult(event.target.value)}
        />
      </div>
      <div className="flex gap-2">
        <button className="soft-btn" disabled={busy || !draft.trim()} onClick={runTranslate}>
          {busy ? "Перевожу…" : "Перевести"}
        </button>
        <button className="soft-btn is-ghost" disabled={!result} onClick={() => onCopy(result)}>
          Копировать
        </button>
      </div>
      {error && <p className="text-[12px] text-muted">{error}</p>}
      <p className="m-0 text-[11px] text-faint">Enter — перевести · Ctrl+Enter — новая строка</p>
    </div>
  );
}
