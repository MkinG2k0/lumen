import type { OcrResult } from "@shared/model/types";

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
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
        <p className="m-0 text-[12px] leading-relaxed text-faint">
          Выделите область с текстом. Распознавание идёт языком Windows
          {canTranslate ? ", затем текст можно перевести." : "."}
        </p>
        <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] mt-3" disabled={busy} onClick={onStart}>
          {busy ? "Готовлю снимок…" : "Снять область"}
        </button>
      </section>
      {error && (
        <section className="rounded-[14px] border border-[color-mix(in_srgb,var(--color-warn)_28%,transparent)] bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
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
        <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <p className="m-0 text-[13px] leading-relaxed whitespace-pre-wrap text-ink">
            {result.text || "Текст не распознан."}
          </p>
          {result.error && <p className="mt-2 text-[12px] text-faint">{result.error}</p>}
          <div className="mt-3 flex gap-2">
            {canTranslate && (
              <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-[7px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]" disabled={!result.text} onClick={() => onTranslate(result.text)}>
                Перевести
              </button>
            )}
            <button className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-transparent bg-transparent px-3 py-[7px] text-[12px] tracking-[0.01em] text-muted shadow-none transition-[border-color,background-color,color] duration-150 enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink" disabled={!result.text} onClick={() => onCopy(result.text)}>
              Копировать
            </button>
          </div>
        </section>
      )}
    </div>
  );
}
