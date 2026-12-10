import type { NotificationPosition } from "@shared/model/types";
import type { NoticeTone } from "./types";

type ToneVisual = {
  border: string;
  badgeBg: string;
  badgeText: string;
  accentBar: string;
};

const TONE_VISUALS: Record<NoticeTone, ToneVisual> = {
  success: {
    border: "border-[color-mix(in_srgb,#34d399_42%,var(--color-line))]",
    badgeBg: "bg-[color-mix(in_srgb,#34d399_14%,transparent)]",
    badgeText: "text-[#34d399]",
    accentBar: "bg-[#34d399]",
  },
  info: {
    border: "border-[color-mix(in_srgb,var(--color-signal)_40%,var(--color-line))]",
    badgeBg: "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)]",
    badgeText: "text-signal",
    accentBar: "bg-signal",
  },
  warning: {
    border: "border-[color-mix(in_srgb,var(--color-mid)_46%,var(--color-line))]",
    badgeBg: "bg-[color-mix(in_srgb,var(--color-mid)_15%,transparent)]",
    badgeText: "text-mid",
    accentBar: "bg-mid",
  },
  error: {
    border: "border-[color-mix(in_srgb,var(--color-warn)_50%,var(--color-line))]",
    badgeBg: "bg-[color-mix(in_srgb,var(--color-warn)_15%,transparent)]",
    badgeText: "text-warn",
    accentBar: "bg-warn",
  },
};

function ToneIcon({ tone, compact }: { tone: NoticeTone; compact: boolean }) {
  const size = compact ? "size-3" : "size-3.5";
  if (tone === "success") {
    return (
      <svg className={size} viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path
          d="M3.5 8.5L6.5 11.5L12.5 4.75"
          stroke="currentColor"
          strokeWidth="1.75"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    );
  }
  if (tone === "warning") {
    return (
      <svg className={size} viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path
          d="M8 2.5L14 13H2L8 2.5Z"
          stroke="currentColor"
          strokeWidth="1.4"
          strokeLinejoin="round"
        />
        <path d="M8 6.2V9.2" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
        <circle cx="8" cy="11.2" r="0.8" fill="currentColor" />
      </svg>
    );
  }
  if (tone === "error") {
    return (
      <svg className={size} viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path
          d="M4.75 4.75L11.25 11.25M11.25 4.75L4.75 11.25"
          stroke="currentColor"
          strokeWidth="1.7"
          strokeLinecap="round"
        />
      </svg>
    );
  }
  return (
    <svg className={size} viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <circle cx="8" cy="8" r="5.5" stroke="currentColor" strokeWidth="1.4" />
      <path d="M8 7.2V10.8" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
      <circle cx="8" cy="5.2" r="0.8" fill="currentColor" />
    </svg>
  );
}

function enterAnimationClass(position: NotificationPosition, preview: boolean): string {
  if (preview) return "";
  if (position.endsWith("left")) return "notice-enter-left";
  if (position.endsWith("right")) return "notice-enter-right";
  if (position.startsWith("top")) return "notice-enter-top";
  return "notice-enter-bottom";
}

export function accentSidesForPosition(position: NotificationPosition): {
  left: boolean;
  right: boolean;
} {
  if (position.endsWith("center")) {
    return { left: true, right: true };
  }
  if (position.endsWith("left")) {
    return { left: false, right: true };
  }
  return { left: true, right: false };
}

export type NoticeCardProps = {
  noticeId?: number;
  title: string;
  body?: string;
  tone?: NoticeTone;
  source?: string | null;
  priority?: boolean;
  durationMs?: number;
  position?: NotificationPosition;
  showProgress?: boolean;
  compact?: boolean;
  paused?: boolean;
  preview?: boolean;
  onDismiss?: () => void;
  onHoverChange?: (hovered: boolean) => void;
};

