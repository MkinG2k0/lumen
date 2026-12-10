import { useMemo, useState } from "react";

import { notify } from "@shared/notifications";
import type { HwMonSnapshot, HwNode, HwSensor } from "@shared/model/types";
import {
  SENSOR_TYPE_FILTERS,
  VIEW_MODES,
  filterHardwareForView,
  formatCompactNumber,
  formatSensorValue,
  hardwareDisplayName,
  hardwareTypeLabel,
  readCustomProfiles,
  resolveCustomProfileNodes,
  sensorTypeLabel,
  tempToneClass,
  writeCustomProfiles,
  type CustomSensorProfile,
  type SensorTypeFilter,
  type SensorViewMode,
} from "./model";
import { ProfileEditorModal } from "./profile-editor";

const SELECTION_STORAGE_KEY = "lumen.sensors.viewMode";
const COLLAPSED_STORAGE_KEY = "lumen.sensors.collapsed";

function readCollapsed(): Record<string, boolean> {
  try {
    const raw = window.localStorage.getItem(COLLAPSED_STORAGE_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    const out: Record<string, boolean> = {};
    for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
      if (v === true) out[k] = true;
    }
    return out;
  } catch {
    return {};
  }
}

function writeCollapsed(next: Record<string, boolean>) {
  try {
    window.localStorage.setItem(COLLAPSED_STORAGE_KEY, JSON.stringify(next));
  } catch {
    /* ignore */
  }
}

function isBuiltinMode(value: string): value is SensorViewMode {
  return value === "simple" || value === "detailed" || value === "advanced" || value === "all";
}

function readInitialSelection(): string {
  try {
    const raw = window.localStorage.getItem(SELECTION_STORAGE_KEY);
    if (raw && (isBuiltinMode(raw) || raw.startsWith("custom:"))) {
      return raw;
    }
  } catch {
    /* ignore */
  }
  return "simple";
}

function writeSelection(value: string) {
  try {
    window.localStorage.setItem(SELECTION_STORAGE_KEY, value);
  } catch {
    /* ignore */
  }
}

