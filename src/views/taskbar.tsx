export function TaskbarView({
  shown,
  busy,
  onShown,
  menu,
  menuBusy,
  onMenu,
}: {
  shown: boolean;
  busy: boolean;
  onShown: (value: boolean) => void;
  menu: boolean;
  menuBusy: boolean;
  onMenu: (value: boolean) => void;
}) {
  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <ToggleRow
        pressed={shown}
        busy={busy}
        title="Панель задач Windows"
        detail="Включить — панель на месте. Выключить — спрятать, пока открыт Lumen. При выходе она возвращается."
        onToggle={() => onShown(!shown)}
      />
      <ToggleRow
        pressed={menu}
        busy={menuBusy}
        title="Меню «Пуск»"
        detail="Выключить — клавиша Win не открывает меню, и когда Lumen только в трее. Сочетания Win+клавиша остаются. При выходе меню снова работает."
        onToggle={() => onMenu(!menu)}
      />
    </div>
  );
}

function ToggleRow({
  pressed,
  busy,
  title,
  detail,
  onToggle,
}: {
  pressed: boolean;
  busy: boolean;
  title: string;
  detail: string;
  onToggle: () => void;
}) {
  return (
    <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-1.5">
      <button
        type="button"
        className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)] disabled:cursor-default"
        aria-pressed={pressed}
        disabled={busy}
        onClick={onToggle}
      >
        <span className="min-w-0">
          <span className="block text-[13px] text-ink">{title}</span>
          <span className="mt-1 block text-[12px] leading-relaxed text-faint">{detail}</span>
        </span>
        <span
          className={`inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em] shrink-0 ${pressed ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal" : "bg-[var(--color-hover)] text-muted"}`}
        >
          {pressed ? "вкл" : "выкл"}
        </span>
      </button>
    </section>
  );
}
