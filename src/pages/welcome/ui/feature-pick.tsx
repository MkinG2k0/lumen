import { FeatureIcon } from "@shared/ui";
import type { FeaturePickProps } from "../model";

const onClass =
  "relative min-w-0 rounded-xl border border-[color-mix(in_srgb,var(--color-signal)_40%,var(--color-line))] bg-[linear-gradient(180deg,var(--color-sheen),transparent_55%),var(--color-surface)] transition-[border-color,background-color,opacity] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] hover:opacity-100";

const offClass =
  "relative min-w-0 rounded-xl border border-line bg-surface opacity-[0.72] transition-[border-color,background-color,opacity] duration-150 hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] hover:opacity-100";

export function FeaturePick({ id, label, on, className, onToggle }: FeaturePickProps) {
  return (
    <div className={className ? `${on ? onClass : offClass} ${className}` : on ? onClass : offClass}>
      <button
        type="button"
        className="flex min-h-[92px] w-full flex-col items-start gap-2 border-0 bg-transparent p-2.5 text-left text-inherit"
        aria-pressed={on}
        onClick={() => onToggle(id)}
      >
        <span className={on ? "inline-flex text-ink" : "inline-flex text-muted"}>
          <FeatureIcon id={id} />
        </span>
        <span className="flex-1 text-[12px] leading-[1.25] tracking-[-0.01em] text-ink">
          {label}
        </span>
        <span
          className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] shrink-0 ${on ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}
        >
          {on ? "вкл" : "выкл"}
        </span>
      </button>
    </div>
  );
}