export function NoticeCard({
  noticeId = 0,
  title,
  body = "",
  tone = "info",
  source = null,
  priority = false,
  position = "bottom-right",
  compact = false,
  preview = false,
  onDismiss,
  onHoverChange,
}: NoticeCardProps) {
  const visual = TONE_VISUALS[tone];
  const hasBody = body.trim().length > 0;
  const hasSource = Boolean(source && source.trim().length > 0);
  const animClass = enterAnimationClass(position, preview);
  const accents = accentSidesForPosition(position);
  const stripInset = compact ? "top-2.5 bottom-2.5" : "top-3 bottom-3";

  return (
    <div
      key={preview ? "preview" : noticeId}
      role={preview ? undefined : "status"}
      aria-live={preview ? undefined : priority ? "assertive" : "polite"}
      onClick={preview ? undefined : onDismiss}
      onMouseEnter={preview ? undefined : () => onHoverChange?.(true)}
      onMouseLeave={preview ? undefined : () => onHoverChange?.(false)}
      className={`group relative flex w-full select-none items-center overflow-hidden rounded-[15px] border-[1.5px] ${
        priority
          ? "border-[color-mix(in_srgb,var(--color-signal)_65%,var(--color-line))] shadow-[0_8px_24px_rgba(0,0,0,0.48),0_0_0_1px_color-mix(in_srgb,var(--color-signal)_24%,transparent)]"
          : `${visual.border} shadow-[0_6px_18px_rgba(0,0,0,0.36)]`
      } bg-panel bg-[linear-gradient(180deg,var(--color-sheen),transparent_52%)] text-left text-ink ${
        compact ? "min-h-[52px] gap-2 px-3 py-1.5" : "min-h-[68px] gap-2.5 px-3.5 py-2"
      } ${preview ? "" : "h-full cursor-pointer"} ${animClass}`}
    >
      {/* Акцентная полоса слева (для правых и центральных позиций) */}
      {accents.left ? (
        <span
          aria-hidden="true"
          className={`pointer-events-none absolute ${stripInset} left-0 w-[3px] rounded-r-full opacity-90 ${visual.accentBar}`}
        />
      ) : null}

      {/* Акцентная полоса справа (для левых и центральных позиций) */}
      {accents.right ? (
        <span
          aria-hidden="true"
          className={`pointer-events-none absolute ${stripInset} right-0 w-[3px] rounded-l-full opacity-90 ${visual.accentBar}`}
        />
      ) : null}

      {/* Иконка тона */}
      <span
        className={`flex shrink-0 items-center justify-center rounded-[9px] ${visual.badgeBg} ${visual.badgeText} ${
          compact ? "size-6" : "size-7"
        }`}
      >
        <ToneIcon tone={tone} compact={compact} />
      </span>

      {/* Контент */}
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          <span
            className={`min-w-0 flex-1 truncate font-medium tracking-[-0.01em] text-ink ${
              compact ? "text-[12px] leading-tight" : "text-[12.5px] leading-tight"
            }`}
          >
            {title}
          </span>
          {priority ? (
            <span className="shrink-0 rounded-md border border-[color-mix(in_srgb,var(--color-signal)_45%,transparent)] bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] px-1.5 py-[1px] font-mono text-[9px] font-medium tracking-[0.03em] text-signal uppercase">
              Важно
            </span>
          ) : null}
          {hasSource ? (
            <span className="shrink-0 rounded-md border border-line/80 bg-surface/80 px-1.5 py-[1px] font-mono text-[9px] tracking-[0.03em] text-faint uppercase">
              {source}
            </span>
          ) : null}
        </div>
        {hasBody ? (
          <p
            className={`m-0 mt-0.5 text-muted ${
              compact
                ? "truncate text-[11px] leading-[1.25]"
                : "line-clamp-2 text-[11.5px] leading-[1.25] break-words"
            }`}
          >
            {body}
          </p>
        ) : null}
      </div>

      {/* Кнопка закрытия */}
      {!preview && onDismiss ? (
        <button
          type="button"
          aria-label="Закрыть уведомление"
          title="Закрыть"
          onClick={(event) => {
            event.stopPropagation();
            onDismiss();
          }}
          className="flex size-5 shrink-0 items-center justify-center self-center rounded-md border-0 bg-transparent p-0 text-faint opacity-60 transition-[background-color,color,opacity] duration-150 group-hover:opacity-100 hover:bg-[var(--color-hover)] hover:text-ink"
        >
          <svg className="size-3" viewBox="0 0 14 14" fill="none" aria-hidden="true">
            <path
              d="M3.5 3.5L10.5 10.5M10.5 3.5L3.5 10.5"
              stroke="currentColor"
              strokeWidth="1.5"
              strokeLinecap="round"
            />
          </svg>
        </button>
      ) : null}
    </div>
  );
}
