import { useState } from "react";

import { ExpandIcon } from "@shared/ui";

type ClimateMode = "cool" | "heat" | "dry" | "fan" | "auto";
type FanSpeed = "auto" | "1" | "2" | "3" | "4" | "5" | "6" | "7";
type TransportId = "gree" | "esphome" | "ir";

const MODES: Array<{ id: ClimateMode; label: string }> = [
  { id: "cool", label: "Холод" },
  { id: "heat", label: "Тепло" },
  { id: "dry", label: "Сушка" },
  { id: "fan", label: "Обдув" },
  { id: "auto", label: "Авто" },
];

const TEMP_PRESETS = [18, 21, 22, 24, 26] as const;

const FAN_SPEEDS: Array<{ id: FanSpeed; label: string }> = [
  { id: "auto", label: "Авто" },
  { id: "1", label: "1" },
  { id: "2", label: "2" },
  { id: "3", label: "3" },
  { id: "4", label: "4" },
  { id: "5", label: "5" },
  { id: "6", label: "6" },
  { id: "7", label: "7" },
];

const TRANSPORTS: Array<{ id: TransportId; label: string; hint: string }> = [
  {
    id: "gree",
    label: "Gree Wi-Fi LAN",
    hint: "Локальный обмен по IP и ключу шифрования через штатный модуль Gree+ / EWPE Smart.",
  },
  {
    id: "esphome",
    label: "ESPHome UART",
    hint: "Прямое подключение к 4-pin UART на плате внутреннего блока через ESP32 без облака.",
  },
  {
    id: "ir",
    label: "ИК-пульт",
    hint: "Отправка команд через Wi-Fi ИК-блок (Broadlink / ESPHome IR) без обратной связи от кондея.",
  },
];

