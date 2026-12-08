import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";

import { api } from "@shared/api";
import type {
  ActionSpec,
  DeviceConfig,
  HeadsetState,
  MouseProfile,
  OnboardSummary,
  PeripheralInfo,
  PeripheralsConfig,
  ThumbWheelMode,
} from "@shared/model/peripherals";
import { ghostButtonClass, primaryButtonClass, settingsCardClass } from "@pages/settings/controls";

const hotkey = (keys: string): ActionSpec => ({ kind: "hotkey", keys });

/** Настройки, снятые с Logi Options+ для MX Master 4. */
function optionsPlusProfile(): MouseProfile {
  return {
    id: "default",
    name: "Как в Options+",
    dpi: { activeDpi: 1000, stages: [800, 1000, 1600, 3200] },
    smartShift: { enabled: true, mode: "ratchet", threshold: 83, torque: 75 },
    hiResWheel: { hires: true, invert: false },
    haptics: { enabled: true, level: 45, powerSave: true, onGesture: true, gestureWaveform: 4 },
    thumbWheel: { kind: "volume", stepUnits: 15, invert: false },
    buttons: [
      {
        cid: 0x00c3,
        normal: {
          kind: "gesture",
          click: { kind: "system", command: "showDesktop" },
          up: hotkey("super+pageup"),
          down: hotkey("super+pagedown"),
          left: hotkey("super+arrowleft"),
          right: hotkey("super+arrowright"),
          threshold: 45,
          continuous: true,
          haptic: true,
        },
      },
      { cid: 0x00c4, normal: { kind: "media", command: "playPause" } },
    ],
  };
}

function emptyProfile(): MouseProfile {
  return { id: "default", name: "По умолчанию", buttons: [] };
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className={`${settingsCardClass} flex flex-col gap-2.5`}>
      <h3 className="m-0 text-[12px] font-medium tracking-tight text-ink">{title}</h3>
      {children}
    </section>
  );
}

function SliderRow({
  label,
  value,
  min,
  max,
  step = 1,
  suffix = "",
  onCommit,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  suffix?: string;
  onCommit: (value: number) => void;
}) {
  const [local, setLocal] = useState(value);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => setLocal(value), [value]);
  return (
    <label className="flex items-center gap-2.5 text-[12px] text-muted">
      <span className="w-[88px] shrink-0">{label}</span>
      <input
        type="range"
        className="w-full"
        min={min}
        max={max}
        step={step}
        value={local}
        style={{ "--fill": `${((local - min) / (max - min)) * 100}%` } as React.CSSProperties}
        onChange={(event) => {
          const next = Number(event.target.value);
          setLocal(next);
          window.clearTimeout(timer.current);
          timer.current = window.setTimeout(() => onCommit(next), 250);
        }}
      />
      <span className="w-[56px] shrink-0 text-right font-mono text-[11px] text-ink">
        {local}
        {suffix}
      </span>
    </label>
  );
}