function Sparkline({ points }: { points: number[] }) {
  if (points.length < 2) {
    return (
      <div className="flex h-10 items-center justify-center rounded-lg border border-line/70 bg-raised text-[11px] text-faint">
        Накопление истории…
      </div>
    );
  }
  const min = Math.min(...points);
  const max = Math.max(...points);
  const span = Math.max(max - min, 0.001);
  const w = 260;
  const h = 40;
  const coords = points
    .map((val, idx) => {
      const x = (idx / Math.max(points.length - 1, 1)) * w;
      const y = h - 4 - ((val - min) / span) * (h - 8);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");

  return (
    <svg
      viewBox={`0 0 ${w} ${h}`}
      className="h-10 w-full rounded-lg border border-line/70 bg-raised"
      preserveAspectRatio="none"
    >
      <polyline
        fill="none"
        stroke="var(--color-signal)"
        strokeWidth="1.75"
        strokeLinejoin="round"
        strokeLinecap="round"
        points={coords}
      />
    </svg>
  );
}

function TileSparkline({ points, isHot }: { points: number[]; isHot?: boolean }) {
  const w = 180;
  const h = 38;
  const stroke = isHot ? "var(--color-warn)" : "var(--color-signal)";
  if (points.length < 2) {
    return (
      <svg
        viewBox={`0 0 ${w} ${h}`}
        className="h-[38px] min-w-[76px] flex-1 opacity-35"
        preserveAspectRatio="none"
      >
        <line
          x1="2"
          x2={w - 2}
          y1={h / 2}
          y2={h / 2}
          stroke="var(--color-line)"
          strokeWidth="1.5"
          strokeDasharray="3 4"
          vectorEffect="non-scaling-stroke"
        />
      </svg>
    );
  }
  const min = Math.min(...points);
  const max = Math.max(...points);
  const span = Math.max(max - min, 0.5);
  const coordsList = points.map((val, idx) => {
    const x = 2 + (idx / Math.max(points.length - 1, 1)) * (w - 4);
    const y = h - 4 - ((val - min) / span) * (h - 8);
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  });
  const poly = coordsList.join(" ");
  const area = `2,${h - 2} ${poly} ${(w - 2).toFixed(1)},${h - 2}`;

  return (
    <svg
      viewBox={`0 0 ${w} ${h}`}
      className="h-[38px] min-w-[76px] flex-1"
      preserveAspectRatio="none"
    >
      <polygon points={area} fill={stroke} opacity="0.11" />
      <polyline
        fill="none"
        stroke={stroke}
        strokeWidth="1.5"
        strokeLinejoin="round"
        strokeLinecap="round"
        vectorEffect="non-scaling-stroke"
        points={poly}
      />
    </svg>
  );
}

export function SensorsView({
  snapshot,
  getHistory,
  onResetStats,
  onElevate,
  onPollNow,
}: {
  snapshot: HwMonSnapshot;
  getHistory: (id: string) => number[];
  onResetStats: () => Promise<void>;
  onElevate: () => Promise<void>;
  onPollNow: () => Promise<void>;
}) {
  const [profiles, setProfiles] = useState<CustomSensorProfile[]>(readCustomProfiles);
  const [selection, setSelection] = useState<string>(readInitialSelection);
  const [editorTarget, setEditorTarget] = useState<{
    open: boolean;
    profile: CustomSensorProfile | null;
  }>({ open: false, profile: null });
  const [query, setQuery] = useState("");
  const [typeFilter, setTypeFilter] = useState<SensorTypeFilter>("all");
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>(readCollapsed);
  const [selected, setSelected] = useState<HwSensor | null>(null);
  const [busy, setBusy] = useState(false);

  const activeCustomProfile = useMemo(() => {
    if (!selection.startsWith("custom:")) return null;
    const id = selection.slice("custom:".length);
    return profiles.find((p) => p.id === id) ?? null;
  }, [profiles, selection]);

  const effectiveMode: SensorViewMode = activeCustomProfile
    ? "simple"
    : isBuiltinMode(selection)
      ? selection
      : "simple";

  const effectiveSelection = activeCustomProfile
    ? `custom:${activeCustomProfile.id}`
    : effectiveMode;

  const changeSelection = (next: string) => {
    setSelection(next);
    writeSelection(next);
    if (next === "simple" || next.startsWith("custom:")) {
      setTypeFilter("all");
    }
  };

  const filtered = useMemo(() => {
    if (activeCustomProfile) {
      return resolveCustomProfileNodes(activeCustomProfile, snapshot.hardware, query, typeFilter);
    }
    return filterHardwareForView(snapshot.hardware, effectiveMode, query, typeFilter);
  }, [activeCustomProfile, snapshot.hardware, effectiveMode, query, typeFilter]);

  const totalSensors = useMemo(
    () => snapshot.hardware.reduce((acc, hw) => acc + hw.sensors.length, 0),
    [snapshot.hardware],
  );

  const visibleSensors = useMemo(
    () => filtered.reduce((acc, hw) => acc + hw.sensors.length, 0),
    [filtered],
  );

  const liveSelected = useMemo(() => {
    if (!selected) return null;
    for (const hw of snapshot.hardware) {
      const hit = hw.sensors.find((s) => s.id === selected.id);
      if (hit) return hit;
    }
    return selected;
  }, [selected, snapshot.hardware]);

  const toggleCollapse = (id: string) => {
    setCollapsed((prev) => {
      const next = { ...prev, [id]: !prev[id] };
      if (!next[id]) delete next[id];
      writeCollapsed(next);
      return next;
    });
  };

  const copyId = (id: string) => {
    void navigator.clipboard.writeText(id).then(() => {
      notify.info("ID скопирован", id, { source: "Датчики" });
    });
  };

  const runElevate = () => {
    setBusy(true);
    void onElevate()
      .catch((reason: unknown) => {
        notify.fromError(reason, "Не удалось повысить права", { source: "Датчики" });
      })
      .finally(() => setBusy(false));
  };

  const runReset = () => {
    void onResetStats()
      .then(() => notify.info("Мин / Макс / Среднее сброшены", undefined, { source: "Датчики" }))
      .catch((reason: unknown) => {
        notify.fromError(reason, "Ошибка сброса", { source: "Датчики" });
      });
  };

  const saveProfile = (saved: CustomSensorProfile) => {
    const exists = profiles.some((p) => p.id === saved.id);
    const next = exists
      ? profiles.map((p) => (p.id === saved.id ? saved : p))
      : [...profiles, saved];
    setProfiles(next);
    writeCustomProfiles(next);
    changeSelection(`custom:${saved.id}`);
    setEditorTarget({ open: false, profile: null });
    notify.info("Профиль сохранён", saved.name, { source: "Датчики" });
  };

  const deleteProfile = (id: string) => {
    const next = profiles.filter((p) => p.id !== id);
    setProfiles(next);
    writeCustomProfiles(next);
    changeSelection("simple");
    setEditorTarget({ open: false, profile: null });
    notify.info("Профиль удалён", undefined, { source: "Датчики" });
  };

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-2.5">
        <div className="flex flex-wrap items-center justify-between gap-1.5">
          <div className="flex min-w-0 flex-1 items-center gap-1.5">
            <select
              value={effectiveSelection}
              onChange={(e) => changeSelection(e.target.value)}
              aria-label="Профиль просмотра датчиков"
              className="min-w-0 max-w-[180px] flex-1 rounded-[9px] border border-line bg-panel px-2.5 py-1 text-[12px] text-ink outline-none focus:border-[color-mix(in_srgb,var(--color-signal)_35%,var(--color-line))]"
            >
              <optgroup label="Режимы">
                {VIEW_MODES.map((item) => (
                  <option key={item.id} value={item.id}>
                    {item.label}
                  </option>
                ))}
              </optgroup>
              {profiles.length > 0 ? (
                <optgroup label="Мои профили">
                  {profiles.map((p) => (
                    <option key={p.id} value={`custom:${p.id}`}>
                      {p.name}
                    </option>
                  ))}
                </optgroup>
              ) : null}
            </select>

            <button
              type="button"
              onClick={() => setEditorTarget({ open: true, profile: null })}
              className="shrink-0 rounded-[9px] border border-line bg-raised px-2.5 py-1 text-[11px] text-ink transition-colors hover:bg-[var(--color-hover)]"
              title="Создать свой профиль с блоками и графиками"
            >
              + Создать свой
            </button>

            {activeCustomProfile ? (
              <button
                type="button"
                onClick={() => setEditorTarget({ open: true, profile: activeCustomProfile })}
                className="shrink-0 rounded-[9px] border border-line bg-panel px-2 py-1 text-[11px] text-mid transition-colors hover:bg-[var(--color-hover)]"
                title="Редактировать текущий профиль"
              >
                Изменить
              </button>
            ) : null}
          </div>

          <div className="flex items-center gap-1.5">
            {snapshot.elevated ? (
              <span
                className="inline-flex items-center gap-1 rounded-full border border-line bg-raised px-2 py-0.5 text-[10.5px] text-[#86efac]"
                title="Модуль датчиков запущен с правами администратора"
              >
                <span className="size-1.5 rounded-full bg-[#86efac]" />
                Полный доступ
              </span>
            ) : snapshot.motherboardDetected ? (
              <button
                type="button"
                disabled={busy}
                onClick={runElevate}
                className="inline-flex items-center gap-1 rounded-full border border-line bg-raised px-2.5 py-0.5 text-[10.5px] text-muted transition-colors hover:bg-[var(--color-hover)] hover:text-ink"
                title="Датчики платы читаются; права администратора нужны только для записи PWM без FanControl"
              >
                <span className="size-1.5 rounded-full bg-[#86efac]" />
                {busy ? "Запуск…" : "Плата · Админ"}
              </button>
            ) : (
              <button
                type="button"
                disabled={busy}
                onClick={runElevate}
                className="rounded-full border border-[color-mix(in_srgb,var(--color-mid)_35%,var(--color-line))] bg-raised px-2.5 py-0.5 text-[10.5px] text-mid transition-colors hover:bg-[var(--color-hover)]"
                title="Перезапустить модуль датчиков с правами администратора для платы, SuperIO и PWM"
              >
                {busy ? "Запуск…" : "Права админа (плата)"}
              </button>
            )}
          </div>
        </div>

        <div className="mt-2 flex flex-wrap items-center gap-1.5">
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Поиск датчика, устройства или /lpc/..."
            aria-label="Поиск датчика"
            className="min-w-0 flex-1 rounded-[9px] border border-line bg-panel px-2.5 py-1.5 text-[12px] text-ink outline-none placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-signal)_35%,var(--color-line))]"
          />
          <button
            type="button"
            onClick={runReset}
            className="rounded-[9px] border border-line bg-raised px-2.5 py-1.5 text-[11px] text-muted transition-colors hover:bg-[var(--color-hover)] hover:text-ink"
            title="Сбросить накопленные Мин / Макс / Среднее"
          >
            Сброс
          </button>
          <button
            type="button"
            onClick={() => void onPollNow()}
            className="rounded-[9px] border border-line bg-raised px-2.5 py-1.5 text-[11px] text-muted transition-colors hover:bg-[var(--color-hover)] hover:text-ink"
            title="Опросить датчики сейчас"
          >
            ↻
          </button>
        </div>

        {!activeCustomProfile && effectiveMode !== "simple" ? (
          <div className="mt-2 flex flex-wrap gap-1">
            {SENSOR_TYPE_FILTERS.map((f) => (
              <button
                key={f.id}
                type="button"
                aria-pressed={typeFilter === f.id}
                onClick={() => setTypeFilter(f.id)}
                className="rounded-md border border-transparent bg-panel px-2 py-0.5 text-[10.5px] text-muted transition-colors hover:text-ink aria-pressed:border-line aria-pressed:bg-raised aria-pressed:text-ink"
              >
                {f.label}
              </button>
            ))}
            <span className="ml-auto self-center font-mono text-[10.5px] text-faint tabular-nums">
              {visibleSensors}/{totalSensors}
            </span>
          </div>
        ) : null}
      </section>

      {snapshot.error ? (
        <div className="rounded-[12px] border border-[color-mix(in_srgb,var(--color-warn)_35%,var(--color-line))] bg-surface px-3 py-2 text-[11.5px] text-warn-soft">
          {snapshot.error}
        </div>
      ) : null}

      {!snapshot.connected && snapshot.hardware.length === 0 ? (
        <p className="px-1 py-4 text-[12.5px] text-muted">
          {snapshot.helperFound
            ? "Подключаюсь к модулю датчиков (LibreHardwareMonitor)…"
            : "Модуль lumen-hwmon.exe не найден рядом с приложением."}
        </p>
      ) : null}

      {liveSelected ? (
        <section className="rounded-[14px] border border-[color-mix(in_srgb,var(--color-signal)_28%,var(--color-line))] bg-surface p-3">
          <div className="flex items-start justify-between gap-2">
            <div className="min-w-0">
              <p className="truncate text-[12.5px] font-medium text-ink">
                {liveSelected.hardwareName} · {liveSelected.name}
              </p>
              <p className="mt-0.5 truncate font-mono text-[10.5px] text-faint" title={liveSelected.id}>
                {liveSelected.id}
              </p>
            </div>
            <div className="flex shrink-0 items-center gap-1">
              <button
                type="button"
                onClick={() => copyId(liveSelected.id)}
                className="rounded-md border border-line bg-raised px-2 py-0.5 text-[10.5px] text-muted hover:text-ink"
              >
                Копировать ID
              </button>
              <button
                type="button"
                onClick={() => setSelected(null)}
                aria-label="Закрыть детали"
                className="inline-flex size-6 items-center justify-center rounded-md border-0 bg-transparent text-muted hover:bg-[var(--color-hover)] hover:text-ink"
              >
                ×
              </button>
            </div>
          </div>

          <div className="mt-2.5 grid grid-cols-4 gap-1.5">
            <StatChip
              label="Тек."
              value={formatSensorValue(liveSelected.value, liveSelected.sensorType, liveSelected.unit)}
            />
            <StatChip
              label="Мин"
              value={formatSensorValue(liveSelected.min, liveSelected.sensorType, liveSelected.unit)}
            />
            <StatChip
              label="Макс"
              value={formatSensorValue(liveSelected.max, liveSelected.sensorType, liveSelected.unit)}
            />
            <StatChip
              label="Сред."
              value={formatSensorValue(liveSelected.avg, liveSelected.sensorType, liveSelected.unit)}
            />
          </div>

          <div className="mt-2">
            <Sparkline points={getHistory(liveSelected.id)} />
          </div>
        </section>
      ) : null}

      {activeCustomProfile || effectiveMode === "simple" ? (
        <SimpleView
          nodes={filtered}
          allNodes={snapshot.hardware}
          collapsed={collapsed}
          selectedId={liveSelected?.id ?? null}
          getHistory={getHistory}
          onToggle={toggleCollapse}
          onSelect={setSelected}
        />
      ) : effectiveMode === "detailed" ? (
        <DetailedView
          nodes={filtered}
          allNodes={snapshot.hardware}
          collapsed={collapsed}
          selectedId={liveSelected?.id ?? null}
          onToggle={toggleCollapse}
          onSelect={setSelected}
        />
      ) : (
        <TableTreeView
          nodes={filtered}
          allNodes={snapshot.hardware}
          showIds={effectiveMode === "all"}
          collapsed={collapsed}
          selectedId={liveSelected?.id ?? null}
          onToggle={toggleCollapse}
          onSelect={setSelected}
        />
      )}

      {snapshot.connected && filtered.length === 0 ? (
        <p className="px-1 py-4 text-center text-[12px] text-faint">
          Ничего не найдено по текущему фильтру.
        </p>
      ) : null}

      {editorTarget.open ? (
        <ProfileEditorModal
          initial={editorTarget.profile}
          allHardware={snapshot.hardware}
          onSave={saveProfile}
          onDelete={
            editorTarget.profile ? () => deleteProfile(editorTarget.profile!.id) : undefined
          }
          onClose={() => setEditorTarget({ open: false, profile: null })}
        />
      ) : null}
    </div>
  );
}

function StatChip({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-lg border border-line/70 bg-raised px-2 py-1.5">
      <div className="text-[10px] text-faint">{label}</div>
      <div className="mt-0.5 truncate font-mono text-[11.5px] text-ink tabular-nums">{value}</div>
    </div>
  );
}

function cardSummary(sensors: HwSensor[]): string {
  const first = sensors.find((s) => s.sensorType === "Temperature" && s.value != null) ?? sensors[0];
  if (!first) return "";
  return formatSensorValue(first.value, first.sensorType, first.unit);
}

function SimpleView({
  nodes,
  allNodes,
  collapsed,
  selectedId,
  getHistory,
  onToggle,
  onSelect,
}: {
  nodes: HwNode[];
  allNodes: HwNode[];
  collapsed: Record<string, boolean>;
  selectedId: string | null;
  getHistory: (id: string) => number[];
  onToggle: (id: string) => void;
  onSelect: (sensor: HwSensor) => void;
}) {
  return (
    <div className="flex flex-col gap-2">
      {nodes.map((node) => {
        const isCollapsed = Boolean(collapsed[node.id]);
        const summary = isCollapsed ? cardSummary(node.sensors) : "";
        return (
          <section
            key={node.id}
            className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3"
          >
            <button
              type="button"
              onClick={() => onToggle(node.id)}
              aria-expanded={!isCollapsed}
              className={`flex w-full items-center justify-between gap-2 border-0 bg-transparent p-0 text-left ${
                isCollapsed ? "" : "mb-2"
              }`}
            >
              <span className="flex min-w-0 items-center gap-1.5 text-[13px] font-medium text-ink">
                <span className="w-3 text-center font-mono text-[10px] text-faint">
                  {isCollapsed ? "▸" : "▾"}
                </span>
                <span className="truncate">{hardwareDisplayName(node, allNodes)}</span>
              </span>
              <span className="flex shrink-0 items-baseline gap-2">
                {summary ? (
                  <span className="font-mono text-[11.5px] text-ink tabular-nums">{summary}</span>
                ) : null}
                <span className="text-[10.5px] text-faint">
                  {hardwareTypeLabel(node.hardwareType)}
                </span>
              </span>
            </button>

            {isCollapsed ? null : node.sensors.length === 0 ? (
              <p className="m-0 text-[11.5px] text-faint">В этом блоке пока нет датчиков.</p>
            ) : (
              <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                {node.sensors.map((sensor) => {
                  const isTemp = sensor.sensorType === "Temperature";
                  const isHot = isTemp && (sensor.value ?? 0) >= 85;
                  const isSelected = selectedId === sensor.id;
                  return (
                    <button
                      key={sensor.id}
                      type="button"
                      onClick={() => onSelect(sensor)}
                      className={`flex items-end justify-between gap-3 rounded-[10px] border px-2.5 py-2 text-left transition-colors ${
                        isSelected
                          ? "border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-raised"
                          : "border-line/70 bg-panel/70 hover:bg-raised"
                      }`}
                    >
                      <div className="min-w-[104px] max-w-[45%] shrink-0">
                        <div className="truncate text-[10.5px] text-faint" title={sensor.name}>
                          {sensor.name}
                        </div>
                        <div
                          className={`mt-0.5 truncate font-mono text-[15px] font-medium tabular-nums ${
                            isTemp ? tempToneClass(sensor.value) : "text-ink"
                          }`}
                        >
                          {formatSensorValue(sensor.value, sensor.sensorType, sensor.unit)}
                        </div>
                        <div className="mt-0.5 font-mono text-[10px] text-faint tabular-nums">
                          {formatCompactNumber(sensor.min, sensor.sensorType)}–
                          {formatCompactNumber(sensor.max, sensor.sensorType)}
                        </div>
                      </div>
                      <TileSparkline points={getHistory(sensor.id)} isHot={isHot} />
                    </button>
                  );
                })}
              </div>
            )}
          </section>
        );
      })}
    </div>
  );
}

function DetailedView({
  nodes,
  allNodes,
  collapsed,
  selectedId,
  onToggle,
  onSelect,
}: {
  nodes: HwNode[];
  allNodes: HwNode[];
  collapsed: Record<string, boolean>;
  selectedId: string | null;
  onToggle: (id: string) => void;
  onSelect: (sensor: HwSensor) => void;
}) {
  return (
    <div className="flex flex-col gap-2">
      {nodes.map((node) => {
        const isCollapsed = Boolean(collapsed[node.id]);
        const summary = isCollapsed ? cardSummary(node.sensors) : "";
        const grouped = new Map<string, HwSensor[]>();
        for (const sensor of node.sensors) {
          const list = grouped.get(sensor.sensorType) ?? [];
          list.push(sensor);
          grouped.set(sensor.sensorType, list);
        }
        return (
          <section
            key={node.id}
            className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3"
          >
            <button
              type="button"
              onClick={() => onToggle(node.id)}
              aria-expanded={!isCollapsed}
              className={`flex w-full items-center justify-between gap-2 border-0 bg-transparent p-0 text-left ${
                isCollapsed ? "" : "mb-2"
              }`}
            >
              <span className="flex min-w-0 items-center gap-1.5 text-[13px] font-medium text-ink">
                <span className="w-3 text-center font-mono text-[10px] text-faint">
                  {isCollapsed ? "▸" : "▾"}
                </span>
                <span className="truncate">{hardwareDisplayName(node, allNodes)}</span>
              </span>
              <span className="flex shrink-0 items-baseline gap-2">
                {summary ? (
                  <span className="font-mono text-[11.5px] text-ink tabular-nums">{summary}</span>
                ) : null}
                <span className="text-[10.5px] text-faint">
                  {hardwareTypeLabel(node.hardwareType)}
                </span>
              </span>
            </button>
            {isCollapsed ? null : (
            <div className="flex flex-col gap-2.5">
              {Array.from(grouped.entries()).map(([kind, sensors]) => (
                <div key={kind}>
                  <p className="mb-1 text-[10.5px] tracking-wide text-faint uppercase">
                    {sensorTypeLabel(kind)}
                  </p>
                  <div className="flex flex-col divide-y divide-line/50 rounded-[10px] border border-line/70 bg-panel/60">
                    {sensors.map((sensor) => {
                      const isTemp = sensor.sensorType === "Temperature";
                      const isSelected = selectedId === sensor.id;
                      return (
                        <button
                          key={sensor.id}
                          type="button"
                          onClick={() => onSelect(sensor)}
                          className={`flex items-center justify-between gap-2 px-2.5 py-1.5 text-left transition-colors ${
                            isSelected ? "bg-raised" : "hover:bg-[var(--color-hover)]"
                          }`}
                        >
                          <span className="min-w-0 truncate text-[12px] text-muted">
                            {sensor.name}
                          </span>
                          <span className="flex shrink-0 items-baseline gap-2.5 font-mono tabular-nums">
                            <span className="text-[10.5px] text-faint">
                              {formatCompactNumber(sensor.min, sensor.sensorType)}..
                              {formatCompactNumber(sensor.max, sensor.sensorType)}
                            </span>
                            <span
                              className={`min-w-[66px] text-right text-[12px] ${
                                isTemp ? tempToneClass(sensor.value) : "text-ink"
                              }`}
                            >
                              {formatSensorValue(sensor.value, sensor.sensorType, sensor.unit)}
                            </span>
                          </span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              ))}
            </div>
            )}
          </section>
        );
      })}
    </div>
  );
}

function TableTreeView({
  nodes,
  allNodes,
  showIds,
  collapsed,
  selectedId,
  onToggle,
  onSelect,
}: {
  nodes: HwNode[];
  allNodes: HwNode[];
  showIds: boolean;
  collapsed: Record<string, boolean>;
  selectedId: string | null;
  onToggle: (id: string) => void;
  onSelect: (sensor: HwSensor) => void;
}) {
  return (
    <div className="overflow-hidden rounded-[14px] border border-line bg-surface">
      <div className="grid grid-cols-[minmax(0,1fr)_64px_56px_56px_56px] items-center gap-1 border-b border-line bg-panel px-2.5 py-1.5 text-[10.5px] text-faint">
        <span>Датчик</span>
        <span className="text-right">Текущее</span>
        <span className="text-right">Мин</span>
        <span className="text-right">Макс</span>
        <span className="text-right">Среднее</span>
      </div>

      <div className="divide-y divide-line/60">
        {nodes.map((node) => {
          const isCollapsed = Boolean(collapsed[node.id]);
          return (
            <div key={node.id}>
              <button
                type="button"
                onClick={() => onToggle(node.id)}
                className="flex w-full items-center justify-between gap-2 bg-raised/70 px-2.5 py-1.5 text-left transition-colors hover:bg-[var(--color-hover)]"
              >
                <span className="flex min-w-0 items-center gap-1.5 text-[12px] font-medium text-ink">
                  <span className="w-3 text-center font-mono text-[10px] text-faint">
                    {isCollapsed ? "▸" : "▾"}
                  </span>
                  <span className="truncate">{hardwareDisplayName(node, allNodes)}</span>
                </span>
                <span className="shrink-0 font-mono text-[10.5px] text-faint">
                  {hardwareTypeLabel(node.hardwareType)} · {node.sensors.length}
                </span>
              </button>

              {!isCollapsed ? (
                <div className="divide-y divide-line/35">
                  {node.sensors.map((sensor) => {
                    const isTemp = sensor.sensorType === "Temperature";
                    const isSelected = selectedId === sensor.id;
                    return (
                      <button
                        key={sensor.id}
                        type="button"
                        onClick={() => onSelect(sensor)}
                        className={`grid w-full grid-cols-[minmax(0,1fr)_64px_56px_56px_56px] items-center gap-1 px-2.5 py-1 text-left transition-colors ${
                          isSelected ? "bg-raised" : "hover:bg-[var(--color-hover)]"
                        }`}
                      >
                        <div className="min-w-0 pl-3">
                          <div className="truncate text-[11.5px] text-muted" title={sensor.name}>
                            {sensor.name}
                            {sensor.defaultHidden ? (
                              <span className="ml-1 text-[9.5px] text-faint">[скр.]</span>
                            ) : null}
                          </div>
                          {showIds ? (
                            <div className="truncate font-mono text-[9.5px] text-faint" title={sensor.id}>
                              {sensor.id}
                            </div>
                          ) : null}
                        </div>
                        <span
                          className={`text-right font-mono text-[11px] tabular-nums ${
                            isTemp ? tempToneClass(sensor.value) : "text-ink"
                          }`}
                        >
                          {formatSensorValue(sensor.value, sensor.sensorType, sensor.unit)}
                        </span>
                        <span className="text-right font-mono text-[10.5px] text-faint tabular-nums">
                          {formatCompactNumber(sensor.min, sensor.sensorType)}
                        </span>
                        <span className="text-right font-mono text-[10.5px] text-faint tabular-nums">
                          {formatCompactNumber(sensor.max, sensor.sensorType)}
                        </span>
                        <span className="text-right font-mono text-[10.5px] text-faint tabular-nums">
                          {formatCompactNumber(sensor.avg, sensor.sensorType)}
                        </span>
                      </button>
                    );
                  })}
                </div>
              ) : null}
            </div>
          );
        })}
      </div>
    </div>
  );
}
