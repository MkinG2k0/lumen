import { useEffect, useState } from "react";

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

  return (
    <div className="flex h-full flex-col gap-3">
      <div className="flex items-center gap-2 text-[12px]">
        <select className="field" aria-label="Язык оригинала" value={source} onChange={(event) => setSource(event.target.value)}>
          {LANGS.map(([code, label]) => (
            <option key={code} value={code}>
              {label}
            </option>
          ))}
        </select>
        <button
          className="quiet shrink-0"
          onClick={() => {
            if (source === "auto") return;
            const next = source;
            setSource(target);
            setTarget(next);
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
        <div className="rounded-xl border border-line px-3 py-2 text-[12px] leading-relaxed text-muted">
          <p>Перевод прямо на экране: выделите область — русский текст наложится поверх английского.</p>
          {hint && <p className="mt-1 font-mono text-[11px] text-faint">{hint}</p>}
          <div className="mt-2 flex flex-wrap gap-2">
            {onScreenCapture && (
              <button className="quiet" onClick={onScreenCapture}>
                Область на экране
              </button>
            )}
            {onScreenRepeat && (
              <button className="quiet" onClick={onScreenRepeat}>
                Повтор
              </button>
            )}
            {onScreenWatch && (
              <button className="quiet" onClick={onScreenWatch}>
                Наблюдение
              </button>
            )}
          </div>
        </div>
      )}
      <textarea
        className="field min-h-28 flex-1 resize-none"
        placeholder="Текст для перевода"
        value={draft}
        onChange={(event) => onDraft(event.target.value)}
      />
      <div className="flex gap-3">
        <button
          className="quiet"
          disabled={busy}
          onClick={() => {
            setBusy(true);
            setError("");
            void onTranslate(draft, source, target)
              .then(setResult)
              .catch((reason: unknown) => setError(reason instanceof Error ? reason.message : "Перевод не получился"))
              .finally(() => setBusy(false));
          }}
        >
          {busy ? "Перевожу…" : "Перевести"}
        </button>
        <button className="quiet" disabled={!result} onClick={() => onCopy(result)}>
          Копировать
        </button>
      </div>
      {error && <p className="text-[12px] text-muted">{error}</p>}
      {result && <p className="rounded-xl border border-line px-3 py-2 text-[13px] leading-relaxed whitespace-pre-wrap">{result}</p>}
    </div>
  );
}
