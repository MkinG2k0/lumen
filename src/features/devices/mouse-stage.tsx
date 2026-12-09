import type { MouseProfile, PeripheralInfo } from "@shared/model/peripherals";
import mxMaster4Img from "./assets/mx-master-4.png";
import g304Img from "./assets/g304-lightspeed.png";
import {
  actionShortLabel,
  detectMouseVisual,
  findButtonBinding,
  forceThresholdLabel,
  g304Buttons,
  stepUnitsToThumbWheelSpeed,
  thumbWheelShortLabel,
  type MouseVisualKind,
} from "./mouse-catalog";

export type StageTab = "buttons" | "scroll";

export type StageTarget =
  | { kind: "button"; cid: number }
  | { kind: "thumbWheel" }
  | { kind: "wheel" }
  | { kind: "dpi" }
  | { kind: "haptics" };

function targetKey(t: StageTarget): string {
  return t.kind === "button" ? `btn:${t.cid}` : t.kind;
}

type HotspotItem = {
  target: StageTarget;
  title: string;
  subtitle: string;
  x: number;
  y: number;
  side: "left" | "right";
};

function mx4Hotspots(tab: StageTab, profile: MouseProfile, info: PeripheralInfo): HotspotItem[] {
  if (tab === "scroll") {
    const ss = profile.smartShift;
    const hr = profile.hiResWheel;
    const tw = profile.thumbWheel;
    const twSpeed =
      tw && (tw.kind === "volume" || tw.kind === "tabs" || tw.kind === "custom")
        ? stepUnitsToThumbWheelSpeed(tw.stepUnits)
        : 50;
    const dpi = profile.dpi?.activeDpi ?? info.capabilities.dpi?.currentDpi ?? 800;
    const hapLevel = profile.haptics?.enabled ? profile.haptics.level : 0;
    const forceLabel = info.capabilities.forceSensing
      ? forceThresholdLabel(profile.forceThreshold, info.capabilities.forceSensing)
      : null;

    return [
      {
        target: { kind: "haptics" },
        title: "Виброотклик",
        subtitle: hapLevel > 0 ? `${hapLevel}% · ${forceLabel ?? "включён"}` : forceLabel ?? "Выкл",
        x: 31,
        y: 48.5,
        side: "left",
      },
      {
        target: { kind: "wheel" },
        title: "Колёсико",
        subtitle: `${ss?.enabled ? `SmartShift ${ss.threshold}%` : ss?.mode === "freespin" ? "Свободный" : "Трещотка"} · ${ss?.torque ?? 75}%${hr?.hires ? "" : " · шаг"}`,
        x: 69,
        y: 23,
        side: "right",
      },
      {
        target: { kind: "thumbWheel" },
        title: "Боковое колесо",
        subtitle: `${thumbWheelShortLabel(tw)} · ${twSpeed}%`,
        x: 54.5,
        y: 51,
        side: "right",
      },
      {
        target: { kind: "dpi" },
        title: "Указатель",
        subtitle: `${dpi} DPI`,
        x: 72,
        y: 72,
        side: "right",
      },
    ];
  }

  const labelFor = (cid: number, def: string) => actionShortLabel(findButtonBinding(profile, cid)?.normal, def);

  return [
    {
      target: { kind: "button", cid: 0x00c3 },
      title: "Передняя бок.",
      subtitle: labelFor(0x00c3, "Жесты"),
      x: 41,
      y: 38.5,
      side: "left",
    },
    {
      target: { kind: "button", cid: 0x01a0 },
      title: "Вибро-кнопка",
      subtitle: labelFor(0x01a0, "Actions Ring"),
      x: 31,
      y: 48.5,
      side: "left",
    },
    {
      target: { kind: "button", cid: 0x0056 },
      title: "Нижняя бок.",
      subtitle: labelFor(0x0056, "Вперёд"),
      x: 47.5,
      y: 59,
      side: "left",
    },
    {
      target: { kind: "button", cid: 0x0052 },
      title: "Средняя",
      subtitle: labelFor(0x0052, "Средняя кнопка"),
      x: 69,
      y: 23,
      side: "right",
    },
    {
      target: { kind: "button", cid: 0x00c4 },
      title: "У скролла",
      subtitle: labelFor(0x00c4, "Режим колеса"),
      x: 79,
      y: 42,
      side: "right",
    },
    {
      target: { kind: "button", cid: 0x0053 },
      title: "Средняя бок.",
      subtitle: labelFor(0x0053, "Назад"),
      x: 44.5,
      y: 49,
      side: "right",
    },
    {
      target: { kind: "thumbWheel" },
      title: "Бок. колесо",
      subtitle: thumbWheelShortLabel(profile.thumbWheel),
      x: 54.5,
      y: 51,
      side: "right",
    },
  ];
}

