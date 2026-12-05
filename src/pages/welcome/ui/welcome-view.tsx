import { FEATURES } from "@entities/feature";
import type { WelcomeViewProps } from "../model";
import { FeaturePick } from "./feature-pick";

export function WelcomeView({
  busy = false,
  features,
  className,
  onNext,
  onToggle,
}: WelcomeViewProps) {
  return (
    <section
      className={
        className
          ? `fixed inset-0 flex min-h-0 flex-col overflow-hidden rounded-[18px] bg-panel ${className}`
          : "fixed inset-0 flex min-h-0 flex-col overflow-hidden rounded-[18px] bg-panel"
      }
    >
      <header className="px-4 pt-4 pb-3">
        <p className="m-0 text-[11px] tracking-[0.01em] text-muted">Lumen</p>
        <h1 className="m-0 mt-1 text-[15px] font-medium tracking-tight text-ink">Что оставить</h1>
        <p className="m-0 mt-1 text-[12px] leading-relaxed text-muted">
          Включи разделы, которые нужны. Потом их можно выключить или включить в настройках.
        </p>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-3 pb-2">
        <div className="grid grid-cols-3 gap-2">
          {FEATURES.map((feature) => (
            <FeaturePick
              key={feature.id}
              id={feature.id}
              label={feature.label}
              on={features[feature.id]}
              onToggle={onToggle}
            />
          ))}
        </div>
      </div>
      <div className="px-3 pt-2 pb-3">
        <button
          type="button"
          className="inline-flex w-full items-center justify-center rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-2.5 text-[13px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
          disabled={busy}
          onClick={onNext}
        >
          Далее
        </button>
      </div>
    </section>
  );
}
