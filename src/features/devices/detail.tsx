import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";

import { api } from "@shared/api";
import { notify } from "@shared/notifications";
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
} from "@pages/settings/controls";
import { ActionPicker, GestureConstructor, RadialMenuConstructor, WaveformSelect } from "./action-editor";
import {
  DEFAULT_ALERTS_CONFIG,
  DEFAULT_EDGES_CONFIG,
  actionShortLabel,
  buttonsForMouse,
  defaultProfileForMouse,
  detectMouseVisual,
  findButtonBinding,
  forceThresholdPreset,
  normalizeHapticsConfig,
  profileHasHostOnlyActions,
  stepUnitsToThumbWheelSpeed,
  thumbWheelSpeedToStepUnits,
  upsertButtonBinding,
  type ForceSensingCap,
} from "./mouse-catalog";
import { MouseStage, type StageTab, type StageTarget } from "./mouse-stage";

function Section({ title, right, children }: { title: string; right?: ReactNode; children: ReactNode }) {
  return (
    <section className="aw-widget flex shrink-0 flex-col gap-2.5 rounded-[18px] border border-line bg-surface p-3">
      <div className="flex items-center justify-between gap-2">
        <h3 className="m-0 text-[10.5px] font-semibold uppercase tracking-[0.08em] text-faint">{title}</h3>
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

function MouseDetail({ info }: { info: PeripheralInfo }) {
  const [cfg, setCfg] = useState<PeripheralsConfig | null>(null);
  const [onboard, setOnboard] = useState<OnboardSummary | null>(null);
  const [flashingOnboard, setFlashingOnboard] = useState(false);
  const [confirmReset, setConfirmReset] = useState(false);
  const caps = info.capabilities;
  const visual = detectMouseVisual(info);
  const mouseButtons = useMemo(() => buttonsForMouse(info), [info]);

  const [tab, setTab] = useState<StageTab>("buttons");
  const [selected, setSelected] = useState<StageTarget>(() =>
    mouseButtons.length > 0 ? { kind: "button", cid: mouseButtons[0].cid } : { kind: "dpi" },
  );
  const lastDeviceId = useRef(info.id);
  const stripRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (lastDeviceId.current === info.id) return;
    lastDeviceId.current = info.id;
    setTab("buttons");
    setSelected(mouseButtons.length > 0 ? { kind: "button", cid: mouseButtons[0].cid } : { kind: "dpi" });
  }, [info.id, mouseButtons]);

  useEffect(() => {
    if (tab !== "buttons") return;
    const key = selected.kind === "button" ? `btn:${selected.cid}` : selected.kind;
    const el = stripRef.current?.querySelector<HTMLElement>(`[data-strip-key="${key}"]`);
    el?.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
  }, [selected, tab]);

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

  const save = useCallback((next: DeviceConfig) => {
    void api
      .peripheralsSaveDevice(next)
      .then(setCfg)
      .catch((reason: unknown) =>
        notify.fromError(reason, "Не сохранилось", { source: "Устройства" }),
      );
  }, []);

  const patch = useCallback(
    (change: Partial<MouseProfile>) => {
      const base = savedProfile ?? defaultProfile;
      const merged: MouseProfile = { ...base, ...change };
      // Если пользователь правит настройки после записи в память, переводим профиль в активный режим ПК
      // (пока он снова не нажмёт «Записать в память»).
      if (change.onboardMode === undefined && merged.onboardMode === true) {
        merged.onboardMode = false;
      }
      save({
        ...device,
        enabled: true,
        activeProfileId: merged.id,
        profiles: [merged, ...device.profiles.filter((p) => p.id !== merged.id)],
      });
    },
    [savedProfile, defaultProfile, save, device],
  );

  const writeOnboard = useCallback(() => {
    if (flashingOnboard) return;
    if (profileHasHostOnlyActions(profile)) {
      notify.warn(
        "Только в режиме ПК",
        "Действия Lumen и жесты работают только в режиме ПК — выбери системные/медиа/хоткей",
        { source: "Устройства" },
      );
      return;
    }
    setFlashingOnboard(true);
    void api
      .mouseWriteOnboard(info.id, profile)
      .then((summary) => {
        setOnboard(summary);
        const merged: MouseProfile = {
          ...(savedProfile ?? defaultProfile),
          reportRate: summary.reportRateHz,
          dpi: {
            activeDpi: summary.dpiStages[summary.defaultDpiIndex] ?? profile.dpi?.activeDpi ?? 800,
            stages: summary.dpiStages,
            shiftDpi: summary.dpiStages[summary.shiftDpiIndex] ?? profile.dpi?.shiftDpi ?? null,
          },
          onboardMode: true,
        };
        save({
          ...device,
          enabled: true,
          activeProfileId: merged.id,
          profiles: [merged, ...device.profiles.filter((p) => p.id !== merged.id)],
        });
        notify.success("Профиль записан в память мыши", undefined, { source: "Устройства" });
      })
      .catch((reason: unknown) => {
        notify.fromError(reason, "Не удалось записать в память", { source: "Устройства" });
      })
      .finally(() => setFlashingOnboard(false));
  }, [flashingOnboard, profile, info.id, savedProfile, defaultProfile, save, device]);

  const activeDpi = profile.dpi?.activeDpi ?? caps.dpi?.currentDpi ?? 800;
  const smartShift = profile.smartShift ?? { enabled: true, mode: "ratchet" as const, threshold: 83, torque: 75 };
  const hiResWheel = profile.hiResWheel ?? { hires: true, invert: false };
  const thumbWheel = profile.thumbWheel ?? { kind: "volume" as const, stepUnits: 15, invert: false };
  const haptics = normalizeHapticsConfig(profile.haptics);
  const alerts = haptics.alerts ?? DEFAULT_ALERTS_CONFIG;
  const edges = haptics.edges ?? DEFAULT_EDGES_CONFIG;
  const testHaptic = useCallback(
    (wave: number) => {
      void api
        .mouseTestHaptic(info.id, wave)
        .catch(() => notify.warn("Вибро недоступно", undefined, { source: "Устройства" }));
    },
    [info.id],
  );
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
  useEffect(() => {
    if (!confirmReset) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setConfirmReset(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [confirmReset]);

  const activeScrollKind: "wheel" | "thumbWheel" | "dpi" | "haptics" = (() => {
    if (selected.kind === "wheel" && (caps.smartShift || caps.hiResWheel)) return "wheel";
    if (selected.kind === "thumbWheel" && caps.thumbWheel) return "thumbWheel";
    if (selected.kind === "dpi" && caps.dpi) return "dpi";
    if (selected.kind === "haptics" && caps.haptics) return "haptics";
    if (caps.smartShift || caps.hiResWheel) return "wheel";
    if (caps.dpi) return "dpi";
    if (caps.thumbWheel) return "thumbWheel";
    return "haptics";
  })();

  return (
    <>
      <div className="aw-widget flex shrink-0 flex-wrap items-center justify-between gap-2 rounded-[18px] border border-line bg-surface px-2.5 py-2">
        <div className="flex items-center gap-0.5 rounded-xl bg-panel p-0.5">
          <button
            type="button"
            aria-pressed={tab === "buttons"}
            className="rounded-[9px] px-2.5 py-1 text-[11.5px] font-medium text-muted transition-colors hover:text-ink aria-pressed:bg-raised aria-pressed:text-ink"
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
              aria-pressed={tab === "scroll"}
              className="rounded-[9px] px-2.5 py-1 text-[11.5px] font-medium text-muted transition-colors hover:text-ink aria-pressed:bg-raised aria-pressed:text-ink"
              onClick={() => {
                setTab("scroll");
                if (
                  selected.kind !== "wheel" &&
                  selected.kind !== "thumbWheel" &&
                  selected.kind !== "dpi" &&
                  selected.kind !== "haptics"
                ) {
                  if (caps.smartShift || caps.hiResWheel) setSelected({ kind: "wheel" });
                  else if (caps.dpi) setSelected({ kind: "dpi" });
                  else if (caps.thumbWheel) setSelected({ kind: "thumbWheel" });
                  else setSelected({ kind: "haptics" });
                }
              }}
            >
              {caps.smartShift ? "Скролл и DPI" : "Сенсор и DPI"}
            </button>
          )}
        </div>
        <div className="flex items-center gap-1.5">
          {caps.onboardProfiles && (onboard?.writable ?? true) && (
            <button
              type="button"
              disabled={flashingOnboard}
              className={`${profile.onboardMode ? primaryButtonClass : ghostButtonClass} !px-2.5 !py-1 !text-[11px]`}
              onClick={writeOnboard}
            >
              {flashingOnboard ? "Записываю…" : "Записать в память"}
            </button>
          )}
          <button
            type="button"
            className={`${device.enabled ? ghostButtonClass : primaryButtonClass} !px-2.5 !py-1 !text-[11px]`}
            onClick={() => {
              if (device.enabled) {
                setConfirmReset(true);
                return;
              }
              save({
                ...device,
                enabled: true,
                activeProfileId: "default",
                profiles: [defaultProfile],
              });
            }}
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
            <div
              ref={stripRef}
              onWheel={(event) => {
                if (Math.abs(event.deltaY) > Math.abs(event.deltaX) && event.currentTarget.scrollWidth > event.currentTarget.clientWidth) {
                  event.currentTarget.scrollLeft += event.deltaY;
                  event.preventDefault();
                }
              }}
              className="flex shrink-0 items-center gap-1.5 overflow-x-auto pb-1.5 [&::-webkit-scrollbar]:h-1"
            >
              {mouseButtons.map((btn) => {
                const isSelected = selected.kind === "button" && selected.cid === btn.cid;
                const bound = findButtonBinding(profile, btn.cid);
                const summary = actionShortLabel(bound?.normal, btn.defaultLabel);
                return (
                  <button
                    key={btn.cid}
                    data-strip-key={`btn:${btn.cid}`}
                    type="button"
                    className={`${isSelected ? primaryButtonClass : ghostButtonClass} shrink-0 whitespace-nowrap !px-2.5 !py-1 !text-[11px]`}
                    onClick={() => setSelected({ kind: "button", cid: btn.cid })}
                  >
                    <span>{btn.shortLabel}</span>
                    <span className="opacity-65">· {summary}</span>
                  </button>
                );
              })}
              {caps.thumbWheel && (
                <button
                  data-strip-key="thumbWheel"
                  type="button"
                  className={`${selected.kind === "thumbWheel" ? primaryButtonClass : ghostButtonClass} shrink-0 whitespace-nowrap !px-2.5 !py-1 !text-[11px]`}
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

              {selectedButton.isHapticPad && caps.haptics && selectedAction.kind !== "gesture" && selectedAction.kind !== "radialMenu" && (
                <SettingToggle
                  label="Виброотклик при нажатии"
                  hint="Короткий тактильный импульс при срабатывании вибро-кнопки."
                  on={selectedBinding?.haptic !== false}
                  onToggle={() => updateButtonHaptic(selectedButton.cid, selectedBinding?.haptic === false)}
                />
              )}

              {selectedButton.isHapticPad && caps.forceSensing && (
                <ForceSensitivityControl
                  cap={caps.forceSensing}
                  value={profile.forceThreshold}
                  onChange={(forceThreshold) => patch({ forceThreshold })}
                />
              )}

              {selectedAction.kind === "gesture" && (
                <GestureConstructor
                  value={selectedAction}
                  dpi={activeDpi}
                  hasHaptics={Boolean(caps.haptics)}
                  gestureWaveform={haptics.gestureWaveform}
                  onWaveformChange={(gestureWaveform) => patch({ haptics: { ...haptics, gestureWaveform } })}
                  onTestWaveform={testHaptic}
                  onChange={(nextGesture) => updateButtonAction(selectedButton.cid, nextGesture)}
                />
              )}

              {selectedAction.kind === "radialMenu" && (
                <RadialMenuConstructor
                  value={selectedAction}
                  hasHaptics={Boolean(caps.haptics)}
                  onTestWaveform={testHaptic}
                  onChange={(nextRadial) => updateButtonAction(selectedButton.cid, nextRadial)}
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
          {visual === "generic" && (
            <div className="flex shrink-0 flex-wrap items-center gap-1.5">
              {(caps.smartShift || caps.hiResWheel) && (
                <button
                  type="button"
                  className={`${activeScrollKind === "wheel" ? primaryButtonClass : ghostButtonClass} !px-2.5 !py-1 !text-[11px]`}
                  onClick={() => setSelected({ kind: "wheel" })}
                >
                  Колёсико
                </button>
              )}
              {caps.thumbWheel && (
                <button
                  type="button"
                  className={`${activeScrollKind === "thumbWheel" ? primaryButtonClass : ghostButtonClass} !px-2.5 !py-1 !text-[11px]`}
                  onClick={() => setSelected({ kind: "thumbWheel" })}
                >
                  Бок. колесо
                </button>
              )}
              {caps.dpi && (
                <button
                  type="button"
                  className={`${activeScrollKind === "dpi" ? primaryButtonClass : ghostButtonClass} !px-2.5 !py-1 !text-[11px]`}
                  onClick={() => setSelected({ kind: "dpi" })}
                >
                  Указатель
                </button>
              )}
              {caps.haptics && (
                <button
                  type="button"
                  className={`${activeScrollKind === "haptics" ? primaryButtonClass : ghostButtonClass} !px-2.5 !py-1 !text-[11px]`}
                  onClick={() => setSelected({ kind: "haptics" })}
                >
                  Виброотклик
                </button>
              )}
            </div>
          )}

          {activeScrollKind === "wheel" && (caps.smartShift || caps.hiResWheel) && (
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
                <div className="flex flex-col gap-1">
                  <SliderRow
                    label="Усилие трещотки"
                    value={smartShift.torque}
                    min={1}
                    max={100}
                    suffix="%"
                    onCommit={(torque) => patch({ smartShift: { ...smartShift, torque } })}
                  />
                  <span className="text-[10.5px] text-faint">
                    Жёсткость магнитных щелчков колеса (на скорость прокрутки не влияет).
                  </span>
                </div>
              )}

              {caps.hiResWheel && (
                <SettingToggle
                  label="Плавная прокрутка"
                  hint="Разбивает каждый шаг колеса на микрошаги высокого разрешения (Hi-Res) с сохранением обычной скорости."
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

          {activeScrollKind === "thumbWheel" && caps.thumbWheel && (
            <ThumbWheelSection
              thumbWheel={thumbWheel}
              thumbSpeed={thumbSpeed}
              thumbInvert={thumbInvert}
              onPatch={patch}
            />
          )}

          {activeScrollKind === "dpi" && caps.dpi && (
            <Section title="Скорость указателя (DPI)">
              <SliderRow
                label="DPI"
                value={activeDpi}
                min={caps.dpi.minDpi ?? 200}
                max={caps.dpi.maxDpi ?? 8000}
                step={caps.dpi.stepDpi ?? 50}
                onCommit={(dpi) => {
                  void api
                    .mouseSetDpi(info.id, dpi)
                    .catch((r: unknown) =>
                      notify.fromError(r, "DPI не применился", { source: "Устройства" }),
                    );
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

          {activeScrollKind === "haptics" && caps.haptics && (
            <Section title="Виброотклик">
              <SliderRow
                label="Сила"
                value={haptics.level}
                min={0}
                max={100}
                suffix="%"
                onCommit={(level) =>
                  patch({
                    haptics: {
                      ...haptics,
                      enabled: level > 0,
                      level,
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
                    onClick={() => testHaptic(wave)}
                  >
                    Тест {wave}
                  </button>
                ))}
              </div>

              <div className="flex flex-col gap-2 border-t border-line pt-2.5">
                <span className="text-[11.5px] font-medium text-ink">Уведомления о железе</span>
                <SettingToggle
                  label="ИБП перешёл на батарею"
                  hint="Тактильный сигнал на мышке при переходе ИБП на питание от батареи."
                  on={alerts.onUpsBattery}
                  onToggle={() =>
                    patch({
                      haptics: {
                        ...haptics,
                        alerts: { ...alerts, onUpsBattery: !alerts.onUpsBattery },
                      },
                    })
                  }
                />
                {alerts.onUpsBattery && (
                  <div className="grid grid-cols-[110px_minmax(0,1fr)] items-center gap-2 px-1">
                    <span className="text-[11.5px] text-muted">Волна ИБП</span>
                    <WaveformSelect
                      compact
                      value={alerts.upsWaveform}
                      onChange={(upsWaveform) =>
                        patch({ haptics: { ...haptics, alerts: { ...alerts, upsWaveform } } })
                      }
                      onTest={testHaptic}
                    />
                  </div>
                )}

                <SettingToggle
                  label="Низкий заряд мыши"
                  hint="Однократный сигнал при падении заряда мыши ниже заданного порога."
                  on={alerts.onLowMouseBattery}
                  onToggle={() =>
                    patch({
                      haptics: {
                        ...haptics,
                        alerts: { ...alerts, onLowMouseBattery: !alerts.onLowMouseBattery },
                      },
                    })
                  }
                />
                {alerts.onLowMouseBattery && (
                  <div className="flex flex-col gap-2 px-1">
                    <SliderRow
                      label="Порог заряда"
                      value={alerts.lowMouseBatteryPercent}
                      min={5}
                      max={50}
                      step={1}
                      suffix="%"
                      onCommit={(lowMouseBatteryPercent) =>
                        patch({
                          haptics: {
                            ...haptics,
                            alerts: { ...alerts, lowMouseBatteryPercent },
                          },
                        })
                      }
                    />
                    <div className="grid grid-cols-[110px_minmax(0,1fr)] items-center gap-2">
                      <span className="text-[11.5px] text-muted">Волна заряда</span>
                      <WaveformSelect
                        compact
                        value={alerts.lowBatteryWaveform}
                        onChange={(lowBatteryWaveform) =>
                          patch({
                            haptics: { ...haptics, alerts: { ...alerts, lowBatteryWaveform } },
                          })
                        }
                        onTest={testHaptic}
                      />
                    </div>
                  </div>
                )}
              </div>

              <div className="flex flex-col gap-2 border-t border-line pt-2.5">
                <span className="text-[11.5px] font-medium text-ink">Тактильные края</span>
                <SettingToggle
                  label="Упор громкости (0% / 100%)"
                  hint="Щелчок при достижении 0%, Mute или 100% боковым колесом."
                  on={edges.volumeBounds}
                  onToggle={() =>
                    patch({
                      haptics: {
                        ...haptics,
                        edges: { ...edges, volumeBounds: !edges.volumeBounds },
                      },
                    })
                  }
                />
                {edges.volumeBounds && (
                  <div className="grid grid-cols-[110px_minmax(0,1fr)] items-center gap-2 px-1">
                    <span className="text-[11.5px] text-muted">Волна громкости</span>
                    <WaveformSelect
                      compact
                      value={edges.volumeBoundsWaveform}
                      onChange={(volumeBoundsWaveform) =>
                        patch({
                          haptics: { ...haptics, edges: { ...edges, volumeBoundsWaveform } },
                        })
                      }
                      onTest={testHaptic}
                    />
                  </div>
                )}

                <SettingToggle
                  label="Края экрана и зон Lumen"
                  hint="Мягкий упор при достижении крайней зоны или перетаскивании окна в новую зону."
                  on={edges.screenZonesBounds}
                  onToggle={() =>
                    patch({
                      haptics: {
                        ...haptics,
                        edges: { ...edges, screenZonesBounds: !edges.screenZonesBounds },
                      },
                    })
                  }
                />
                {edges.screenZonesBounds && (
                  <div className="grid grid-cols-[110px_minmax(0,1fr)] items-center gap-2 px-1">
                    <span className="text-[11.5px] text-muted">Волна зон</span>
                    <WaveformSelect
                      compact
                      value={edges.screenZonesWaveform}
                      onChange={(screenZonesWaveform) =>
                        patch({
                          haptics: { ...haptics, edges: { ...edges, screenZonesWaveform } },
                        })
                      }
                      onTest={testHaptic}
                    />
                  </div>
                )}
              </div>

              {caps.forceSensing && (
                <ForceSensitivityControl
                  cap={caps.forceSensing}
                  value={profile.forceThreshold}
                  onChange={(forceThreshold) => patch({ forceThreshold })}
                />
              )}
            </Section>
          )}
        </>
      )}

      {(caps.onboardProfiles || onboard) && (
        <Section
          title="Встроенная память мыши"
          right={
            <span className="font-mono text-[10px] text-signal">
              {profile.onboardMode || onboard?.onboardMode ? "в памяти" : "режим ПК"}
            </span>
          }
        >
          {onboard ? (
            <p className="m-0 font-mono text-[11px] leading-relaxed text-muted">
              {onboard.reportRateHz} Гц · DPI {onboard.dpiStages.join(" / ")} · кнопок {onboard.buttonCount} ·{" "}
              {onboard.onboardMode ? "onboard" : "host"}
            </p>
          ) : (
            <p className="m-0 text-[11.5px] text-faint">Читаю профиль памяти мыши…</p>
          )}
          <div className="flex flex-wrap items-center gap-1.5">
            {(onboard?.writable ?? true) ? (
              <button
                type="button"
                disabled={flashingOnboard}
                className={primaryButtonClass}
                onClick={writeOnboard}
              >
                {flashingOnboard ? "Записываю…" : "Записать текущий профиль в память"}
              </button>
            ) : (
              <span className="text-[11px] text-faint">
                Формат памяти v{onboard?.profileFormat ?? "?"} только для чтения.
              </span>
            )}
            {(profile.onboardMode || onboard?.onboardMode) && (
              <button
                type="button"
                className={ghostButtonClass}
                onClick={() => {
                  patch({ onboardMode: false });
                  setOnboard((prev) => (prev ? { ...prev, onboardMode: false } : prev));
                }}
              >
                Переключить в режим ПК
              </button>
            )}
          </div>
          <p className="m-0 text-[11px] leading-relaxed text-faint">
            Записанные DPI, частота опроса, медиа-кнопки и хоткеи сохраняются внутри мыши и работают даже без
            запущенного Lumen.
          </p>
        </Section>
      )}

      {confirmReset && (
        <div
          className="fixed inset-0 z-40 flex items-center justify-center p-4"
          role="dialog"
          aria-modal="true"
          aria-labelledby="mouse-reset-modal-title"
        >
          <button
            type="button"
            aria-label="Закрыть окно подтверждения"
            onClick={() => setConfirmReset(false)}
            className="modal-backdrop-enter absolute inset-0 cursor-default border-0 bg-void/80 backdrop-blur-sm"
          />
          <div className="modal-enter relative z-[1] flex w-full max-w-[330px] flex-col gap-3 rounded-2xl border border-line bg-panel p-4 shadow-[0_20px_54px_rgba(0,0,0,0.55)]">
            <div className="flex flex-col gap-1">
              <h3 id="mouse-reset-modal-title" className="m-0 text-[13.5px] font-medium text-ink">
                Сбросить настройки по умолчанию?
              </h3>
              <p className="m-0 text-[12px] leading-relaxed text-muted">
                Все назначенные кнопки, жесты, параметры колеса и DPI для «{info.name}» вернутся к стандартным
                настройкам Lumen.
              </p>
            </div>
            <div className="flex items-center justify-end gap-2">
              <button type="button" className={ghostButtonClass} onClick={() => setConfirmReset(false)}>
                Отмена
              </button>
              <button
                type="button"
                className={primaryButtonClass}
                onClick={() => {
                  save({
                    ...device,
                    enabled: true,
                    activeProfileId: "default",
                    profiles: [defaultProfile],
                  });
                  setConfirmReset(false);
                  notify.info("Настройки сброшены по умолчанию", undefined, {
                    source: "Устройства",
                  });
                }}
              >
                Сбросить
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}

function ForceSensitivityControl({
  cap,
  value,
  onChange,
}: {
  cap: ForceSensingCap;
  value: number | null | undefined;
  onChange: (force: number) => void;
}) {
  const lo = Math.min(cap.minForce, cap.maxForce);
  const hi = Math.max(cap.minForce, cap.maxForce);
  const def = Math.max(lo, Math.min(hi, cap.defaultForce || Math.round((lo + hi) / 2)));
  const current = Math.max(lo, Math.min(hi, value ?? cap.currentForce ?? lo));
  const preset = forceThresholdPreset(current, cap);

  return (
    <div className="flex flex-col gap-2 border-t border-line pt-2.5">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[11.5px] font-medium text-ink">Чувствительность нажатия кнопки</span>
        <span className="font-mono text-[10.5px] text-faint">{current}</span>
      </div>
      <Chips
        options={[
          { id: "light" as const, label: "Лёгкий" },
          { id: "medium" as const, label: "Средний" },
          { id: "heavy" as const, label: "Тяжёлый" },
        ]}
        value={preset}
        onPick={(next) => {
          if (!cap.changeable) return;
          onChange(next === "light" ? lo : next === "medium" ? def : hi);
        }}
      />
      {cap.changeable && hi > lo && (
        <SliderRow label="Порог силы" value={current} min={lo} max={hi} step={10} onCommit={onChange} />
      )}
    </div>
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

function HeadsetDetail({ info }: { info: PeripheralInfo }) {
  const [state, setState] = useState<HeadsetState | null>(null);
  const run = (task: Promise<HeadsetState>) =>
    void task
      .then(setState)
      .catch((r: unknown) => notify.fromError(r, "Не применилось", { source: "Устройства" }));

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
          <div className="flex flex-col gap-1">
            <SliderRow
              label="Слышать себя"
              value={state.sidetone}
              min={0}
              max={100}
              suffix="%"
              onCommit={(level) => run(api.headsetSetSidetone(info.id, level))}
            />
            <span className="text-[10.5px] text-faint">
              Мониторинг своего голоса с микрофона в наушниках (sidetone).
            </span>
          </div>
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
}: {
  info: PeripheralInfo;
  onBack: () => void;
}) {
  const t = info.telemetry;
  const batPct = t.percent;
  const batAccent =
    batPct == null
      ? "var(--color-muted)"
      : batPct <= 15
        ? "var(--color-warn)"
        : batPct <= 30
          ? "var(--color-mid)"
          : "var(--color-signal)";

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <div className="aw-widget flex shrink-0 items-center gap-2.5 rounded-[18px] border border-line bg-surface px-3 py-2.5">
        <button type="button" className={`${ghostButtonClass} !rounded-xl !px-2.5 !py-1.5`} onClick={onBack}>
          ← Назад
        </button>
        <div className="min-w-0 flex-1">
          <p className="m-0 truncate text-[14px] font-semibold tracking-tight text-ink">{info.name}</p>
          <p className="m-0 mt-0.5 truncate font-mono text-[10px] text-faint">
            {info.transport}
            {info.firmware ? ` · ${info.firmware}` : ""}
            {info.capabilities.readOnly ? " · только чтение" : ""}
          </p>
        </div>
        <div className="aw-subcard flex shrink-0 items-center gap-1.5 rounded-xl border border-line/70 bg-raised px-2.5 py-1.5">
          <i
            className="size-1.5 rounded-full"
            style={{ background: batAccent }}
            aria-hidden="true"
          />
          <span className="font-mono text-[14px] font-semibold text-ink tabular-nums">
            {batPct ?? "—"}
            {batPct != null && <span className="ml-0.5 text-[10.5px] font-normal text-faint">%</span>}
          </span>
          {t.charging && <span className="text-[11px] text-signal">⚡</span>}
        </div>
      </div>

      {info.kind === "mouse" && <MouseDetail info={info} />}
      {info.kind === "headset" && <HeadsetDetail info={info} />}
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