function g304Hotspots(profile: MouseProfile, info: PeripheralInfo): HotspotItem[] {
  const btns = g304Buttons(info);
  const [dpiBtn, fwdBtn, backBtn, midBtn] = btns;
  const labelFor = (cid: number, def: string) => actionShortLabel(findButtonBinding(profile, cid)?.normal, def);

  return [
    {
      target: { kind: "button", cid: dpiBtn.cid },
      title: "Верхняя (DPI)",
      subtitle: labelFor(dpiBtn.cid, dpiBtn.defaultLabel),
      x: 45,
      y: 32,
      side: "left",
    },
    {
      target: { kind: "button", cid: midBtn.cid },
      title: "Колесо",
      subtitle: labelFor(midBtn.cid, midBtn.defaultLabel),
      x: 32,
      y: 54,
      side: "left",
    },
    {
      target: { kind: "button", cid: fwdBtn.cid },
      title: "Боковая Вперёд",
      subtitle: labelFor(fwdBtn.cid, fwdBtn.defaultLabel),
      x: 73,
      y: 62,
      side: "right",
    },
    {
      target: { kind: "button", cid: backBtn.cid },
      title: "Боковая Назад",
      subtitle: labelFor(backBtn.cid, backBtn.defaultLabel),
      x: 84,
      y: 49,
      side: "right",
    },
  ];
}

function CalloutPill({
  item,
  active,
  align,
  onSelect,
}: {
  item: HotspotItem;
  active: boolean;
  align: "left" | "right";
  onSelect: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onSelect}
      className={[
        "flex w-full flex-col rounded-[10px] border px-2 py-1.5 transition-[border-color,background-color,color] duration-150",
        align === "right" ? "items-end text-right" : "items-start text-left",
        active
          ? "border-signal bg-[color-mix(in_srgb,var(--color-signal)_18%,var(--color-surface))] text-ink shadow-[0_0_0_1px_color-mix(in_srgb,var(--color-signal)_35%,transparent)]"
          : "border-line bg-[color-mix(in_srgb,var(--color-surface)_88%,transparent)] text-ink hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] hover:bg-[var(--color-hover)]",
      ].join(" ")}
    >
      <span className={`max-w-full truncate text-[10px] leading-tight ${active ? "text-signal" : "text-faint"}`}>
        {item.title}
      </span>
      <span className="mt-0.5 max-w-full truncate text-[11px] leading-tight font-medium text-ink">
        {item.subtitle}
      </span>
    </button>
  );
}

function HotspotDot({
  item,
  active,
  onSelect,
}: {
  item: HotspotItem;
  active: boolean;
  onSelect: () => void;
}) {
  return (
    <button
      type="button"
      title={`${item.title}: ${item.subtitle}`}
      aria-label={`${item.title}: ${item.subtitle}`}
      aria-pressed={active}
      onClick={onSelect}
      style={{ left: `${item.x}%`, top: `${item.y}%` }}
      className={[
        "absolute -translate-x-1/2 -translate-y-1/2 rounded-full border-2 transition-all duration-150",
        active
          ? "z-20 size-4 border-signal bg-[color-mix(in_srgb,var(--color-signal)_35%,transparent)] shadow-[0_0_0_4px_color-mix(in_srgb,var(--color-signal)_24%,transparent)]"
          : "z-10 size-3.5 border-white/85 bg-black/45 hover:scale-115 hover:border-signal",
      ].join(" ")}
    />
  );
}

