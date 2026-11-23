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
    <div className="flex h-full flex-col gap-3">
      <p className="text-[13px] leading-relaxed text-muted">
        Выделите область с текстом. Распознавание идёт языком Windows
        {canTranslate ? ", затем текст можно перевести." : "."}
      </p>
      <button className="quiet self-start" disabled={busy} onClick={onStart}>
        {busy ? "Готовлю снимок…" : "Снять область"}
      </button>
      {error && <p className="text-[12px] text-muted">{error}</p>}
      {result?.preview && (
        <img src={result.preview} alt="Выделенная область" className="max-h-40 rounded-lg object-contain" />
      )}
      {result && (
        <>
          <p className="text-[13px] leading-relaxed whitespace-pre-wrap">{result.text || "Текст не распознан."}</p>
          {result.error && <p className="text-[12px] text-faint">{result.error}</p>}
          <div className="flex gap-3">
            {canTranslate && (
              <button className="quiet" disabled={!result.text} onClick={() => onTranslate(result.text)}>
                Перевести
              </button>
            )}
            <button className="quiet" disabled={!result.text} onClick={() => onCopy(result.text)}>
              Копировать
            </button>
          </div>
        </>
      )}
    </div>
  );
}