function Chips<T extends string | number>({
  options,
  value,
  onPick,
}: {
  options: { id: T; label: string }[];
  value: T | null;
  onPick: (id: T) => void;
}) {
  return (
    <div className="flex flex-wrap gap-1.5">
      {options.map((option) => (
        <button
          key={String(option.id)}
          type="button"
          className={value === option.id ? primaryButtonClass : ghostButtonClass}
          onClick={() => onPick(option.id)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

const THUMB_OPTIONS: { id: ThumbWheelMode["kind"]; label: string }[] = [
  { id: "native", label: "Как есть" },
  { id: "volume", label: "Громкость" },
  { id: "tabs", label: "Вкладки" },
  { id: "horizontalScroll", label: "Гор. скролл" },
];

function MouseDetail({ info, onToast }: { info: PeripheralInfo; onToast: (text: string) => void }) {
  const [cfg, setCfg] = useState<PeripheralsConfig | null>(null);
  const [onboard, setOnboard] = useState<OnboardSummary | null>(null);
  const caps = info.capabilities;

  useEffect(() => {
    void api.peripheralsConfig().then(setCfg).catch(() => undefined);
    if (caps.onboardProfiles) {
      void api.mouseReadOnboard(info.id).then(setOnboard).catch(() => undefined);
    }
  }, [info.id, caps.onboardProfiles]);

  const device: DeviceConfig = cfg?.devices[info.id] ?? {
    deviceId: info.id,
    name: info.name,
    enabled: false,
    activeProfileId: "default",
    profiles: [],
  };
  const profile = device.profiles.find((p) => p.id === device.activeProfileId) ?? device.profiles[0];

  const save = useCallback(
    (next: DeviceConfig) => {
      void api
        .peripheralsSaveDevice(next)
        .then(setCfg)
        .catch((reason: unknown) => onToast(reason instanceof Error ? reason.message : "Не сохранилось"));
    },
    [onToast],
  );

  const patch = (change: Partial<MouseProfile>) => {
    const base = profile ?? emptyProfile();
    const merged = { ...base, ...change };
    save({
      ...device,
      enabled: true,
      activeProfileId: merged.id,
      profiles: [merged, ...device.profiles.filter((p) => p.id !== merged.id)],
    });
  };

  const hasGestures = !!caps.buttons?.supportsGestures;
  const gestureOn = profile?.buttons.some((b) => b.normal.kind === "gesture") ?? false;
  const thumbKind = profile?.thumbWheel?.kind ?? "native";

  return (
    <>
      <Section title="Lumen управляет устройством">
        <p className="m-0 text-[12px] leading-relaxed text-faint">
          {device.enabled
            ? "Профиль применён. При закрытии Lumen кнопки возвращаются в штатный режим."
            : "Пока не включено: устройство работает как в Windows. Примените пресет или измените любую настройку."}
        </p>
        <div className="flex flex-wrap gap-1.5">
          {hasGestures && (
            <button type="button" className={primaryButtonClass} onClick={() => save({ ...device, enabled: true, activeProfileId: "default", profiles: [optionsPlusProfile()] })}>
              Пресет «как в Options+»
            </button>
          )}
          {device.enabled && (
            <button type="button" className={ghostButtonClass} onClick={() => save({ ...device, enabled: false })}>
              Вернуть штатный режим
            </button>
          )}
        </div>
      </Section>

      {caps.dpi && (
        <Section title="Сенсор">
          <SliderRow
            label="DPI"
            value={profile?.dpi?.activeDpi ?? caps.dpi.currentDpi ?? 1000}
            min={caps.dpi.minDpi ?? 200}
            max={caps.dpi.maxDpi ?? 8000}
            step={caps.dpi.stepDpi ?? 50}
            onCommit={(dpi) => {
              void api.mouseSetDpi(info.id, dpi).catch((r: unknown) => onToast(r instanceof Error ? r.message : "DPI не применился"));
              patch({ dpi: { activeDpi: dpi, stages: profile?.dpi?.stages ?? [], shiftDpi: profile?.dpi?.shiftDpi ?? null } });
            }}
          />
          {caps.reportRate && caps.reportRate.length > 0 && (
            <Chips
              options={caps.reportRate.map((hz) => ({ id: hz, label: `${hz} Гц` }))}
              value={profile?.reportRate ?? null}
              onPick={(hz) => {
                void api.mouseSetReportRate(info.id, hz).catch(() => undefined);
                patch({ reportRate: hz });
              }}
            />
          )}
        </Section>
      )}

      {hasGestures && (
        <Section title="Кнопка жестов">
          <p className="m-0 text-[12px] leading-relaxed text-faint">
            Зажми кнопку и свайпни: влево/вправо — зона, вверх/вниз — окно в зоне, клик — рабочий стол.
          </p>
          <Chips
            options={[
              { id: "off", label: "Выкл" },
              { id: "on", label: "Жесты включены" },
            ]}
            value={gestureOn ? "on" : "off"}
            onPick={(mode) => {
              const rest = (profile?.buttons ?? []).filter((b) => b.cid !== 0x00c3);
              patch({ buttons: mode === "on" ? [...rest, optionsPlusProfile().buttons[0]] : rest });
            }}
          />
        </Section>
      )}

      {caps.thumbWheel && (
        <Section title="Боковое колесо">
          <Chips
            options={THUMB_OPTIONS}
            value={thumbKind}
            onPick={(kind) => {
              const mode: ThumbWheelMode =
                kind === "volume" || kind === "tabs"
                  ? { kind, stepUnits: 15, invert: false }
                  : kind === "horizontalScroll"
                    ? { kind, invert: false }
                    : { kind: "native" };
              patch({ thumbWheel: mode });
            }}
          />
        </Section>
      )}

      {caps.haptics && (
        <Section title="Виброотклик">
          <SliderRow
            label="Сила"
            value={profile?.haptics?.level ?? 45}
            min={0}
            max={100}
            suffix="%"
            onCommit={(level) =>
              patch({
                haptics: {
                  enabled: level > 0,
                  level,
                  powerSave: profile?.haptics?.powerSave ?? true,
                  onGesture: profile?.haptics?.onGesture ?? true,
                  gestureWaveform: profile?.haptics?.gestureWaveform ?? 4,
                },
              })
            }
          />
          <div className="flex flex-wrap gap-1.5">
            {[0, 4, 7, 10, 13].map((wave) => (
              <button key={wave} type="button" className={ghostButtonClass} onClick={() => void api.mouseTestHaptic(info.id, wave).catch(() => onToast("Вибро недоступно"))}>
                Тест {wave}
              </button>
            ))}
          </div>
        </Section>
      )}

      {onboard && (
        <Section title="Встроенный профиль мыши">
          <p className="m-0 font-mono text-[11px] leading-relaxed text-muted">
            {onboard.reportRateHz} Гц · DPI {onboard.dpiStages.join(" / ")} · кнопок {onboard.buttonCount} ·{" "}
            {onboard.onboardMode ? "onboard" : "host"}
          </p>
        </Section>
      )}
    </>
  );
}

const SLEEP_OPTIONS = [5, 15, 30, 60].map((m) => ({ id: m, label: `${m} мин` }));
const EQ_LABELS = ["80 Гц", "240 Гц", "750 Гц", "2.2 кГц", "6.6 кГц"];

function HeadsetDetail({ info, onToast }: { info: PeripheralInfo; onToast: (text: string) => void }) {
  const [state, setState] = useState<HeadsetState | null>(null);
  const run = (task: Promise<HeadsetState>) =>
    void task.then(setState).catch((r: unknown) => onToast(r instanceof Error ? r.message : "Не применилось"));

  useEffect(() => {
    run(api.headsetState(info.id));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [info.id]);

  if (!state) return <p className="px-1 text-[13px] text-muted">Читаю гарнитуру…</p>;
  const caps = info.capabilities;

  return (
    <>
      {!state.online && <p className="px-1 text-[12px] text-warn-soft">Гарнитура выключена — настройки сохранятся и применятся при включении.</p>}
      {caps.headsetEq && (
        <Section title="Эквалайзер (5 полос, в гарнитуре)">
          <Chips
            options={state.presets.map((p) => ({ id: p.id, label: p.name }))}
            value={state.eqPresetId}
            onPick={(id) => {
              const preset = state.presets.find((p) => p.id === id);
              if (preset) run(api.headsetSetEq(info.id, preset.bands, id));
            }}
          />
          {EQ_LABELS.map((label, band) => (
            <SliderRow
              key={label}
              label={label}
              value={state.eqBands[band] ?? 0}
              min={-12}
              max={12}
              suffix=" dB"
              onCommit={(gain) => {
                const bands = [...state.eqBands];
                bands[band] = gain;
                run(api.headsetSetEq(info.id, bands, "custom"));
              }}
            />
          ))}
        </Section>
      )}
      {caps.sidetone && (
        <Section title="Микрофон и слышимость">
          <SliderRow label="Sidetone" value={state.sidetone} min={0} max={100} suffix="%" onCommit={(level) => run(api.headsetSetSidetone(info.id, level))} />
          {state.micVolume != null && (
            <SliderRow label="Громк. микр." value={state.micVolume} min={0} max={100} suffix="%" onCommit={(v) => run(api.headsetSetMic(info.id, v, null))} />
          )}
          {state.micMuted != null && (
            <div className="flex items-center gap-2">
              <button type="button" className={state.micMuted ? primaryButtonClass : ghostButtonClass} onClick={() => run(api.headsetSetMic(info.id, null, !state.micMuted))}>
                {state.micMuted ? "Микрофон выключен" : "Выключить микрофон"}
              </button>
              {state.hwMicMuted != null && <span className="text-[11px] text-faint">кнопка на гарнитуре: {state.hwMicMuted ? "mute" : "вкл"}</span>}
            </div>
          )}
        </Section>
      )}
      {caps.autoSleep && (
        <Section title="Автовыключение">
          <Chips options={SLEEP_OPTIONS} value={state.autoSleepMinutes} onPick={(m) => run(api.headsetSetAutoSleep(info.id, m))} />
        </Section>
      )}
      <p className="m-0 px-1 text-[11px] leading-relaxed text-faint">
        Blue VO!CE и объёмный звук HX2E — софтовые фильтры G HUB, без него они не работают.
      </p>
    </>
  );
}

export function DeviceDetail({
  info,
  onBack,
  onToast,
}: {
  info: PeripheralInfo;
  onBack: () => void;
  onToast: (text: string) => void;
}) {
  const t = info.telemetry;
  return (
    <div className="flex h-full flex-col gap-2.5 overflow-auto pr-0.5">
      <div className="flex items-center gap-2">
        <button type="button" className={ghostButtonClass} onClick={onBack}>
          ← Назад
        </button>
        <div className="min-w-0 flex-1">
          <p className="m-0 truncate text-[14px] font-medium text-ink">{info.name}</p>
          <p className="m-0 font-mono text-[10px] text-faint">
            {info.transport}
            {info.firmware ? ` · ${info.firmware}` : ""}
            {info.capabilities.readOnly ? " · только чтение" : ""}
          </p>
        </div>
        <span className="font-mono text-[18px] text-ink">
          {t.percent ?? "—"}
          {t.percent != null && <span className="text-[11px] text-faint">%</span>}
          {t.charging && <span className="ml-1 text-[11px] text-signal">⚡</span>}
        </span>
      </div>

      {info.kind === "mouse" && <MouseDetail info={info} onToast={onToast} />}
      {info.kind === "headset" && <HeadsetDetail info={info} onToast={onToast} />}
      {info.kind === "keyboard" && (
        <Section title="Телеметрия">
          <p className="m-0 text-[12px] leading-relaxed text-muted">
            Заряд {t.percent ?? "—"}% · {t.charging ? "заряжается" : "от батареи"} · {t.wirelessActive ? "на связи" : "спит / нет ответа"}.
            Клавиатуры только читаются — биндов и ремапа здесь нет.
          </p>
        </Section>
      )}

      {info.features.length > 0 && (
        <details className="px-1 text-[11px] text-faint">
          <summary className="cursor-pointer">Фичи устройства ({info.features.length})</summary>
          <p className="mt-1 font-mono leading-relaxed">
            {info.features.map((f) => `${f.id.toString(16).padStart(4, "0")} ${f.name}`).join(" · ")}
          </p>
        </details>
      )}
    </div>
  );
}
