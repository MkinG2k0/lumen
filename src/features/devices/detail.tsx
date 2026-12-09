import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";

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
import {
  SettingToggle,
  ghostButtonClass,
  primaryButtonClass,
  settingsCardClass,
} from "@pages/settings/controls";
import { ActionPicker, GestureConstructor } from "./action-editor";
import {
  actionShortLabel,
  buttonsForMouse,
  defaultProfileForMouse,
  detectMouseVisual,
  findButtonBinding,
  stepUnitsToThumbWheelSpeed,
  thumbWheelSpeedToStepUnits,
  upsertButtonBinding,
} from "./mouse-catalog";
import { MouseStage, type StageTab, type StageTarget } from "./mouse-stage";

function Section({ title, right, children }: { title: string; right?: ReactNode; children: ReactNode }) {
  return (
    <section className={`${settingsCardClass} flex flex-col gap-2.5`}>
      <div className="flex items-center justify-between gap-2">
        <h3 className="m-0 text-[12px] font-medium tracking-tight text-ink">{title}</h3>
        {right}
      </div>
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
  const pct = max > min ? ((local - min) / (max - min)) * 100 : 0;
  return (
    <label className="flex items-center gap-2.5 text-[12px] text-muted">
      <span className="w-[104px] shrink-0">{label}</span>
      <input
        type="range"
        className="w-full"
        min={min}
        max={max}
        step={step}
        value={local}
        style={{ "--fill": `${Math.max(0, Math.min(100, pct))}%` } as React.CSSProperties}
        onChange={(event) => {
          const next = Number(event.target.value);
          setLocal(next);
          window.clearTimeout(timer.current);
          timer.current = window.setTimeout(() => onCommit(next), 220);
        }}
      />
      <span className="w-[54px] shrink-0 text-right font-mono text-[11px] text-ink">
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
  { id: "volume", label: "Громкость" },
  { id: "tabs", label: "Вкладки" },
  { id: "horizontalScroll", label: "Гор. скролл" },
  { id: "native", label: "Как есть" },
];

function MouseDetail({ info, onToast }: { info: PeripheralInfo; onToast: (text: string) => void }) {
  const [cfg, setCfg] = useState<PeripheralsConfig | null>(null);
  const [onboard, setOnboard] = useState<OnboardSummary | null>(null);
  const caps = info.capabilities;
  const visual = detectMouseVisual(info);
  const mouseButtons = useMemo(() => buttonsForMouse(info), [info]);

  const [tab, setTab] = useState<StageTab>("buttons");
  const [selected, setSelected] = useState<StageTarget>(() =>
    mouseButtons.length > 0 ? { kind: "button", cid: mouseButtons[0].cid } : { kind: "dpi" },
  );

  useEffect(() => {
    setTab("buttons");
    setSelected(mouseButtons.length > 0 ? { kind: "button", cid: mouseButtons[0].cid } : { kind: "dpi" });
  }, [info.id, mouseButtons]);

  useEffect(() => {
    void api.peripheralsConfig().then(setCfg).catch(() => undefined);
    if (caps.onboardProfiles) {
      void api.mouseReadOnboard(info.id).then(setOnboard).catch(() => undefined);
    }
  }, [info.id, caps.onboardProfiles]);

  const defaultProfile = useMemo(() => defaultProfileForMouse(info), [info]);

  const device: DeviceConfig = cfg?.devices[info.id] ?? {
    deviceId: info.id,
    name: info.name,
    enabled: false,
    activeProfileId: "default",
    profiles: [],
  };
  const savedProfile = device.profiles.find((p) => p.id === device.activeProfileId) ?? device.profiles[0];
  const profile: MouseProfile = savedProfile ?? defaultProfile;

  const save = useCallback(
    (next: DeviceConfig) => {
      void api
        .peripheralsSaveDevice(next)
        .then(setCfg)
        .catch((reason: unknown) => onToast(reason instanceof Error ? reason.message : "Не сохранилось"));
    },
    [onToast],
  );

  const patch = useCallback(
    (change: Partial<MouseProfile>) => {
      const base = savedProfile ?? defaultProfile;
      const merged: MouseProfile = { ...base, ...change };
      save({
        ...device,
        enabled: true,
        activeProfileId: merged.id,
        profiles: [merged, ...device.profiles.filter((p) => p.id !== merged.id)],
      });
    },
    [savedProfile, defaultProfile, save, device],
  );

  const activeDpi = profile.dpi?.activeDpi ?? caps.dpi?.currentDpi ?? 800;
  const smartShift = profile.smartShift ?? { enabled: true, mode: "ratchet" as const, threshold: 83, torque: 75 };
  const hiResWheel = profile.hiResWheel ?? { hires: true, invert: false };
  const thumbWheel = profile.thumbWheel ?? { kind: "volume" as const, stepUnits: 15, invert: false };
  const thumbSpeed =
    thumbWheel.kind === "volume" || thumbWheel.kind === "tabs" || thumbWheel.kind === "custom"
      ? stepUnitsToThumbWheelSpeed(thumbWheel.stepUnits)
      : 50;
  const thumbInvert = thumbWheel.kind === "native" ? false : thumbWheel.invert;

  const selectedButton =
    selected.kind === "button"
      ? mouseButtons.find((b) => b.cid === selected.cid) ?? mouseButtons[0]
      : undefined;
  const selectedBinding = selectedButton ? findButtonBinding(profile, selectedButton.cid) : undefined;
  const selectedAction: ActionSpec = selectedBinding?.normal ?? { kind: "default" };

  const updateButtonAction = (cid: number, nextAction: ActionSpec) => {
    patch({ buttons: upsertButtonBinding(profile.buttons, cid, nextAction) });
  };

  const updateButtonHaptic = (cid: number, enabled: boolean) => {
    const current = findButtonBinding(profile, cid)?.normal ?? { kind: "default" };
    patch({ buttons: upsertButtonBinding(profile.buttons, cid, current, enabled) });
  };

  const handleStageSelect = (next: StageTarget) => {
    setSelected(next);
    if (next.kind === "wheel" || next.kind === "dpi" || next.kind === "haptics") {
      setTab("scroll");
    } else if (next.kind === "button") {
      setTab("buttons");
    }
  };

  const showScrollTab = Boolean(caps.smartShift || caps.hiResWheel || caps.thumbWheel || caps.dpi || caps.haptics);

  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-[12px] border border-line bg-surface px-2.5 py-2">
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            className={tab === "buttons" ? primaryButtonClass : ghostButtonClass}
            onClick={() => {
              setTab("buttons");
              if (selected.kind !== "button" && selected.kind !== "thumbWheel" && mouseButtons.length > 0) {
                setSelected({ kind: "button", cid: mouseButtons[0].cid });
              }
            }}
          >
            Кнопки
          </button>
          {showScrollTab && (
            <button
              type="button"
              className={tab === "scroll" ? primaryButtonClass : ghostButtonClass}
              onClick={() => {
                setTab("scroll");
                if (caps.smartShift || caps.hiResWheel) setSelected({ kind: "wheel" });
                else setSelected({ kind: "dpi" });
              }}
            >
              {caps.smartShift ? "Скролл и DPI" : "Сенсор и DPI"}
            </button>
          )}
        </div>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            className={`${device.enabled ? ghostButtonClass : primaryButtonClass} !px-2.5 !py-1 !text-[11px]`}
            onClick={() =>
              save({
                ...device,
                enabled: true,
                activeProfileId: "default",
                profiles: [defaultProfile],
              })
            }
          >
            {device.enabled ? "Сбросить дефолт" : "Применить дефолт"}
          </button>
          {device.enabled && (
            <button
              type="button"
              className={`${ghostButtonClass} !px-2.5 !py-1 !text-[11px]`}
              onClick={() => save({ ...device, enabled: false })}
            >
              Штатный режим
            </button>
          )}
        </div>
      </div>

      <MouseStage info={info} profile={profile} tab={tab} selected={selected} onSelect={handleStageSelect} />

      {!device.enabled && (
        <p className="m-0 px-1 text-[11px] leading-relaxed text-faint">
          Показаны настройки по умолчанию. Нажми «Применить дефолт» или измени любой параметр — Lumen возьмёт управление
          и вернёт штатный режим при закрытии.
        </p>
      )}

      {tab === "buttons" && (
        <>
          {mouseButtons.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {mouseButtons.map((btn) => {
                const isSelected = selected.kind === "button" && selected.cid === btn.cid;
                const bound = findButtonBinding(profile, btn.cid);
                const summary = actionShortLabel(bound?.normal, btn.defaultLabel);
                return (
                  <button
                    key={btn.cid}
                    type="button"
                    className={`${isSelected ? primaryButtonClass : ghostButtonClass} !px-2.5 !py-1 !text-[11px]`}
                    onClick={() => setSelected({ kind: "button", cid: btn.cid })}
                  >
                    <span>{btn.shortLabel}</span>
                    <span className="opacity-65">· {summary}</span>
                  </button>
                );
              })}
              {caps.thumbWheel && (
                <button
                  type="button"
                  className={`${selected.kind === "thumbWheel" ? primaryButtonClass : ghostButtonClass} !px-2.5 !py-1 !text-[11px]`}
                  onClick={() => setSelected({ kind: "thumbWheel" })}
                >
                  Бок. колесо
                </button>
              )}
            </div>
          )}

          {selected.kind === "button" && selectedButton && (
            <Section
              title={selectedButton.label}
              right={
                <span className="font-mono text-[10px] text-faint">
                  CID 0x{selectedButton.cid.toString(16).toUpperCase().padStart(4, "0")}
                </span>
              }
            >
              <p className="m-0 text-[11.5px] leading-relaxed text-faint">{selectedButton.hint}</p>

              <ActionPicker
                value={selectedAction}
                allowGesture={Boolean(caps.buttons?.supportsGestures && selectedButton.supportsGesture)}
                onChange={(nextAction) => updateButtonAction(selectedButton.cid, nextAction)}
              />

              {selectedButton.isHapticPad && caps.haptics && selectedAction.kind !== "gesture" && (
                <SettingToggle
                  label="Виброотклик при нажатии"
                  hint="Короткий тактильный импульс при срабатывании вибро-кнопки."
                  on={selectedBinding?.haptic !== false}
                  onToggle={() => updateButtonHaptic(selectedButton.cid, selectedBinding?.haptic === false)}
                />
              )}

              {selectedAction.kind === "gesture" && (
                <GestureConstructor
                  value={selectedAction}
                  dpi={activeDpi}
                  hasHaptics={Boolean(caps.haptics)}
                  onChange={(nextGesture) => updateButtonAction(selectedButton.cid, nextGesture)}
                />
              )}
            </Section>
          )}

          {selected.kind === "thumbWheel" && caps.thumbWheel && (
            <ThumbWheelSection
              thumbWheel={thumbWheel}
              thumbSpeed={thumbSpeed}
              thumbInvert={thumbInvert}
              onPatch={patch}
            />
          )}

          {visual === "generic" && mouseButtons.length === 0 && (
            <Section title="Кнопки">
              <p className="m-0 text-[12px] text-faint">
                У этого устройства не обнаружены переназначаемые кнопки HID++.
              </p>
            </Section>
          )}
        </>
      )}

      {tab === "scroll" && (
        <>
          {(caps.smartShift || caps.hiResWheel) && (
            <Section title="Колёсико прокрутки (MagSpeed)">
              {caps.hiResWheel && (
                <div className="flex flex-col gap-1.5">
                  <span className="text-[11px] text-muted">Направление прокрутки</span>
                  <Chips
                    options={[
                      { id: "standard", label: "Стандартное" },
                      { id: "reverse", label: "Обратное" },
                    ]}
                    value={hiResWheel.invert ? "reverse" : "standard"}
                    onPick={(dir) => patch({ hiResWheel: { ...hiResWheel, invert: dir === "reverse" } })}
                  />
                </div>
              )}

              {caps.smartShift?.tunableTorque && (
                <SliderRow
                  label="Усилие прокрутки"
                  value={smartShift.torque}
                  min={1}
                  max={100}
                  suffix="%"
                  onCommit={(torque) => patch({ smartShift: { ...smartShift, torque } })}
                />
              )}

              {caps.hiResWheel && (
                <SettingToggle
                  label="Плавная прокрутка"
                  hint="Равномерное перемещение страниц высокого разрешения (Hi-Res)."
                  on={hiResWheel.hires}
                  onToggle={() => patch({ hiResWheel: { ...hiResWheel, hires: !hiResWheel.hires } })}
                />
              )}

              {caps.smartShift && (
                <>
                  <SettingToggle
                    label="SmartShift"
                    hint="Автоматически переключает колесо из построчного режима в свободное вращение при быстром рывке."
                    on={smartShift.enabled}
                    onToggle={() =>
                      patch({
                        smartShift: {
                          ...smartShift,
                          enabled: !smartShift.enabled,
                          mode: !smartShift.enabled ? "ratchet" : smartShift.mode,
                        },
                      })
                    }
                  />

                  {smartShift.enabled ? (
                    <SliderRow
                      label="Чувствительность"
                      value={smartShift.threshold}
                      min={0}
                      max={100}
                      suffix="%"
                      onCommit={(threshold) => patch({ smartShift: { ...smartShift, threshold } })}
                    />
                  ) : (
                    <div className="flex flex-col gap-1.5">
                      <span className="text-[11px] text-muted">Режим колеса</span>
                      <Chips
                        options={[
                          { id: "ratchet", label: "Построчный (трещотка)" },
                          { id: "freespin", label: "Свободная прокрутка" },
                        ]}
                        value={smartShift.mode}
                        onPick={(mode) => patch({ smartShift: { ...smartShift, mode } })}
                      />
                    </div>
                  )}
                </>
              )}
            </Section>
          )}

          {caps.thumbWheel && (
            <ThumbWheelSection
              thumbWheel={thumbWheel}
              thumbSpeed={thumbSpeed}
              thumbInvert={thumbInvert}
              onPatch={patch}
            />
          )}

          {caps.dpi && (
            <Section title="Скорость указателя (DPI)">
              <SliderRow
                label="DPI"
                value={activeDpi}
                min={caps.dpi.minDpi ?? 200}
                max={caps.dpi.maxDpi ?? 8000}
                step={caps.dpi.stepDpi ?? 50}
                onCommit={(dpi) => {
                  void api.mouseSetDpi(info.id, dpi).catch((r: unknown) => onToast(r instanceof Error ? r.message : "DPI не применился"));
                  patch({ dpi: { activeDpi: dpi, stages: profile.dpi?.stages ?? [400, 800, 1600, 3200], shiftDpi: profile.dpi?.shiftDpi ?? null } });
                }}
              />
              {caps.reportRate && caps.reportRate.length > 0 && (
                <div className="flex flex-col gap-1.5">
                  <span className="text-[11px] text-muted">Частота опроса</span>
                  <Chips
                    options={caps.reportRate.map((hz) => ({ id: hz, label: `${hz} Гц` }))}
                    value={profile.reportRate ?? null}
                    onPick={(hz) => {
                      void api.mouseSetReportRate(info.id, hz).catch(() => undefined);
                      patch({ reportRate: hz });
                    }}
                  />
                </div>
              )}
            </Section>
          )}

          {caps.haptics && (
            <Section title="Виброотклик">
              <SliderRow
                label="Сила"
                value={profile.haptics?.level ?? 45}
                min={0}
                max={100}
                suffix="%"
                onCommit={(level) =>
                  patch({
                    haptics: {
                      enabled: level > 0,
                      level,
                      powerSave: profile.haptics?.powerSave ?? true,
                      onGesture: profile.haptics?.onGesture ?? true,
                      gestureWaveform: profile.haptics?.gestureWaveform ?? 4,
                    },
                  })
                }
              />
              <div className="flex flex-wrap gap-1.5">
                {[0, 4, 7, 10, 13].map((wave) => (
                  <button
                    key={wave}
                    type="button"
                    className={ghostButtonClass}
                    onClick={() => void api.mouseTestHaptic(info.id, wave).catch(() => onToast("Вибро недоступно"))}
                  >
                    Тест {wave}
                  </button>
                ))}
              </div>
            </Section>
          )}
        </>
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

function ThumbWheelSection({
  thumbWheel,
  thumbSpeed,
  thumbInvert,
  onPatch,
}: {
  thumbWheel: ThumbWheelMode;
  thumbSpeed: number;
  thumbInvert: boolean;
  onPatch: (change: Partial<MouseProfile>) => void;
}) {
  const applyMode = (kind: ThumbWheelMode["kind"], speedPct: number, invert: boolean) => {
    const stepUnits = thumbWheelSpeedToStepUnits(speedPct);
    const mode: ThumbWheelMode =
      kind === "volume" || kind === "tabs"
        ? { kind, stepUnits, invert }
        : kind === "horizontalScroll"
          ? { kind, invert }
          : { kind: "native" };
    onPatch({ thumbWheel: mode });
  };

  return (
    <Section title="Колёсико для большого пальца">
      <Chips
        options={THUMB_OPTIONS}
        value={thumbWheel.kind}
        onPick={(kind) => applyMode(kind, thumbSpeed, thumbInvert)}
      />
      {(thumbWheel.kind === "volume" || thumbWheel.kind === "tabs") && (
        <SliderRow
          label="Скорость"
          value={thumbSpeed}
          min={10}
          max={100}
          step={5}
          suffix="%"
          onCommit={(nextSpeed) => applyMode(thumbWheel.kind, nextSpeed, thumbInvert)}
        />
      )}
      {thumbWheel.kind !== "native" && (
        <div className="flex flex-col gap-1.5">
          <span className="text-[11px] text-muted">Направление прокрутки</span>
          <Chips
            options={[
              { id: "standard", label: "По умолчанию" },
              { id: "reverse", label: "Обратное" },
            ]}
            value={thumbInvert ? "reverse" : "standard"}
            onPick={(dir) => applyMode(thumbWheel.kind, thumbSpeed, dir === "reverse")}
          />
        </div>
      )}
    </Section>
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
      {!state.online && (
        <p className="px-1 text-[12px] text-warn-soft">
          Гарнитура выключена — настройки сохранятся и применятся при включении.
        </p>
      )}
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
          <SliderRow
            label="Sidetone"
            value={state.sidetone}
            min={0}
            max={100}
            suffix="%"
            onCommit={(level) => run(api.headsetSetSidetone(info.id, level))}
          />
          {state.micVolume != null && (
            <SliderRow
              label="Громк. микр."
              value={state.micVolume}
              min={0}
              max={100}
              suffix="%"
              onCommit={(v) => run(api.headsetSetMic(info.id, v, null))}
            />
          )}
          {state.micMuted != null && (
            <div className="flex items-center gap-2">
              <button
                type="button"
                className={state.micMuted ? primaryButtonClass : ghostButtonClass}
                onClick={() => run(api.headsetSetMic(info.id, null, !state.micMuted))}
              >
                {state.micMuted ? "Микрофон выключен" : "Выключить микрофон"}
              </button>
              {state.hwMicMuted != null && (
                <span className="text-[11px] text-faint">кнопка на гарнитуре: {state.hwMicMuted ? "mute" : "вкл"}</span>
              )}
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
            Заряд {t.percent ?? "—"}% · {t.charging ? "заряжается" : "от батареи"} ·{" "}
            {t.wirelessActive ? "на связи" : "спит / нет ответа"}. Клавиатуры только читаются — биндов и ремапа здесь нет.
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
