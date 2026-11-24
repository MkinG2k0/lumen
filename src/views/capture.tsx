import type { OcrResult } from "../types";

type Props = {
  busy: boolean;
  result: OcrResult | null;
  error: string;
  onStart: () => void;
  canTranslate: boolean;
  onTranslate: (text: string) => void;
  onCopy: (text: string) => void;
};

export function CaptureView({ busy, result, error, onStart, canTranslate, onTranslate, onCopy }: Props) {
  return (
    <div className="view-stack">
      <section className="surface">
        <p className="m-0 text-[12px] leading-relaxed text-faint">
          Выделите область с текстом. Распознавание идёт языком Windows
          {canTranslate ? ", затем текст можно перевести." : "."}
        </p>
        <button className="soft-btn mt-3" disabled={busy} onClick={onStart}>
          {busy ? "Готовлю снимок…" : "Снять область"}
        </button>
      </section>
      {error && (
        <section className="surface is-warn">
          <p className="m-0 text-[12px] text-muted">{error}</p>
        </section>
      )}
      {result?.preview && (
        <img
          src={result.preview}
          alt="Выделенная область"
          className="max-h-40 rounded-[14px] border border-line object-contain"
        />
      )}
      {result && (
        <section className="surface">
          <p className="m-0 text-[13px] leading-relaxed whitespace-pre-wrap text-ink">
            {result.text || "Текст не распознан."}
          </p>
          {result.error && <p className="mt-2 text-[12px] text-faint">{result.error}</p>}
          <div className="mt-3 flex gap-2">
            {canTranslate && (
              <button className="soft-btn" disabled={!result.text} onClick={() => onTranslate(result.text)}>
                Перевести
              </button>
            )}
            <button className="soft-btn is-ghost" disabled={!result.text} onClick={() => onCopy(result.text)}>
              Копировать
            </button>
          </div>
        </section>
      )}
    </div>
  );
}