export function MouseStage({
  info,
  profile,
  tab,
  selected,
  onSelect,
}: {
  info: PeripheralInfo;
  profile: MouseProfile;
  tab: StageTab;
  selected: StageTarget;
  onSelect: (target: StageTarget) => void;
}) {
  const visual: MouseVisualKind = detectMouseVisual(info);
  if (visual === "generic") return null;

  const activeKey = targetKey(selected);

  if (visual === "mx-master-4") {
    const items = mx4Hotspots(tab, profile, info);
    const leftItems = items.filter((i) => i.side === "left");
    const rightItems = items.filter((i) => i.side === "right");

    return (
      <section className="relative shrink-0 overflow-hidden rounded-[14px] border border-line bg-[radial-gradient(circle_at_50%_48%,color-mix(in_srgb,var(--color-ink)_7%,transparent),transparent_68%),color-mix(in_srgb,var(--color-void)_82%,var(--color-surface))] px-2.5 py-3">
        <div className="grid grid-cols-[minmax(0,1fr)_148px_minmax(0,1fr)] items-center gap-2">
          <div className="flex flex-col gap-1.5">
            {leftItems.map((item) => (
              <CalloutPill
                key={targetKey(item.target)}
                item={item}
                active={targetKey(item.target) === activeKey}
                align="left"
                onSelect={() => onSelect(item.target)}
              />
            ))}
          </div>

          <div className="relative mx-auto h-[228px] w-[148px] shrink-0">
            <img
              src={mxMaster4Img}
              alt={info.name}
              draggable={false}
              className="h-full w-full select-none object-contain drop-shadow-[0_14px_22px_rgba(0,0,0,0.65)]"
            />
            {items.map((item) => (
              <HotspotDot
                key={targetKey(item.target)}
                item={item}
                active={targetKey(item.target) === activeKey}
                onSelect={() => onSelect(item.target)}
              />
            ))}
          </div>

          <div className="flex flex-col gap-1.5">
            {rightItems.map((item) => (
              <CalloutPill
                key={targetKey(item.target)}
                item={item}
                active={targetKey(item.target) === activeKey}
                align="right"
                onSelect={() => onSelect(item.target)}
              />
            ))}
          </div>
        </div>
      </section>
    );
  }

  // Logitech G304 / G305 Lightspeed
  const items = g304Hotspots(profile, info);
  return (
    <section className="relative flex shrink-0 flex-col gap-2.5 overflow-hidden rounded-[14px] border border-line bg-[radial-gradient(circle_at_50%_38%,color-mix(in_srgb,var(--color-ink)_8%,transparent),transparent_66%),color-mix(in_srgb,var(--color-void)_82%,var(--color-surface))] px-3 py-3">
      <div className="relative mx-auto h-[156px] w-[232px] shrink-0">
        <img
          src={g304Img}
          alt={info.name}
          draggable={false}
          className="h-full w-full select-none object-contain drop-shadow-[0_14px_22px_rgba(0,0,0,0.6)]"
        />
        {items.map((item) => (
          <HotspotDot
            key={targetKey(item.target)}
            item={item}
            active={targetKey(item.target) === activeKey}
            onSelect={() => onSelect(item.target)}
          />
        ))}
      </div>
      <div className="grid grid-cols-2 gap-1.5">
        {items.map((item) => (
          <CalloutPill
            key={targetKey(item.target)}
            item={item}
            active={targetKey(item.target) === activeKey}
            align="left"
            onSelect={() => onSelect(item.target)}
          />
        ))}
      </div>
    </section>
  );
}