export function ClimateView() {
  const [power, setPower] = useState(true);
  const [targetTemp, setTargetTemp] = useState(22);
  const [mode, setMode] = useState<ClimateMode>("cool");
  const [fan, setFan] = useState<FanSpeed>("auto");
  const [swing, setSwing] = useState(true);
  const [turbo, setTurbo] = useState(false);
  const [sleep, setSleep] = useState(false);
  const [quiet, setQuiet] = useState(false);
  const [display, setDisplay] = useState(true);
  const [xfan, setXfan] = useState(false);
  const [connOpen, setConnOpen] = useState(false);
  const [transport, setTransport] = useState<TransportId>("gree");

  const activeTransport = TRANSPORTS.find((item) => item.id === transport) ?? TRANSPORTS[0];

  const options: Array<{
    key: string;
    label: string;
    value: boolean;
    toggle: () => void;
  }> = [
    { key: "swing", label: "Жалюзи (Swing)", value: swing, toggle: () => setSwing((v) => !v) },
    { key: "turbo", label: "Турбо", value: turbo, toggle: () => setTurbo((v) => !v) },
    { key: "sleep", label: "Ночной (Sleep)", value: sleep, toggle: () => setSleep((v) => !v) },
    { key: "quiet", label: "Тихий (Quiet)", value: quiet, toggle: () => setQuiet((v) => !v) },
    { key: "display", label: "Дисплей блока", value: display, toggle: () => setDisplay((v) => !v) },
    { key: "xfan", label: "Самоочистка (X-Fan)", value: xfan, toggle: () => setXfan((v) => !v) },
  ];

  const cardSurface =
    "rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3";

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <section className="rounded-[14px] border border-[color-mix(in_srgb,var(--color-mid)_35%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-mid)_10%,var(--color-surface))] px-3 py-2.5">
        <div className="flex items-center justify-between gap-2">
          <span className="inline-flex items-center rounded-full bg-[color-mix(in_srgb,var(--color-mid)_18%,transparent)] px-2 py-0.5 text-[11px] leading-none font-[500] text-mid">
            В разработке
          </span>
          <span className="font-mono text-[10px] text-muted">Чисто UI · макет</span>
        </div>
        <p className="m-0 mt-1.5 text-[12px] leading-relaxed text-muted">
          Управление кондиционером по сети находится в разработке. Все элементы ниже работают
          локально как предпросмотр — команды пока не отправляются на устройство.
        </p>
      </section>

      <section className={cardSurface}>
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0">
            <p className="m-0 text-[11px] text-faint">Dantex · Concorde (Gree)</p>
            <p className="m-0 mt-1 text-[15px] leading-[1.25] font-[560] tracking-[-0.02em] text-ink">
              RK-12SCDG
            </p>
            <p className="m-0 mt-1 text-[12px] text-muted">
              Охлаждение 3.25 кВт · Обогрев 3.40 кВт · R410A
            </p>
          </div>
          <button
            type="button"
            aria-pressed={power}
            onClick={() => setPower((v) => !v)}
            className={
              power
                ? "inline-flex shrink-0 items-center gap-2 rounded-[10px] border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-panel))] px-2.5 py-1.5 text-[12px] font-[500] text-ink transition-[border-color,background-color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
                : "inline-flex shrink-0 items-center gap-2 rounded-[10px] border border-line bg-panel px-2.5 py-1.5 text-[12px] font-[500] text-muted transition-[border-color,background-color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] enabled:hover:text-ink"
            }
          >
            <span
              className={
                power
                  ? "size-2 shrink-0 rounded-full bg-[#3c9a62]"
                  : "size-2 shrink-0 rounded-full bg-faint"
              }
              aria-hidden="true"
            />
            {power ? "Вкл" : "Выкл"}
          </button>
        </div>
      </section>

      <section className={cardSurface}>
        <div className="flex items-baseline justify-between gap-2">
          <span className="text-[11px] text-faint">Целевая температура</span>
          <span className="font-mono text-[11px] text-muted tabular-nums">
            в комнате ~25°C · демо
          </span>
        </div>

        <div className="mt-2.5 flex items-center justify-between gap-3">
          <button
            type="button"
            aria-label="Уменьшить температуру"
            disabled={!power || targetTemp <= 16}
            onClick={() => setTargetTemp((t) => Math.max(16, t - 1))}
            className="inline-flex size-10 items-center justify-center rounded-xl border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph text-[18px] leading-none text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
          >
            −
          </button>
          <span
            className={
              power
                ? "font-mono text-[32px] leading-none font-[500] tracking-[-0.03em] text-ink tabular-nums"
                : "font-mono text-[32px] leading-none font-[500] tracking-[-0.03em] text-muted tabular-nums"
            }
          >
            {targetTemp}°C
          </span>
          <button
            type="button"
            aria-label="Увеличить температуру"
            disabled={!power || targetTemp >= 30}
            onClick={() => setTargetTemp((t) => Math.min(30, t + 1))}
            className="inline-flex size-10 items-center justify-center rounded-xl border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph text-[18px] leading-none text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
          >
            +
          </button>
        </div>

        <div className="mt-3 grid grid-cols-5 gap-1.5">
          {TEMP_PRESETS.map((preset) => {
            const active = power && targetTemp === preset;
            return (
              <button
                key={preset}
                type="button"
                disabled={!power}
                onClick={() => setTargetTemp(preset)}
                className={
                  active
                    ? "rounded-lg border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-panel))] py-1.5 font-mono text-[12px] text-signal tabular-nums transition-[border-color,background-color,color] duration-150"
                    : "rounded-lg border border-line bg-panel py-1.5 font-mono text-[12px] text-muted tabular-nums transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] enabled:hover:text-ink"
                }
              >
                {preset}°
              </button>
            );
          })}
        </div>
      </section>

      <section className={cardSurface}>
        <span className="block text-[11px] text-faint">Режим работы</span>
        <div className="mt-2 grid grid-cols-5 gap-1.5">
          {MODES.map((item) => {
            const active = power && mode === item.id;
            return (
              <button
                key={item.id}
                type="button"
                aria-pressed={active}
                disabled={!power}
                onClick={() => setMode(item.id)}
                className={
                  active
                    ? "rounded-[10px] border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-surface))] px-1.5 py-2 text-[12px] font-[500] text-signal transition-[border-color,background-color,color] duration-150"
                    : "rounded-[10px] border border-line bg-panel px-1.5 py-2 text-[12px] text-muted transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] enabled:hover:text-ink"
                }
              >
                {item.label}
              </button>
            );
          })}
        </div>
      </section>

      <section className={cardSurface}>
        <div className="flex items-baseline justify-between gap-2">
          <span className="text-[11px] text-faint">Вентилятор</span>
          <span className="font-mono text-[11px] text-muted">
            {fan === "auto" ? "авто" : `скорость ${fan} / 7`}
          </span>
        </div>
        <div className="mt-2 grid grid-cols-8 gap-1">
          {FAN_SPEEDS.map((speed) => {
            const active = power && fan === speed.id;
            return (
              <button
                key={speed.id}
                type="button"
                aria-pressed={active}
                disabled={!power}
                onClick={() => setFan(speed.id)}
                className={
                  active
                    ? "rounded-lg border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-surface))] py-1.5 text-[11px] font-[500] text-signal transition-[border-color,background-color,color] duration-150"
                    : "rounded-lg border border-line bg-panel py-1.5 text-[11px] text-muted transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] enabled:hover:text-ink"
                }
              >
                {speed.label}
              </button>
            );
          })}
        </div>

        <div className="mt-3 border-t border-line pt-2.5">
          <span className="block text-[11px] text-faint">Опции</span>
          <div className="mt-2 grid grid-cols-2 gap-1.5">
            {options.map((opt) => {
              const active = power && opt.value;
              return (
                <button
                  key={opt.key}
                  type="button"
                  aria-pressed={opt.value}
                  disabled={!power}
                  onClick={opt.toggle}
                  className={
                    active
                      ? "flex items-center justify-between gap-2 rounded-[10px] border border-[color-mix(in_srgb,var(--color-signal)_38%,var(--color-line))] bg-panel px-2.5 py-2 text-left text-[12px] text-ink transition-[border-color,background-color] duration-150"
                      : "flex items-center justify-between gap-2 rounded-[10px] border border-line bg-panel px-2.5 py-2 text-left text-[12px] text-muted transition-[border-color,background-color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] enabled:hover:text-ink"
                  }
                >
                  <span className="truncate">{opt.label}</span>
                  <span
                    className={
                      opt.value
                        ? "inline-flex shrink-0 items-center rounded-full bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] px-[7px] py-px text-[10px] text-signal"
                        : "inline-flex shrink-0 items-center rounded-full bg-[var(--color-hover)] px-[7px] py-px text-[10px] text-muted"
                    }
                  >
                    {opt.value ? "вкл" : "выкл"}
                  </span>
                </button>
              );
            })}
          </div>
        </div>
      </section>

      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-1.5">
        <button
          type="button"
          className="flex w-full items-center justify-between gap-2 rounded-xl border-0 bg-transparent px-2 py-1.5 text-left transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
          aria-expanded={connOpen}
          onClick={() => setConnOpen((prev) => !prev)}
        >
          <span className="text-[13px] tracking-tight text-ink">Подключение по сети</span>
          <span className="flex shrink-0 items-center gap-1.5">
            <span className="inline-flex items-center rounded-full bg-[color-mix(in_srgb,var(--color-mid)_16%,transparent)] px-[7px] py-px text-[10px] tracking-[0.01em] text-mid">
              в разработке
            </span>
            <ExpandIcon open={connOpen} />
          </span>
        </button>

        {connOpen ? (
          <div className="mt-1 flex flex-col gap-3 px-2 pt-1 pb-2">
            <div className="flex flex-col gap-1.5">
              <span className="text-[11px] text-faint">Способ управления (план)</span>
              <div className="grid grid-cols-3 gap-1.5">
                {TRANSPORTS.map((item) => {
                  const active = transport === item.id;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      aria-pressed={active}
                      onClick={() => setTransport(item.id)}
                      className={
                        active
                          ? "rounded-lg border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-panel))] px-2 py-1.5 text-[11px] font-[500] text-signal transition-[border-color,background-color,color] duration-150"
                          : "rounded-lg border border-line bg-panel px-2 py-1.5 text-[11px] text-muted transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] enabled:hover:text-ink"
                      }
                    >
                      {item.label}
                    </button>
                  );
                })}
              </div>
              <p className="m-0 text-[11px] leading-relaxed text-muted">{activeTransport.hint}</p>
            </div>

            <div className="grid grid-cols-2 gap-2">
              <label className="flex flex-col gap-1">
                <span className="text-[11px] text-faint">Адрес / IP</span>
                <input
                  type="text"
                  disabled
                  value=""
                  readOnly
                  placeholder="192.168.1.50"
                  className="w-full rounded-xl border border-line bg-panel px-2.5 py-2 text-[12px] text-ink outline-none placeholder:text-faint disabled:opacity-55"
                />
              </label>
              <label className="flex flex-col gap-1">
                <span className="text-[11px] text-faint">Ключ / токен</span>
                <input
                  type="text"
                  disabled
                  value=""
                  readOnly
                  placeholder="будет позже"
                  className="w-full rounded-xl border border-line bg-panel px-2.5 py-2 text-[12px] text-ink outline-none placeholder:text-faint disabled:opacity-55"
                />
              </label>
            </div>

            <div className="flex items-center justify-between gap-2">
              <button
                type="button"
                disabled
                className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-[6px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)]"
              >
                Сохранить
              </button>
              <span className="text-[11px] text-faint">Сетевой транспорт пока не подключён</span>
            </div>
          </div>
        ) : null}
      </section>
    </div>
  );
}
