import { useMemo, useState } from "react";

import { notify } from "@shared/notifications";
import type {
  FanControlEntry,
  FanControlFile,
  FanCurveConfig,
  FanCustomSensorConfig,
  FanSensorConfig,
  FansLiveSnapshot,
  HwMonSnapshot,
} from "@shared/model/types";
import { CurveEditorModal } from "./curve-editor";
import {
  buildTempSourceOptions,
  displayName,
  evaluateCurveLocal,
  makeDefaultCurve,
  makeDefaultTimeAverage,
  updateControlInConfig,
  type TempSourceOption,
} from "./model";

export function FansView({
  live,
  hwSnap,
  onSaveConfig,
  onSetMaster,
  onSyncHardware,
  onElevate,
  onReopenDriver,
  onCalibrateStart,
  onCalibrateCancel,
  onImportDialog,
  onExportDialog,
}: {
  live: FansLiveSnapshot;
  hwSnap: HwMonSnapshot;
  onSaveConfig: (next: FanControlFile) => Promise<void>;
  onSetMaster: (enabled: boolean) => Promise<void>;
  onSyncHardware: () => Promise<void>;
  onElevate: () => Promise<void>;
  onReopenDriver: () => Promise<void>;
  onCalibrateStart: (identifier: string) => Promise<void>;
  onCalibrateCancel: () => Promise<void>;
  onImportDialog: () => Promise<void>;
  onExportDialog: () => Promise<void>;
}) {
  const [showHidden, setShowHidden] = useState(false);
  const [editingCurve, setEditingCurve] = useState<string | null>(null);
  const [editingCtrlId, setEditingCtrlId] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const cfg = live.config;
  const tempOptions = useMemo(
    () => buildTempSourceOptions(hwSnap, cfg.Main.CustomSensors, live.customSensors),
    [hwSnap, cfg.Main.CustomSensors, live.customSensors],
  );

  const commit = (next: FanControlFile) => {
    void onSaveConfig(next).catch((reason: unknown) => {
      notify.fromError(reason, "Не удалось сохранить конфиг", { source: "Вентиляторы" });
    });
  };

  const visibleControls = cfg.Main.Controls.filter((c) => showHidden || !c.IsHidden);
  const visibleFanSensors = cfg.Main.FanSensors.filter((f) => showHidden || !f.IsHidden);
  const visibleCurves = cfg.Main.FanCurves.filter((c) => showHidden || !c.IsHidden);
  const visibleCustom = cfg.Main.CustomSensors.filter((c) => showHidden || !c.IsHidden);

  const activeCurveForModal = useMemo(() => {
    if (!editingCurve) return null;
    return cfg.Main.FanCurves.find((c) => c.Name === editingCurve) ?? null;
  }, [cfg.Main.FanCurves, editingCurve]);

  const activeCurveLive = useMemo(() => {
    if (!activeCurveForModal) return null;
    return live.curves.find((c) => c.name === activeCurveForModal.Name) ?? null;
  }, [activeCurveForModal, live.curves]);

  const addCurve = () => {
    let idx = cfg.Main.FanCurves.length + 1;
    let name = `Кривая ${idx}`;
    while (cfg.Main.FanCurves.some((c) => c.Name.toLowerCase() === name.toLowerCase())) {
      idx += 1;
      name = `Кривая ${idx}`;
    }
    const created = makeDefaultCurve(name, tempOptions[0]?.refObj ?? null);
    commit({
      ...cfg,
      Main: { ...cfg.Main, FanCurves: [...cfg.Main.FanCurves, created] },
    });
    setEditingCurve(name);
  };

  const addCustomSensor = () => {
    let idx = cfg.Main.CustomSensors.length + 1;
    let name = idx === 1 ? "Time Average" : `Time Average ${idx}`;
    while (cfg.Main.CustomSensors.some((c) => c.Name.toLowerCase() === name.toLowerCase())) {
      idx += 1;
      name = `Time Average ${idx}`;
    }
    const firstHwTemp = tempOptions.find((o) => !o.id.startsWith("Time/")) ?? tempOptions[0];
    const created = makeDefaultTimeAverage(name, firstHwTemp?.refObj ?? null);
    commit({
      ...cfg,
      Main: { ...cfg.Main, CustomSensors: [...cfg.Main.CustomSensors, created] },
    });
  };

  const handleElevate = () => {
    setBusy(true);
    void onElevate()
      .then(() => {
        notify.info("Подтвердите запрос UAC для запуска модуля с правами администратора", undefined, {
          source: "Вентиляторы",
        });
      })
      .catch((reason: unknown) => {
        notify.fromError(reason, "Не удалось повысить права", { source: "Вентиляторы" });
      })
      .finally(() => setBusy(false));
  };

  return (
    <div className="flex flex-col gap-3 px-0.5 pt-0.5 pb-2">
      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <button
            type="button"
            aria-pressed={live.masterEnabled}
            onClick={() => void onSetMaster(!live.masterEnabled)}
            className={`inline-flex items-center gap-2 rounded-full border px-3 py-1 text-[11.5px] font-medium transition-colors ${
              live.masterEnabled
                ? "border-[color-mix(in_srgb,var(--color-mid)_45%,var(--color-line))] bg-raised text-ink"
                : "border-line bg-panel text-muted"
            }`}
          >
            <span
              className={`size-2 rounded-full ${
                live.masterEnabled ? "bg-mid" : "bg-faint"
              }`}
            />
            {live.masterEnabled ? "Управление активно" : "Пауза (BIOS)"}
          </button>

          <div className="flex flex-wrap items-center gap-1">
            {!live.elevated ? (
              <button
                type="button"
                disabled={busy}
                onClick={handleElevate}
                className={`rounded-lg border px-2 py-1 text-[10.5px] hover:bg-[var(--color-hover)] ${
                  live.ring0Open && live.motherboardDetected
                    ? "border-line bg-raised text-muted hover:text-ink"
                    : "border-[color-mix(in_srgb,var(--color-mid)_35%,var(--color-line))] bg-raised text-mid"
                }`}
                title={
                  live.ring0Open && live.motherboardDetected
                    ? "Драйвер платы уже активен; нажмите, чтобы перезапустить модуль с правами администратора"
                    : "Нужны права администратора для управления PWM материнской платы"
                }
              >
                {busy ? "Запуск…" : "Права админа"}
              </button>
            ) : !live.motherboardDetected || !live.ring0Open || Boolean(live.lastError) ? (
              <button
                type="button"
                onClick={() => void onReopenDriver()}
                className="rounded-lg border border-[color-mix(in_srgb,var(--color-mid)_35%,var(--color-line))] bg-raised px-2 py-1 text-[10.5px] text-mid hover:bg-[var(--color-hover)]"
                title="Перезапустить драйвер материнской платы (SuperIO / WinRing0)"
              >
                Перезапустить драйвер
              </button>
            ) : null}
            <button
              type="button"
              onClick={() => void onImportDialog()}
              className="rounded-lg border border-line bg-raised px-2 py-1 text-[11px] text-muted hover:text-ink"
              title="Импортировать конфиг FanControl (.json)"
            >
              Импорт .json
            </button>
            <button
              type="button"
              onClick={() => void onExportDialog()}
              className="rounded-lg border border-line bg-raised px-2 py-1 text-[11px] text-muted hover:text-ink"
              title="Экспортировать конфиг в формате FanControl (.json)"
            >
              Экспорт
            </button>
            <button
              type="button"
              onClick={() => void onSyncHardware()}
              className="rounded-lg border border-line bg-raised px-2 py-1 text-[11px] text-muted hover:text-ink"
              title="Найти каналы оборудования"
            >
              ↻
            </button>
            <button
              type="button"
              aria-pressed={showHidden}
              onClick={() => setShowHidden((v) => !v)}
              className="rounded-lg border border-line bg-panel px-2 py-1 text-[11px] text-faint hover:text-ink aria-pressed:bg-raised aria-pressed:text-ink"
              title="Показать скрытые карточки"
            >
              Скрытые
            </button>
          </div>
        </div>
      </section>

      {live.lastError ? (
        <div className="rounded-[12px] border border-[color-mix(in_srgb,var(--color-mid)_38%,var(--color-line))] bg-surface px-3 py-2 text-[11.5px] text-mid">
          {live.lastError}
        </div>
      ) : null}

      <section className="flex flex-col gap-2">
        <div className="flex items-center justify-between px-0.5">
          <h2 className="m-0 text-[12px] font-medium text-muted">Управление</h2>
          <span className="font-mono text-[10.5px] text-faint tabular-nums">
            {visibleControls.filter((c) => c.Enable).length}/{visibleControls.length} вкл
          </span>
        </div>

        {visibleControls.length === 0 ? (
          <div className="rounded-[14px] border border-line bg-surface p-3 text-[12px] text-faint">
            Каналы управления пока не найдены. Нажмите «↻» для сканирования или «Импорт .json» для
            загрузки профиля FanControl.
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {visibleControls.map((ctrl) => {
              const liveCtrl = live.controls.find(
                (l) => l.identifier.toLowerCase() === ctrl.Identifier.toLowerCase(),
              );
              return (
                <ControlCard
                  key={ctrl.Identifier}
                  ctrl={ctrl}
                  live={liveCtrl}
                  curves={cfg.Main.FanCurves}
                  fanSensors={cfg.Main.FanSensors}
                  expanded={editingCtrlId === ctrl.Identifier}
                  onToggleExpand={() =>
                    setEditingCtrlId((prev) =>
                      prev === ctrl.Identifier ? null : ctrl.Identifier,
                    )
                  }
                  onChange={(updater) => commit(updateControlInConfig(cfg, ctrl.Identifier, updater))}
                  onCalibrate={() => void onCalibrateStart(ctrl.Identifier)}
                  onCancelCalibrate={() => void onCalibrateCancel()}
                />
              );
            })}
          </div>
        )}
      </section>

      <section className="flex flex-col gap-2">
        <h2 className="m-0 px-0.5 text-[12px] font-medium text-muted">Скорости</h2>
        {visibleFanSensors.length === 0 ? (
          <p className="m-0 px-0.5 text-[11.5px] text-faint">Датчики оборотов не найдены.</p>
        ) : (
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
            {visibleFanSensors.map((fs) => {
              const liveFs = live.fanSensors.find(
                (l) => l.identifier.toLowerCase() === fs.Identifier.toLowerCase(),
              );
              return (
                <div
                  key={fs.Identifier}
                  className="flex flex-col justify-between rounded-[13px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] px-3 py-2.5"
                >
                  <div className="flex items-center justify-between gap-1">
                    <span className="truncate text-[12px] text-ink" title={displayName(fs)}>
                      {displayName(fs)}
                    </span>
                    <button
                      type="button"
                      onClick={() =>
                        commit({
                          ...cfg,
                          Main: {
                            ...cfg.Main,
                            FanSensors: cfg.Main.FanSensors.map((item) =>
                              item.Identifier === fs.Identifier
                                ? { ...item, IsHidden: !item.IsHidden }
                                : item,
                            ),
                          },
                        })
                      }
                      className="rounded px-1 text-[10px] text-faint hover:bg-[var(--color-hover)] hover:text-ink"
                      title={fs.IsHidden ? "Показать" : "Скрыть"}
                    >
                      {fs.IsHidden ? "показ" : "×"}
                    </button>
                  </div>
                  <p className="m-0 mt-1.5 font-mono text-[16px] text-ink tabular-nums">
                    {liveFs?.rpm != null ? `${Math.round(liveFs.rpm)} RPM` : "— RPM"}
                  </p>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <section className="flex flex-col gap-2">
        <div className="flex items-center justify-between px-0.5">
          <h2 className="m-0 text-[12px] font-medium text-muted">Кривые</h2>
          <button
            type="button"
            onClick={addCurve}
            className="rounded-lg border border-line bg-surface px-2.5 py-1 text-[11px] text-ink hover:bg-[var(--color-hover)]"
          >
            + Кривая
          </button>
        </div>

        {visibleCurves.length === 0 ? (
          <p className="m-0 px-0.5 text-[11.5px] text-faint">
            Создайте кривую или импортируйте готовый конфиг FanControl.
          </p>
        ) : (
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {visibleCurves.map((curve) => {
              const liveCurve = live.curves.find((l) => l.name === curve.Name);
              return (
                <CurveCard
                  key={curve.Name}
                  curve={curve}
                  liveTemp={liveCurve?.acceptedTemp ?? liveCurve?.temp ?? null}
                  livePct={liveCurve?.outputPercent ?? null}
                  tempOptions={tempOptions}
                  onChangeSource={(srcId) => {
                    const chosen = tempOptions.find(
                      (o) => o.id.toLowerCase() === srcId.toLowerCase(),
                    );
                    commit({
                      ...cfg,
                      Main: {
                        ...cfg.Main,
                        FanCurves: cfg.Main.FanCurves.map((c) =>
                          c.Name === curve.Name
                            ? { ...c, SelectedTempSource: chosen ? chosen.refObj : null }
                            : c,
                        ),
                      },
                    });
                  }}
                  onEdit={() => setEditingCurve(curve.Name)}
                />
              );
            })}
          </div>
        )}
      </section>

      <section className="flex flex-col gap-2">
        <div className="flex items-center justify-between px-0.5">
          <h2 className="m-0 text-[12px] font-medium text-muted">Пользовательские датчики</h2>
          <button
            type="button"
            onClick={addCustomSensor}
            className="rounded-lg border border-line bg-surface px-2.5 py-1 text-[11px] text-ink hover:bg-[var(--color-hover)]"
          >
            + Time Average
          </button>
        </div>

        {visibleCustom.length === 0 ? (
          <p className="m-0 px-0.5 text-[11.5px] text-faint">
            Пользовательские сглаженные датчики не добавлены.
          </p>
        ) : (
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {visibleCustom.map((cs) => {
              const liveCs = live.customSensors.find(
                (l) => l.identifier.toLowerCase() === cs.Identifier.toLowerCase(),
              );
              return (
                <CustomSensorCard
                  key={cs.Identifier || cs.Name}
                  sensor={cs}
                  liveValue={liveCs?.value ?? null}
                  tempOptions={tempOptions.filter((o) => !o.id.startsWith("Time/"))}
                  onChange={(next) =>
                    commit({
                      ...cfg,
                      Main: {
                        ...cfg.Main,
                        CustomSensors: cfg.Main.CustomSensors.map((item) =>
                          item.Name === cs.Name ? next : item,
                        ),
                      },
                    })
                  }
                  onDelete={() =>
                    commit({
                      ...cfg,
                      Main: {
                        ...cfg.Main,
                        CustomSensors: cfg.Main.CustomSensors.filter(
                          (item) => item.Name !== cs.Name,
                        ),
                      },
                    })
                  }
                />
              );
            })}
          </div>
        )}
      </section>

      {activeCurveForModal ? (
        <CurveEditorModal
          curve={activeCurveForModal}
          liveTemp={activeCurveLive?.acceptedTemp ?? activeCurveLive?.temp ?? null}
          tempOptions={tempOptions}
          onClose={() => setEditingCurve(null)}
          onSave={(updated) => {
            const oldName = activeCurveForModal.Name;
            const nextCurves = cfg.Main.FanCurves.map((c) =>
              c.Name === oldName ? updated : c,
            );
            const nextControls = cfg.Main.Controls.map((ctrl) =>
              ctrl.SelectedFanCurve?.Name === oldName
                ? { ...ctrl, SelectedFanCurve: updated }
                : ctrl,
            );
            commit({
              ...cfg,
              Main: {
                ...cfg.Main,
                FanCurves: nextCurves,
                Controls: nextControls,
              },
            });
            setEditingCurve(null);
          }}
          onDelete={() => {
            const oldName = activeCurveForModal.Name;
            commit({
              ...cfg,
              Main: {
                ...cfg.Main,
                FanCurves: cfg.Main.FanCurves.filter((c) => c.Name !== oldName),
                Controls: cfg.Main.Controls.map((ctrl) =>
                  ctrl.SelectedFanCurve?.Name === oldName
                    ? { ...ctrl, SelectedFanCurve: null }
                    : ctrl,
                ),
              },
            });
            setEditingCurve(null);
          }}
        />
      ) : null}
    </div>
  );
}

function ControlCard({
  ctrl,
  live,
  curves,
  fanSensors,
  expanded,
  onToggleExpand,
  onChange,
  onCalibrate,
  onCancelCalibrate,
}: {
  ctrl: FanControlEntry;
  live?: FansLiveSnapshot["controls"][number];
  curves: FanCurveConfig[];
  fanSensors: FanSensorConfig[];
  expanded: boolean;
  onToggleExpand: () => void;
  onChange: (updater: (c: FanControlEntry) => FanControlEntry) => void;
  onCalibrate: () => void;
  onCancelCalibrate: () => void;
}) {
  const calibrated = (ctrl.Calibration?.length ?? 0) >= 2;
  const pct = live?.appliedPercent;
  const rpm = live?.rpm;

  return (
    <div
      className={`rounded-[14px] border bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3 ${
        ctrl.Enable
          ? "border-[color-mix(in_srgb,var(--color-mid)_32%,var(--color-line))]"
          : "border-line"
      }`}
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <button
            type="button"
            role="switch"
            aria-checked={ctrl.Enable}
            aria-label={`Включить ${displayName(ctrl)}`}
            onClick={() => onChange((c) => ({ ...c, Enable: !c.Enable }))}
            className={`relative h-5 w-9 shrink-0 rounded-full border transition-colors ${
              ctrl.Enable
                ? "border-[color-mix(in_srgb,var(--color-mid)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-mid)_28%,var(--color-panel))]"
                : "border-line bg-panel"
            }`}
          >
            <span
              className={`block size-3.5 rounded-full transition-transform ${
                ctrl.Enable ? "translate-x-4 bg-mid" : "translate-x-0.5 bg-faint"
              }`}
            />
          </button>
          <span className="truncate text-[13px] font-medium text-ink" title={ctrl.Identifier}>
            {displayName(ctrl)}
          </span>
        </div>

        <button
          type="button"
          onClick={onToggleExpand}
          aria-expanded={expanded}
          className="inline-flex size-6 shrink-0 items-center justify-center rounded-md text-muted hover:bg-[var(--color-hover)] hover:text-ink"
          title="Параметры канала"
        >
          ⋮
        </button>
      </div>

      <div className="mt-2.5 flex items-center gap-1.5">
        <div className="flex shrink-0 rounded-lg bg-panel p-0.5">
          <button
            type="button"
            aria-pressed={!ctrl.ManualControl}
            onClick={() => onChange((c) => ({ ...c, ManualControl: false }))}
            className="rounded-md px-2 py-0.5 text-[10.5px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
          >
            Кривая
          </button>
          <button
            type="button"
            aria-pressed={ctrl.ManualControl}
            onClick={() => onChange((c) => ({ ...c, ManualControl: true }))}
            className="rounded-md px-2 py-0.5 text-[10.5px] text-muted aria-pressed:bg-raised aria-pressed:text-ink"
          >
            Ручной
          </button>
        </div>

        {ctrl.ManualControl ? (
          <div className="flex min-w-0 flex-1 items-center gap-2">
            <input
              type="range"
              min={0}
              max={100}
              step={1}
              value={ctrl.ManualControlValue}
              onChange={(e) =>
                onChange((c) => ({ ...c, ManualControlValue: Number(e.target.value) }))
              }
              className="min-w-0 flex-1 accent-[var(--color-mid)]"
            />
            <span className="w-9 text-right font-mono text-[11px] text-ink tabular-nums">
              {Math.round(ctrl.ManualControlValue)}%
            </span>
          </div>
        ) : (
          <select
            value={ctrl.SelectedFanCurve?.Name ?? ""}
            onChange={(e) => {
              const found = curves.find((c) => c.Name === e.target.value) ?? null;
              onChange((c) => ({ ...c, SelectedFanCurve: found }));
            }}
            className="min-w-0 flex-1 rounded-lg border border-line bg-panel px-2 py-1 text-[11.5px] text-ink outline-none"
          >
            <option value="">Без кривой</option>
            {curves.map((curve) => (
              <option key={curve.Name} value={curve.Name}>
                {curve.Name}
              </option>
            ))}
          </select>
        )}
      </div>

      <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2 border-t border-line/60 pt-2">
        {!live?.calibrating ? (
          <div className="flex min-w-0 items-center gap-1.5 text-[10.5px]">
            <span className={`whitespace-nowrap ${calibrated ? "text-mid" : "text-faint"}`}>
              {calibrated ? "Откалибровано ✓" : "Не откалибровано"}
            </span>
            <button
              type="button"
              onClick={onCalibrate}
              disabled={!ctrl.PairedFanSensor}
              className="rounded-md border border-line bg-panel px-1.5 py-0.5 text-[10.5px] text-muted hover:text-ink disabled:opacity-40"
              title={
                ctrl.PairedFanSensor
                  ? "Прогнать 0..100% и записать кривую RPM"
                  : "Сначала выберите датчик RPM в параметрах (⋮)"
              }
            >
              {calibrated ? "Перекалибровать" : "Калибровать"}
            </button>
          </div>
        ) : (
          <div className="flex min-w-0 items-center gap-1.5 text-[10.5px]">
            <span className="font-mono whitespace-nowrap text-mid tabular-nums">
              Калибровка: {Math.round(live.calibrationProgress ?? 0)}%
            </span>
            <button
              type="button"
              onClick={onCancelCalibrate}
              className="rounded-md border border-line bg-panel px-1.5 py-0.5 text-warn-soft"
            >
              Стоп
            </button>
          </div>
        )}

        <div className="ml-auto flex shrink-0 items-baseline gap-2.5">
          <span className="font-mono text-[14px] text-ink tabular-nums">
            {pct != null ? `${pct.toFixed(1)} %` : "— %"}
          </span>
          <span className="font-mono text-[12.5px] text-muted tabular-nums">
            {rpm != null ? `${Math.round(rpm)} RPM` : "— RPM"}
          </span>
        </div>
      </div>

      {expanded ? (
        <div className="mt-2.5 flex flex-col gap-2 border-t border-line pt-2.5 text-[11px]">
          <label className="block">
            <span className="mb-0.5 block text-[10px] text-faint">Имя карточки</span>
            <input
              value={ctrl.NickName ?? ctrl.Name}
              onChange={(e) => onChange((c) => ({ ...c, NickName: e.target.value }))}
              className="w-full rounded-lg border border-line bg-panel px-2 py-1 text-[11.5px] text-ink outline-none"
            />
          </label>
          <label className="block">
            <span className="mb-0.5 block text-[10px] text-faint">Парный датчик оборотов (RPM)</span>
            <select
              value={ctrl.PairedFanSensor?.Identifier ?? ""}
              onChange={(e) => {
                const found =
                  fanSensors.find(
                    (f) => f.Identifier.toLowerCase() === e.target.value.toLowerCase(),
                  ) ?? null;
                onChange((c) => ({ ...c, PairedFanSensor: found }));
              }}
              className="w-full rounded-lg border border-line bg-panel px-2 py-1 text-[11.5px] text-ink outline-none"
            >
              <option value="">Нет</option>
              {fanSensors.map((f) => (
                <option key={f.Identifier} value={f.Identifier}>
                  {displayName(f)}
                </option>
              ))}
            </select>
          </label>
          <div className="grid grid-cols-3 gap-1.5">
            <MiniNum
              label="Старт %"
              value={ctrl.SelectedStart}
              onChange={(v) => onChange((c) => ({ ...c, SelectedStart: v }))}
            />
            <MiniNum
              label="Стоп %"
              value={ctrl.SelectedStop}
              onChange={(v) => onChange((c) => ({ ...c, SelectedStop: v }))}
            />
            <MiniNum
              label="Мин. %"
              value={ctrl.MinimumPercent}
              onChange={(v) => onChange((c) => ({ ...c, MinimumPercent: v }))}
            />
            <MiniNum
              label="Смещение %"
              value={ctrl.SelectedOffset}
              min={-50}
              max={50}
              onChange={(v) => onChange((c) => ({ ...c, SelectedOffset: v }))}
            />
            <MiniNum
              label="Шаг ↑ %/с"
              value={ctrl.SelectedCommandStepUp}
              min={1}
              max={100}
              onChange={(v) => onChange((c) => ({ ...c, SelectedCommandStepUp: v }))}
            />
            <MiniNum
              label="Шаг ↓ %/с"
              value={ctrl.SelectedCommandStepDown}
              min={1}
              max={100}
              onChange={(v) => onChange((c) => ({ ...c, SelectedCommandStepDown: v }))}
            />
          </div>
          <button
            type="button"
            onClick={() => onChange((c) => ({ ...c, IsHidden: !c.IsHidden }))}
            className="self-start rounded-md border border-line bg-panel px-2 py-0.5 text-[10.5px] text-muted hover:text-ink"
          >
            {ctrl.IsHidden ? "Показать карточку" : "Скрыть карточку"}
          </button>
        </div>
      ) : null}
    </div>
  );
}

function CurveCard({
  curve,
  liveTemp,
  livePct,
  tempOptions,
  onChangeSource,
  onEdit,
}: {
  curve: FanCurveConfig;
  liveTemp: number | null;
  livePct: number | null;
  tempOptions: TempSourceOption[];
  onChangeSource: (id: string) => void;
  onEdit: () => void;
}) {
  const minT = Math.min(curve.MinimumTemperature, curve.MaximumTemperature - 5);
  const maxT = Math.max(curve.MaximumTemperature, minT + 5);
  const w = 220;
  const h = 44;

  const polyline = (() => {
    const pts: string[] = [];
    for (let i = 0; i <= 24; i++) {
      const t = minT + ((maxT - minT) * i) / 24;
      const p = evaluateCurveLocal(curve, t);
      const x = (i / 24) * w;
      const y = h - 4 - (p / 100) * (h - 8);
      pts.push(`${x.toFixed(1)},${y.toFixed(1)}`);
    }
    return pts.join(" ");
  })();

  const dotX =
    liveTemp != null
      ? Math.max(0, Math.min(1, (liveTemp - minT) / (maxT - minT))) * w
      : null;
  const dotY = livePct != null ? h - 4 - (livePct / 100) * (h - 8) : null;

  return (
    <div className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
      <div className="flex items-center justify-between gap-2">
        <span className="truncate text-[13px] font-medium text-ink">{curve.Name}</span>
        <button
          type="button"
          onClick={onEdit}
          className="rounded-md px-2 py-0.5 text-[11px] font-medium text-mid hover:bg-[var(--color-hover)]"
        >
          Редактировать
        </button>
      </div>

      <select
        value={curve.SelectedTempSource?.Identifier ?? ""}
        onChange={(e) => onChangeSource(e.target.value)}
        className="mt-2 w-full rounded-lg border border-line bg-panel px-2 py-1 text-[11px] text-muted outline-none"
      >
        <option value="">Источник температуры не выбран</option>
        {tempOptions.map((opt) => (
          <option key={opt.id} value={opt.id}>
            {opt.temp != null ? `${Math.round(opt.temp)} °C · ` : ""}
            {opt.label}
          </option>
        ))}
      </select>

      <div className="mt-2 flex items-baseline justify-between font-mono text-[12px] tabular-nums">
        <span className="text-ink">{livePct != null ? `${livePct.toFixed(1)} %` : "— %"}</span>
        <span className="text-faint">{liveTemp != null ? `${liveTemp.toFixed(1)} °C` : "— °C"}</span>
      </div>

      <svg viewBox={`0 0 ${w} ${h}`} className="mt-1.5 h-11 w-full rounded-lg bg-panel/70">
        <polyline
          fill="none"
          stroke="var(--color-muted)"
          strokeWidth="1.5"
          strokeLinejoin="round"
          points={polyline}
        />
        {dotX != null && dotY != null ? (
          <circle cx={dotX} cy={dotY} r="3.5" fill="var(--color-mid)" />
        ) : null}
      </svg>
    </div>
  );
}

function CustomSensorCard({
  sensor,
  liveValue,
  tempOptions,
  onChange,
  onDelete,
}: {
  sensor: FanCustomSensorConfig;
  liveValue: number | null;
  tempOptions: TempSourceOption[];
  onChange: (next: FanCustomSensorConfig) => void;
  onDelete: () => void;
}) {
  const sec = sensor.SelectedTime ?? 10;
  return (
    <div className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
      <div className="flex items-center justify-between gap-2">
        <span className="truncate text-[13px] font-medium text-ink">{sensor.Name}</span>
        <button
          type="button"
          onClick={onDelete}
          className="rounded px-1.5 text-[11px] text-faint hover:bg-[var(--color-hover)] hover:text-warn-soft"
          title="Удалить датчик"
        >
          ×
        </button>
      </div>

      <select
        value={sensor.SelectedTempSource?.Identifier ?? ""}
        onChange={(e) => {
          const chosen = tempOptions.find(
            (o) => o.id.toLowerCase() === e.target.value.toLowerCase(),
          );
          onChange({ ...sensor, SelectedTempSource: chosen ? chosen.refObj : null });
        }}
        className="mt-2 w-full rounded-lg border border-line bg-panel px-2 py-1 text-[11px] text-muted outline-none"
      >
        <option value="">Выберите датчик температуры</option>
        {tempOptions.map((opt) => (
          <option key={opt.id} value={opt.id}>
            {opt.temp != null ? `${Math.round(opt.temp)} °C · ` : ""}
            {opt.label}
          </option>
        ))}
      </select>

      <div className="mt-2.5 flex items-center justify-between gap-2">
        <span className="font-mono text-[15px] text-ink tabular-nums">
          {liveValue != null ? `${liveValue.toFixed(1)} °C` : "— °C"}
        </span>
        <div className="flex items-center gap-1 rounded-lg border border-line bg-panel px-1.5 py-0.5 text-[11px]">
          <button
            type="button"
            onClick={() => onChange({ ...sensor, SelectedTime: Math.max(1, sec - 1) })}
            className="px-1 text-muted hover:text-ink"
          >
            −
          </button>
          <span className="font-mono text-ink tabular-nums">{sec} сек</span>
          <button
            type="button"
            onClick={() => onChange({ ...sensor, SelectedTime: Math.min(120, sec + 1) })}
            className="px-1 text-muted hover:text-ink"
          >
            +
          </button>
        </div>
      </div>
    </div>
  );
}

function MiniNum({
  label,
  value,
  min = 0,
  max = 100,
  onChange,
}: {
  label: string;
  value: number;
  min?: number;
  max?: number;
  onChange: (val: number) => void;
}) {
  return (
    <label className="block">
      <span className="mb-0.5 block text-[9.5px] text-faint">{label}</span>
      <input
        type="number"
        min={min}
        max={max}
        value={value}
        onChange={(e) => {
          const n = Number.parseFloat(e.target.value);
          if (Number.isFinite(n)) onChange(n);
        }}
        className="w-full rounded-md border border-line bg-panel px-1.5 py-1 font-mono text-[11px] text-ink outline-none"
      />
    </label>
  );
}
