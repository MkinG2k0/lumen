import {
  DIGIT_FACES,
  PALETTES,
  cssHex,
  hexOf,
  type PanelChrome,
  type PanelLayout,
} from "@entities/panel";

export function Toggle({
  label,
  hint,
  on,
  onChange,
}: {
  label: string;
  hint?: string;
  on: boolean;
  onChange: (value: boolean) => void;
}) {
  return (
    <button
      type="button"
      className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 hover:bg-[var(--color-hover)] aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)] hover:aria-selected:bg-[linear-gradient(180deg,var(--color-sheen),transparent_70%),var(--color-hover-strong)]"
      aria-pressed={on}
      onClick={() => onChange(!on)}
    >
      <span className="min-w-0">
        <span className="block text-[13px] text-ink">{label}</span>
        {hint ? <span className="mt-0.5 block text-[11px] leading-relaxed text-faint">{hint}</span> : null}
      </span>
      <span className="shrink-0 font-mono text-[11px] text-muted">{on ? "вкл" : "выкл"}</span>
    </button>
  );
}

export function DigitPick({
  pressed,
  family,
  label,
  ink,
  bg,
  onClick,
}: {
  pressed: boolean;
  family: string;
  label: string;
  ink?: string;
  bg?: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      className="grid h-14 min-w-0 place-items-center rounded-xl border border-transparent p-0 text-[34px] leading-none tracking-[-0.04em] aria-pressed:border-line aria-pressed:shadow-[inset_0_0_0_1px_var(--color-line)]"
      aria-pressed={pressed}
      aria-label={label}
      title={label}
      style={{ fontFamily: family, color: ink, background: bg }}
      onClick={onClick}
    >
      28
    </button>
  );
}

export function ChromeFields({
  layout,
  onLayout,
}: {
  layout: PanelLayout;
  onLayout: (layout: PanelLayout) => void;
}) {
  const chrome = layout.chrome;
  const paint = (patch: Partial<PanelChrome>) =>
    onLayout({ ...layout, chrome: { ...chrome, ...patch } });
  return (
    <div className="flex flex-col gap-1">
      <span className="px-1 text-[13px] text-muted">Шапка</span>
      <Toggle
        label="Верхний тулбар"
        hint="Шапка с названием, точками и часами"
        on={chrome.header}
        onChange={(header) => paint({ header })}
      />
      {chrome.header && (
        <>
          <Toggle
            label="Заголовок страницы"
            on={chrome.title}
            onChange={(title) => paint({ title })}
          />
          <Toggle
            label="Точки страниц"
            on={chrome.dots}
            onChange={(dots) => paint({ dots })}
          />
          <Toggle
            label="Часы в шапке"
            on={chrome.clock}
            onChange={(clock) => paint({ clock })}
          />
        </>
      )}
    </div>
  );
}

export function PageFields({
  layout,
  page,
  onLayout,
  onRemovePage,
}: {
  layout: PanelLayout;
  page: number;
  onLayout: (layout: PanelLayout) => void;
  onRemovePage: () => void;
}) {
  const current = layout.pages[page];
  return (
    <div className="flex flex-col gap-2">
      <span className="px-1 text-[13px] text-muted">Название</span>
      <input
        className="w-full rounded-xl border border-line bg-surface px-[13px] py-[11px] text-[14px] outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
        value={current?.title ?? ""}
        maxLength={18}
        onChange={(event) =>
          onLayout({
            ...layout,
            pages: layout.pages.map((item, index) =>
              index === page ? { ...item, title: event.target.value } : item,
            ),
          })
        }
      />
      <p className="px-1 text-[12px] text-faint">Плиток: {current?.widgets.length ?? 0}</p>
      <button
        type="button"
        className="rounded-lg border border-[color-mix(in_srgb,#c45c5c_55%,var(--color-line))] bg-[color-mix(in_srgb,#c45c5c_14%,var(--color-raised))] px-3 py-2 text-[13px] text-[color-mix(in_srgb,#e8a0a0_70%,var(--color-ink))] transition-[background-color,border-color] duration-150 enabled:hover:border-[color-mix(in_srgb,#c45c5c_75%,var(--color-line))] enabled:hover:bg-[color-mix(in_srgb,#c45c5c_22%,var(--color-raised))] self-start"
        disabled={layout.pages.length < 2}
        onClick={onRemovePage}
      >
        Удалить страницу
      </button>
    </div>
  );
}

export function ThemeFields({
  layout,
  onLayout,
}: {
  layout: PanelLayout;
  onLayout: (layout: PanelLayout) => void;
}) {
  const theme = layout.theme;
  const paint = (patch: Partial<typeof theme>) =>
    onLayout({ ...layout, theme: { ...theme, ...patch } });
  return (
    <div className="flex flex-col gap-3">
      <span className="px-1 text-[13px] text-muted">Шрифт цифр</span>
      <p className="px-1 text-[11px] leading-relaxed text-faint">
        Общий для чисел. У карточки можно выбрать свой.
      </p>
      <div className="grid grid-cols-3 gap-1.5">
        {DIGIT_FACES.map((item) => (
          <DigitPick
            key={item.id}
            pressed={theme.font === item.id}
            family={item.css}
            label={item.label}
            ink={cssHex(theme.ink)}
            bg={cssHex(theme.bg)}
            onClick={() => paint({ font: item.id })}
          />
        ))}
      </div>
      <span className="px-1 text-[13px] text-muted">Палитра платы</span>
      <div className="flex flex-wrap gap-2 px-1">
        {PALETTES.map((item) => {
          const on =
            theme.ink === item.ink &&
            theme.bg === item.bg &&
            theme.card === item.card &&
            theme.accent === item.accent;
          return (
            <button
              key={item.id}
              type="button"
              className="inline-flex items-center gap-1.5 rounded-full border-0 bg-transparent py-0.5 pr-2 pl-0.5 text-[12px] text-muted aria-pressed:bg-white/[0.06] aria-pressed:text-ink [&_i]:block [&_i]:size-[18px] [&_i]:rounded-full"
              aria-pressed={on}
              onClick={() =>
                paint({ ink: item.ink, bg: item.bg, card: item.card, accent: item.accent })
              }
            >
              <i
                style={{
                  background: cssHex(item.bg),
                  boxShadow: `inset 0 0 0 5px ${cssHex(item.card)}`,
                }}
              />
              {item.label}
            </button>
          );
        })}
      </div>
      <div className="grid grid-cols-2 gap-2">
        <Well label="Фон" value={theme.bg} onChange={(bg) => paint({ bg })} />
        <Well label="Карточка" value={theme.card} onChange={(card) => paint({ card })} />
        <Well label="Текст" value={theme.ink} onChange={(ink) => paint({ ink })} />
        <Well label="Акцент" value={theme.accent} onChange={(accent) => paint({ accent })} />
      </div>
    </div>
  );
}

function Well({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
}) {
  return (
    <label className="flex items-center gap-2 text-[12px] text-muted [&_input]:h-7 [&_input]:w-9 [&_input]:shrink-0 [&_input]:rounded-lg [&_input]:border-0 [&_input]:bg-transparent [&_input]:p-0">
      <input
        type="color"
        value={cssHex(value)}
        onChange={(event) => onChange(hexOf(event.target.value, value))}
      />
      <span>{label}</span>
    </label>
  );
}
