import { useEffect, useRef, useState } from "react";
import { Reorder } from "motion/react";

import { clampStartMenu } from "@features/start-menu";
import { START_MENU_THEMES } from "@features/start-menu/themes";
import { api } from "@shared/api";
import { GripIcon } from "@shared/ui";
import {
  isScreenAnchor,
  type DockEdge,
  type DockPrefs,
  type PairedDeviceSummary,
  type ShellAnchor,
  type ShellBlock,
  type ShellBlockSettings,
  type ShellInlineContainer,
  type ShellLayout,
  type ShellLoadMetricId,
  type ShellSide,
  type ShellSideAlign,
  type ShellToolsPanel,
  type StartMenuAllView,
  type StartMenuPrefs,
  type ToolsPlace,
} from "@shared/model/types";
import { clampDock, edgeIsSide } from "../model";
import {
  ALL_LOAD_METRICS,
  blockDisplayLabel,
  defaultToolsPanel,
  describeAnchor,
  inlineBlocksFor,
  SHELL_BLOCK_CATALOG,
} from "../shell-layout";
import { DOCK_THEMES } from "../themes";

export type EditorSelection =
  | { kind: "dock"; container: "apps" | "tools" }
  | { kind: "start-menu" }
  | { kind: "block"; blockId: string };

type Props = {
  selection: EditorSelection;
  dock: DockPrefs;
  startMenu: StartMenuPrefs;
  layout: ShellLayout;
  onSelect: (sel: EditorSelection) => void;
  onDockChange: (next: DockPrefs) => void;
  onStartMenuChange: (next: StartMenuPrefs) => void;
  onBlockUpdate: (blockId: string, updater: (block: ShellBlock) => ShellBlock) => void;
  onToolsPanelUpdate?: (updater: (panel: ShellToolsPanel) => ShellToolsPanel) => void;
  onMergeNearest?: (blockId: string) => void;
  onMergeToolsNearest?: () => void;
  onRemoveBlock?: (blockId: string) => void;
  onReorderInline: (container: ShellInlineContainer, blockId: string, delta: -1 | 1) => void;
  onSetInlineOrder: (container: ShellInlineContainer, orderedIds: string[]) => void;
};

const INLINE_REORDER_SPRING = {
  type: "spring",
  stiffness: 520,
  damping: 34,
  mass: 0.7,
} as const;

const METRIC_LABELS: Record<ShellLoadMetricId, string> = {
  cpu: "CPU (Процессор)",
  ram: "RAM (Память)",
  disk: "Диск",
  net: "Сеть",
  gpu: "GPU (Видеокарта)",
};

export function EditorInspectorPanel({
  selection,
  dock,
  startMenu,
  layout,
  onSelect,
  onDockChange,
  onStartMenuChange,
  onBlockUpdate,
  onToolsPanelUpdate,
  onMergeNearest,
  onMergeToolsNearest,
  onRemoveBlock,
  onReorderInline,
  onSetInlineOrder,
}: Props) {
  const [pos, setPos] = useState(() => ({
    x: Math.max(320, (window.innerWidth || 1920) - 410),
    y: 74,
  }));
  const dragRef = useRef<{ sx: number; sy: number; ox: number; oy: number } | null>(null);

  const onHeaderDown = (e: React.PointerEvent) => {
    if ((e.target as HTMLElement).closest("button")) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = { sx: e.clientX, sy: e.clientY, ox: pos.x, oy: pos.y };
  };
  const onHeaderMove = (e: React.PointerEvent) => {
    const d = dragRef.current;
    if (!d) return;
    setPos({
      x: Math.max(8, Math.min(window.innerWidth - 396, d.ox + (e.clientX - d.sx))),
      y: Math.max(8, Math.min(window.innerHeight - 120, d.oy + (e.clientY - d.sy))),
    });
  };
  const onHeaderUp = () => {
    dragRef.current = null;
  };

  const selectedBlock =
    selection.kind === "block"
      ? layout.blocks.find((b) => b.id === selection.blockId) ?? null
      : null;

  const title =
    selection.kind === "start-menu"
      ? "Настройки меню «Пуск»"
      : selection.kind === "dock"
        ? selection.container === "tools"
          ? "Настройки правой панели"
          : "Настройки тулбара"
        : selectedBlock
          ? blockDisplayLabel(selectedBlock, layout.blocks)
          : "Настройки";

  return (
    <aside
      style={{ left: `${pos.x}px`, top: `${pos.y}px` }}
      className="fixed z-40 flex w-[388px] flex-col overflow-hidden rounded-2xl border border-white/14 bg-[#111216]/95 text-white shadow-[0_24px_64px_rgba(0,0,0,0.7)] backdrop-blur-xl select-none"
      onClick={(e) => e.stopPropagation()}
    >
      <div
        onPointerDown={onHeaderDown}
        onPointerMove={onHeaderMove}
        onPointerUp={onHeaderUp}
        onPointerCancel={onHeaderUp}
        className="flex cursor-grab items-center justify-between gap-2 border-b border-white/10 px-4 py-3 active:cursor-grabbing"
      >
        <div className="min-w-0">
          <p className="text-[10px] uppercase tracking-[0.08em] text-white/45">Инспектор</p>
          <h2 className="truncate text-[13.5px] font-semibold text-white">{title}</h2>
        </div>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => onSelect({ kind: "dock", container: "apps" })}
            className={`rounded-lg px-2 py-1 text-[11px] transition-colors ${
              selection.kind === "dock"
                ? "bg-[#eabb39]/20 text-[#f6d56a]"
                : "bg-white/6 text-white/65 hover:bg-white/12 hover:text-white"
            }`}
          >
            Тулбар
          </button>
          <button
            type="button"
            onClick={() => onSelect({ kind: "start-menu" })}
            className={`rounded-lg px-2 py-1 text-[11px] transition-colors ${
              selection.kind === "start-menu"
                ? "bg-[#eabb39]/20 text-[#f6d56a]"
                : "bg-white/6 text-white/65 hover:bg-white/12 hover:text-white"
            }`}
          >
            Пуск
          </button>
        </div>
      </div>

      <div className="flex max-h-[calc(100vh-160px)] flex-col gap-3.5 overflow-y-auto p-4 text-[12px]">
        {selection.kind === "dock" ? (
          <DockSettingsBody
            dock={dock}
            layout={layout}
            container={selection.container}
            onDockChange={onDockChange}
            onToolsPanelUpdate={onToolsPanelUpdate}
            onMergeToolsNearest={onMergeToolsNearest}
            onSelectBlock={(id) => onSelect({ kind: "block", blockId: id })}
            onReorderInline={onReorderInline}
            onSetInlineOrder={onSetInlineOrder}
          />
        ) : selection.kind === "start-menu" ? (
          <StartMenuSettingsBody startMenu={startMenu} onStartMenuChange={onStartMenuChange} />
        ) : selectedBlock ? (
          <BlockSettingsBody
            block={selectedBlock}
            dock={dock}
            layout={layout}
            onDockChange={onDockChange}
            onUpdate={(updater) => onBlockUpdate(selectedBlock.id, updater)}
            onMergeNearest={
              onMergeNearest ? () => onMergeNearest(selectedBlock.id) : undefined
            }
            onRemove={onRemoveBlock ? () => onRemoveBlock(selectedBlock.id) : undefined}
            onReorderInline={onReorderInline}
          />
        ) : (
          <p className="text-white/55">Нажми на тулбар, меню «Пуск» или любой блок на экране.</p>
        )}
      </div>
    </aside>
  );
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="flex flex-col gap-2 rounded-xl border border-white/8 bg-white/[0.03] p-3">
      <p className="text-[10.5px] font-semibold uppercase tracking-[0.06em] text-white/45">
        {title}
      </p>
      {children}
    </div>
  );
}

function Segmented<T extends string>({
  value,
  options,
  onChange,
}: {
  value: T;
  options: Array<{ id: T; label: string }>;
  onChange: (next: T) => void;
}) {
  return (
    <div
      className="grid gap-1 rounded-lg bg-black/35 p-1"
      style={{ gridTemplateColumns: `repeat(${options.length}, minmax(0, 1fr))` }}
    >
      {options.map((opt) => (
        <button
          key={opt.id}
          type="button"
          onClick={() => onChange(opt.id)}
          className={`rounded-md py-1.5 text-[11px] font-medium transition-colors ${
            value === opt.id
              ? "bg-[#eabb39]/24 text-[#f7d877]"
              : "text-white/60 hover:bg-white/6 hover:text-white"
          }`}
        >
          {opt.label}
        </button>
      ))}
    </div>
  );
}

function SliderRow({
  label,
  value,
  min,
  max,
  step = 1,
  unit = "px",
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  onChange: (next: number) => void;
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(String(value));
  const skipBlurRef = useRef(false);
  const hardMax = Math.max(max, 4000);
  const sliderMax = Math.max(max, value);
  const sliderMin = Math.min(min, value);
  const pct =
    sliderMax > sliderMin
      ? Math.max(0, Math.min(100, ((value - sliderMin) / (sliderMax - sliderMin)) * 100))
      : 0;

  const commit = () => {
    setEditing(false);
    const trimmed = draft.trim();
    if (trimmed === "") {
      setDraft(String(value));
      return;
    }
    const parsed = Number(trimmed);
    if (Number.isFinite(parsed)) {
      const clamped = Math.round(Math.max(min, Math.min(hardMax, parsed)));
      setDraft(String(clamped));
      if (clamped !== value) {
        onChange(clamped);
      }
    } else {
      setDraft(String(value));
    }
  };

  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center justify-between gap-2 text-[11.5px]">
        <span className="text-white/75">{label}</span>
        <div className="flex items-center gap-1 rounded-md border border-white/10 bg-black/35 px-1.5 py-0.5 focus-within:border-[#eabb39]/70">
          <input
            type="number"
            inputMode="numeric"
            min={min}
            max={hardMax}
            step={step}
            value={editing ? draft : String(value)}
            onFocus={() => {
              skipBlurRef.current = false;
              setEditing(true);
              setDraft(String(value));
            }}
            onChange={(e) => setDraft(e.target.value)}
            onBlur={() => {
              if (skipBlurRef.current) {
                skipBlurRef.current = false;
                return;
              }
              commit();
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                commit();
                skipBlurRef.current = true;
                e.currentTarget.blur();
              } else if (e.key === "Escape") {
                e.preventDefault();
                setEditing(false);
                setDraft(String(value));
                skipBlurRef.current = true;
                e.currentTarget.blur();
              }
            }}
            onWheel={(e) => e.currentTarget.blur()}
            className="w-14 bg-transparent text-right font-mono text-[11px] text-white outline-none [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
          />
          {unit ? <span className="font-mono text-[10.5px] text-white/45">{unit}</span> : null}
        </div>
      </div>
      <input
        type="range"
        min={sliderMin}
        max={sliderMax}
        step={step}
        value={value}
        style={
          {
            "--fill": `${pct}%`,
            "--range-fill": "#eabb39",
            "--range-track": "rgba(255, 255, 255, 0.14)",
            "--range-thumb": "#ffffff",
          } as React.CSSProperties
        }
        onChange={(e) => onChange(Number(e.target.value))}
        className="w-full cursor-pointer"
      />
    </div>
  );
}

function CheckRow({
  label,
  checked,
  hint,
  onChange,
}: {
  label: string;
  checked: boolean;
  hint?: string;
  onChange: (next: boolean) => void;
}) {
  return (
    <button
      type="button"
      onClick={() => onChange(!checked)}
      className="flex w-full items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left transition-colors hover:bg-white/6"
    >
      <div className="min-w-0">
        <div className="text-[12px] text-white/90">{label}</div>
        {hint ? <div className="text-[10.5px] text-white/45">{hint}</div> : null}
      </div>
      <span
        className={`inline-flex h-5 w-9 shrink-0 items-center rounded-full p-0.5 transition-colors ${
          checked ? "bg-[#eabb39]" : "bg-white/15"
        }`}
      >
        <span
          className={`size-4 rounded-full bg-white shadow transition-transform ${
            checked ? "translate-x-4" : "translate-x-0"
          }`}
        />
      </span>
    </button>
  );
}

function BlockSettingsBody({
  block,
  dock,
  layout,
  onDockChange,
  onUpdate,
  onMergeNearest,
  onRemove,
  onReorderInline,
}: {
  block: ShellBlock;
  dock: DockPrefs;
  layout: ShellLayout;
  onDockChange: (next: DockPrefs) => void;
  onUpdate: (updater: (b: ShellBlock) => ShellBlock) => void;
  onMergeNearest?: () => void;
  onRemove?: () => void;
  onReorderInline: (container: ShellInlineContainer, blockId: string, delta: -1 | 1) => void;
}) {
  const meta = SHELL_BLOCK_CATALOG[block.kind];
  const sameKindCount = layout.blocks.filter((b) => b.kind === block.kind).length;
  const setSettings = (patch: Partial<ShellBlockSettings>) =>
    onUpdate((b) => ({ ...b, settings: { ...b.settings, ...patch } }));

  const switchMode = (mode: "inline" | "standalone") => {
    onUpdate((b) => {
      if (b.placement.mode === mode) return b;
      if (mode === "inline") {
        const siblings = inlineBlocksFor(layout, meta.defaultContainer, { showAll: true });
        return {
          ...b,
          placement: {
            mode: "inline",
            container: meta.defaultContainer,
            order: siblings.length,
          },
        };
      }
      const anchorTarget = b.whenVisible === "start-menu" ? "start-menu" : "apps";
      return {
        ...b,
        placement: {
          mode: "standalone",
          anchor: {
            target: anchorTarget,
            side: anchorTarget === "start-menu" ? "right" : "left",
            align: "center",
            gap: 10,
            offset: 0,
          },
          width: meta.defaultSize.w,
          height: meta.defaultSize.h,
          autoSize: b.kind !== "phone",
        },
      };
    });
  };

  const otherStandalone = layout.blocks.filter(
    (b) => b.enabled && b.id !== block.id && b.placement.mode === "standalone",
  );

  const anchorTargetOptions: Array<{ id: string; label: string }> = [
    { id: "apps", label: "Тулбар приложений" },
    { id: "tools", label: "Правая панель" },
    { id: "start-menu", label: "Меню «Пуск»" },
    { id: "screen", label: "Экран (край / свободно)" },
    ...otherStandalone.map((b) => ({
      id: b.id,
      label: `Блок «${blockDisplayLabel(b, layout.blocks, true)}»`,
    })),
  ];

  const updateAnchor = (updater: (prev: ShellAnchor) => ShellAnchor) => {
    onUpdate((b) => {
      if (b.placement.mode !== "standalone") return b;
      return {
        ...b,
        placement: { ...b.placement, anchor: updater(b.placement.anchor) },
      };
    });
  };

  return (
    <>
      <Section title="Общее">
        <p className="text-[11px] leading-snug text-white/55">{meta.description}</p>
        {block.kind !== "apps" ? (
          <CheckRow
            label="Показывать блок"
            checked={block.enabled}
            onChange={(enabled) => onUpdate((b) => ({ ...b, enabled }))}
          />
        ) : null}
        {sameKindCount > 1 && onRemove ? (
          <button
            type="button"
            onClick={onRemove}
            className="mt-1 w-full rounded-lg border border-red-400/30 bg-red-500/12 py-1.5 text-[11px] font-medium text-red-300 transition-colors hover:bg-red-500/22"
          >
            Удалить эту копию
          </button>
        ) : null}
      </Section>

      <Section title="Когда отображается">
        {meta.allowStartMenuVisibility ? (
          <>
            <Segmented
              value={block.whenVisible}
              options={[
                { id: "toolbar", label: "Тулбар" },
                { id: "start-menu", label: "Меню Пуск" },
              ]}
              onChange={(whenVisible) =>
                onUpdate((b) => {
                  if (b.placement.mode !== "standalone") {
                    return { ...b, whenVisible };
                  }
                  if (whenVisible === "start-menu" && (b.placement.anchor.target === "apps" || b.placement.anchor.target === "tools")) {
                    return {
                      ...b,
                      whenVisible,
                      placement: {
                        ...b.placement,
                        anchor: {
                          target: "start-menu",
                          side: "right",
                          align: "end",
                          gap: 12,
                          offset: 0,
                        },
                      },
                    };
                  }
                  if (whenVisible === "toolbar" && b.placement.anchor.target === "start-menu") {
                    return {
                      ...b,
                      whenVisible,
                      placement: {
                        ...b.placement,
                        anchor: {
                          target: "tools",
                          side: "top",
                          align: "end",
                          gap: 10,
                          offset: 0,
                        },
                      },
                    };
                  }
                  return { ...b, whenVisible };
                })
              }
            />
            <p className="text-[10.5px] text-white/45">
              {block.whenVisible === "toolbar"
                ? "Видна всегда при появлении тулбара (и скрывается вместе с ним)."
                : "Скрыта на рабочем столе и появляется только при открытии меню «Пуск»."}
            </p>
          </>
        ) : (
          <p className="text-[11px] text-white/55">Всегда привязана к тулбару.</p>
        )}
      </Section>

      {meta.allowInline && meta.allowStandalone ? (
        <Section title="Расположение">
          <Segmented
            value={block.placement.mode}
            options={[
              { id: "inline", label: "Внутри панели" },
              { id: "standalone", label: "Отдельный модуль" },
            ]}
            onChange={switchMode}
          />

          {block.placement.mode === "standalone" &&
          dock.style === "notch" &&
          block.whenVisible === "toolbar" &&
          onMergeNearest ? (
            <button
              type="button"
              onClick={onMergeNearest}
              className="mt-1 w-full cursor-pointer rounded-lg border border-[#eabb39]/40 bg-[#eabb39]/14 px-3 py-1.5 text-[11.5px] font-medium text-[#f7d877] transition-colors hover:bg-[#eabb39]/24"
            >
              {block.settings.mergeNotch ? "Разъединить с ближним блоком" : "Объединить с ближним блоком"}
            </button>
          ) : null}

          {block.placement.mode === "inline" ? (
            <div className="mt-1 flex flex-col gap-2">
              <Segmented
                value={block.placement.container}
                options={[
                  { id: "tools", label: "Правая панель" },
                  { id: "apps", label: "Панель приложений" },
                ]}
                onChange={(container) =>
                  onUpdate((b) =>
                    b.placement.mode === "inline"
                      ? { ...b, placement: { ...b.placement, container } }
                      : b,
                  )
                }
              />
              <div className="flex items-center justify-between pt-1">
                <span className="text-[11px] text-white/65">Порядок внутри панели</span>
                <div className="flex gap-1">
                  <button
                    type="button"
                    onClick={() =>
                      block.placement.mode === "inline" &&
                      onReorderInline(block.placement.container, block.id, -1)
                    }
                    className="rounded-md bg-white/10 px-2.5 py-1 text-[11px] hover:bg-white/20"
                  >
                    ← Раньше
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      block.placement.mode === "inline" &&
                      onReorderInline(block.placement.container, block.id, 1)
                    }
                    className="rounded-md bg-white/10 px-2.5 py-1 text-[11px] hover:bg-white/20"
                  >
                    Позже →
                  </button>
                </div>
              </div>
            </div>
          ) : null}
        </Section>
      ) : null}

      {block.placement.mode === "standalone" ? (
        <>
          <Section title="Привязка к стороне">
            <p className="text-[10.5px] text-white/50">
              Сейчас:{" "}
              <span className="text-white/85">
                {describeAnchor(block.placement.anchor, layout.blocks)}
              </span>
            </p>
            <label className="flex flex-col gap-1">
              <span className="text-[11px] text-white/65">К чему привязан</span>
              <select
                value={block.placement.anchor.target}
                onChange={(e) => {
                  const target = e.target.value;
                  if (target === "screen") {
                    updateAnchor(() => ({ target: "screen", edge: "free", x: 40, y: 40 }));
                  } else {
                    updateAnchor((prev) =>
                      isScreenAnchor(prev)
                        ? { target, side: "left", align: "center", gap: 10, offset: 0 }
                        : { ...prev, target },
                    );
                  }
                }}
                className="rounded-lg border border-white/12 bg-[#1a1c22] px-2.5 py-1.5 text-[12px] text-white outline-none"
              >
                {anchorTargetOptions.map((opt) => (
                  <option key={opt.id} value={opt.id}>
                    {opt.label}
                  </option>
                ))}
              </select>
            </label>

            {!isScreenAnchor(block.placement.anchor) ? (
              <>
                <Segmented<ShellSide>
                  value={block.placement.anchor.side}
                  options={[
                    { id: "left", label: "Слева" },
                    { id: "right", label: "Справа" },
                    { id: "top", label: "Сверху" },
                    { id: "bottom", label: "Снизу" },
                  ]}
                  onChange={(side) =>
                    updateAnchor((prev) => (!isScreenAnchor(prev) ? { ...prev, side } : prev))
                  }
                />
                <Segmented<ShellSideAlign>
                  value={block.placement.anchor.align}
                  options={[
                    { id: "start", label: "Начало" },
                    { id: "center", label: "Центр" },
                    { id: "end", label: "Конец" },
                  ]}
                  onChange={(align) =>
                    updateAnchor((prev) => (!isScreenAnchor(prev) ? { ...prev, align } : prev))
                  }
                />
                <SliderRow
                  label="Зазор"
                  value={block.placement.anchor.gap}
                  min={0}
                  max={64}
                  onChange={(gap) =>
                    updateAnchor((prev) => (!isScreenAnchor(prev) ? { ...prev, gap } : prev))
                  }
                />
                <SliderRow
                  label="Смещение вдоль стороны"
                  value={block.placement.anchor.offset}
                  min={-300}
                  max={300}
                  onChange={(offset) =>
                    updateAnchor((prev) => (!isScreenAnchor(prev) ? { ...prev, offset } : prev))
                  }
                />
              </>
            ) : (
              <Segmented<ShellSide | "free">
                value={block.placement.anchor.edge}
                options={[
                  { id: "free", label: "Свободно" },
                  { id: "left", label: "Лево" },
                  { id: "right", label: "Право" },
                  { id: "top", label: "Верх" },
                  { id: "bottom", label: "Низ" },
                ]}
                onChange={(edge) =>
                  updateAnchor((prev) => (isScreenAnchor(prev) ? { ...prev, edge } : prev))
                }
              />
            )}
          </Section>

          <Section title="Размер окна модуля">
            <CheckRow
              label="Авторазмер по содержимому"
              checked={block.placement.autoSize}
              onChange={(autoSize) =>
                onUpdate((b) =>
                  b.placement.mode === "standalone"
                    ? { ...b, placement: { ...b.placement, autoSize } }
                    : b,
                )
              }
            />
            {!block.placement.autoSize ? (
              <>
                <SliderRow
                  label="Ширина"
                  value={block.placement.width}
                  min={meta.minSize.w}
                  max={meta.maxSize.w}
                  onChange={(width) =>
                    onUpdate((b) =>
                      b.placement.mode === "standalone"
                        ? { ...b, placement: { ...b.placement, width, autoSize: false } }
                        : b,
                    )
                  }
                />
                <SliderRow
                  label="Высота"
                  value={block.placement.height}
                  min={meta.minSize.h}
                  max={meta.maxSize.h}
                  onChange={(height) =>
                    onUpdate((b) =>
                      b.placement.mode === "standalone"
                        ? { ...b, placement: { ...b.placement, height, autoSize: false } }
                        : b,
                    )
                  }
                />
              </>
            ) : null}
          </Section>
        </>
      ) : null}

      {/* Per-feature specific settings */}
      {block.kind === "sensors" ? (
        <Section title="Элементы нагрузки ПК">
          <div className="flex flex-col gap-0.5">
            {ALL_LOAD_METRICS.map((mId) => {
              const current = block.settings.metrics ?? [...ALL_LOAD_METRICS];
              const checked = current.includes(mId);
              return (
                <CheckRow
                  key={mId}
                  label={METRIC_LABELS[mId]}
                  checked={checked}
                  onChange={(next) => {
                    const updated = next
                      ? ALL_LOAD_METRICS.filter((id) => id === mId || current.includes(id))
                      : current.filter((id) => id !== mId);
                    if (updated.length > 0) setSettings({ metrics: updated });
                  }}
                />
              );
            })}
          </div>
          <div className="my-1 h-px bg-white/10" />
          <CheckRow
            label="Мини-графики на фоне"
            checked={block.settings.showSparklines !== false}
            onChange={(showSparklines) => setSettings({ showSparklines })}
          />
          <CheckRow
            label="Вторая строка (температура / мощность)"
            checked={block.settings.showSubline !== false}
            onChange={(showSubline) => setSettings({ showSubline })}
          />
          <CheckRow
            label="Компактный режим"
            checked={Boolean(block.settings.compact)}
            onChange={(compact) => setSettings({ compact })}
          />
          <div className="my-1 h-px bg-white/10" />
          <div className="flex flex-col gap-1">
            <span className="text-[11px] text-white/65">Расположение карточек</span>
            <Segmented<"columns" | "rows">
              value={block.settings.cardLayout === "rows" ? "rows" : "columns"}
              options={[
                { id: "columns", label: "Колонки" },
                { id: "rows", label: "Горизонтальный" },
              ]}
              onChange={(cardLayout) => setSettings({ cardLayout })}
            />
          </div>
        </Section>
      ) : null}

      {block.kind === "prayer" ? (
        <Section title="Отображение намаза">
          <CheckRow
            label="Иконка полумесяца"
            checked={block.settings.showIcon !== false}
            onChange={(showIcon) => setSettings({ showIcon })}
          />
          <CheckRow
            label="Название следующего намаза"
            checked={Boolean(block.settings.showName)}
            onChange={(showName) => setSettings({ showName })}
          />
          <CheckRow
            label="Обратный отсчёт вместо времени"
            checked={Boolean(block.settings.showRemaining)}
            onChange={(showRemaining) => setSettings({ showRemaining })}
          />
        </Section>
      ) : null}

      {block.kind === "weather" ? (
        <Section title="Отображение погоды">
          <CheckRow
            label="Иконка погоды"
            checked={block.settings.showIcon !== false}
            onChange={(showIcon) => setSettings({ showIcon })}
          />
          <CheckRow
            label="Вероятность дождя в тулбаре"
            checked={Boolean(block.settings.showRainChance)}
            onChange={(showRainChance) => setSettings({ showRainChance })}
          />
          <CheckRow
            label="Название города в тулбаре"
            checked={Boolean(block.settings.showCity)}
            onChange={(showCity) => setSettings({ showCity })}
          />
          <CheckRow
            label="УФ-индекс (карточка в Пуске)"
            checked={block.settings.showUv !== false}
            onChange={(showUv) => setSettings({ showUv })}
          />
          <CheckRow
            label="Почасовая лента (карточка в Пуске)"
            checked={block.settings.showHourly !== false}
            onChange={(showHourly) => setSettings({ showHourly })}
          />
          <CheckRow
            label="Прогноз на неделю (карточка в Пуске)"
            checked={block.settings.showWeekly !== false}
            onChange={(showWeekly) => setSettings({ showWeekly })}
          />
        </Section>
      ) : null}

      {block.kind === "ups" ? (
        <Section title="Отображение ИБП">
          <CheckRow
            label="Иконка батареи"
            checked={block.settings.showIcon !== false}
            onChange={(showIcon) => setSettings({ showIcon })}
          />
          <CheckRow
            label="Процент заряда"
            checked={block.settings.showPercent !== false}
            onChange={(showPercent) => setSettings({ showPercent })}
          />
          <CheckRow
            label="Показывать нагрузку (%)"
            checked={Boolean(block.settings.showLoad)}
            onChange={(showLoad) => setSettings({ showLoad })}
          />
        </Section>
      ) : null}

      {block.kind === "phone" ? (
        <PhoneBlockInspectorSection block={block} setSettings={setSettings} />
      ) : null}

      {block.kind === "media" ? (
        <Section title="Отображение плеера">
          <CheckRow
            label="Обложка трека"
            checked={block.settings.showCover !== false}
            onChange={(showCover) => setSettings({ showCover })}
          />
          <CheckRow
            label="Полоса перемотки"
            checked={block.settings.showProgress !== false}
            onChange={(showProgress) => setSettings({ showProgress })}
          />
          <CheckRow
            label="Регулятор громкости"
            checked={block.settings.showVolume !== false}
            onChange={(showVolume) => setSettings({ showVolume })}
          />
        </Section>
      ) : null}

      {block.kind === "clock" ? (
        <Section title="Формат часов">
          <CheckRow
            label="24-часовой формат"
            checked={Boolean(block.settings.hour24)}
            onChange={(hour24) => setSettings({ hour24 })}
          />
          <CheckRow
            label="Показывать секунды"
            checked={Boolean(block.settings.seconds)}
            onChange={(seconds) => setSettings({ seconds })}
          />
          <CheckRow
            label="Показывать дату"
            checked={block.settings.date !== false}
            onChange={(date) => setSettings({ date })}
          />
        </Section>
      ) : null}

      {block.kind === "calendar" ? (
        <Section title="Отображение календаря">
          <CheckRow
            label="Показывать часы в шапке"
            checked={block.settings.showClock !== false}
            onChange={(showClock) => setSettings({ showClock })}
          />
          {block.settings.showClock !== false ? (
            <>
              <CheckRow
                label="24-часовой формат"
                checked={block.settings.hour24 !== false}
                onChange={(hour24) => setSettings({ hour24 })}
              />
              <CheckRow
                label="Показывать секунды"
                checked={Boolean(block.settings.seconds)}
                onChange={(seconds) => setSettings({ seconds })}
              />
            </>
          ) : null}
          <CheckRow
            label="Кнопка «Сегодня»"
            checked={block.settings.showTodayButton !== false}
            onChange={(showTodayButton) => setSettings({ showTodayButton })}
          />
          <CheckRow
            label="Компактный режим"
            checked={Boolean(block.settings.compact)}
            onChange={(compact) => setSettings({ compact })}
          />
        </Section>
      ) : null}

      {block.kind === "quick" ? (
        <Section title="Индикаторы сети и звука">
          <CheckRow
            label="Значок сети (Wi‑Fi)"
            checked={block.settings.showNetwork !== false}
            onChange={(showNetwork) => setSettings({ showNetwork })}
          />
          <CheckRow
            label="Значок громкости"
            checked={block.settings.showVolume !== false}
            onChange={(showVolume) => setSettings({ showVolume })}
          />
        </Section>
      ) : null}

      {block.kind === "tray" ? (
        <Section title="Системный трей">
          <CheckRow
            label="Показывать скрытые значки сразу"
            checked={Boolean(block.settings.showHiddenInline)}
            onChange={(showHiddenInline) => setSettings({ showHiddenInline })}
          />
        </Section>
      ) : null}

      {block.kind === "apps" ? (
        <Section title="Поведение приложений">
          <CheckRow
            label="Группировать окна одного приложения"
            checked={dock.groupApps}
            onChange={(groupApps) => onDockChange(clampDock({ ...dock, groupApps }))}
          />
          <CheckRow
            label="Превью окон при наведении"
            checked={dock.preview}
            onChange={(preview) => onDockChange(clampDock({ ...dock, preview }))}
          />
          <CheckRow
            label="Нагрузка CPU и ОЗУ при наведении"
            checked={dock.previewRam}
            onChange={(previewRam) => onDockChange(clampDock({ ...dock, previewRam }))}
          />
          <CheckRow
            label="Сворачивать активное окно по клику"
            checked={dock.minimizeActive}
            onChange={(minimizeActive) => onDockChange(clampDock({ ...dock, minimizeActive }))}
          />
        </Section>
      ) : null}
    </>
  );
}

function DockSettingsBody({
  dock,
  layout,
  container,
  onDockChange,
  onToolsPanelUpdate,
  onMergeToolsNearest,
  onSelectBlock,
  onReorderInline,
  onSetInlineOrder,
}: {
  dock: DockPrefs;
  layout: ShellLayout;
  container: "apps" | "tools";
  onDockChange: (next: DockPrefs) => void;
  onToolsPanelUpdate?: (updater: (panel: ShellToolsPanel) => ShellToolsPanel) => void;
  onMergeToolsNearest?: () => void;
  onSelectBlock: (id: string) => void;
  onReorderInline: (container: ShellInlineContainer, blockId: string, delta: -1 | 1) => void;
  onSetInlineOrder: (container: ShellInlineContainer, orderedIds: string[]) => void;
}) {
  const set = (patch: Partial<DockPrefs>) => onDockChange(clampDock({ ...dock, ...patch }));
  const isSide = edgeIsSide(dock.appsEdge);
  const inlineItems = inlineBlocksFor(layout, container, { showAll: true });
  const toolsPanel = layout.toolsPanel ?? defaultToolsPanel(dock);
  const otherStandalone = layout.blocks.filter((b) => {
    if (!b.enabled || b.placement.mode !== "standalone") return false;
    const a = b.placement.anchor;
    return isScreenAnchor(a) || a.target !== "tools";
  });
  const toolsAnchorTargets: Array<{ id: string; label: string }> = [
    { id: "apps", label: "Тулбар приложений" },
    { id: "start-menu", label: "Меню «Пуск»" },
    { id: "screen", label: "Экран (край / свободно)" },
    ...otherStandalone.map((b) => ({
      id: b.id,
      label: `Блок «${blockDisplayLabel(b, layout.blocks, true)}»`,
    })),
  ];
  const updateToolsAnchor = (updater: (prev: ShellAnchor) => ShellAnchor) => {
    onToolsPanelUpdate?.((prev) => ({
      ...prev,
      anchor: updater(prev.anchor),
    }));
  };

  return (
    <>
      {container === "tools" && onToolsPanelUpdate ? (
        <Section title="Расположение и привязка">
          {dock.style === "notch" && onMergeToolsNearest ? (
            <button
              type="button"
              onClick={onMergeToolsNearest}
              className="w-full cursor-pointer rounded-lg border border-[#eabb39]/40 bg-[#eabb39]/14 px-3 py-1.5 text-[11.5px] font-medium text-[#f7d877] transition-colors hover:bg-[#eabb39]/24"
            >
              {toolsPanel.mergeNotch ? "Разъединить с ближним блоком" : "Объединить с ближним блоком"}
            </button>
          ) : null}
          <p className="text-[10.5px] text-white/50">
            Сейчас:{" "}
            <span className="text-white/85">
              {describeAnchor(toolsPanel.anchor, layout.blocks)}
            </span>
          </p>
          <label className="flex flex-col gap-1">
            <span className="text-[11px] text-white/65">К чему привязан</span>
            <select
              value={toolsPanel.anchor.target}
              onChange={(e) => {
                const target = e.target.value;
                if (target === "screen") {
                  onToolsPanelUpdate(() => ({
                    anchor: { target: "screen", edge: "free", x: 40, y: 40 },
                    mergeNotch: false,
                  }));
                } else {
                  updateToolsAnchor((prev) =>
                    isScreenAnchor(prev)
                      ? { target, side: "right", align: "center", gap: 8, offset: 0 }
                      : { ...prev, target },
                  );
                }
              }}
              className="rounded-lg border border-white/12 bg-[#1a1c22] px-2.5 py-1.5 text-[12px] text-white outline-none"
            >
              {toolsAnchorTargets.map((opt) => (
                <option key={opt.id} value={opt.id}>
                  {opt.label}
                </option>
              ))}
            </select>
          </label>

          {!isScreenAnchor(toolsPanel.anchor) ? (
            <>
              <Segmented<ShellSide>
                value={toolsPanel.anchor.side}
                options={[
                  { id: "left", label: "Слева" },
                  { id: "right", label: "Справа" },
                  { id: "top", label: "Сверху" },
                  { id: "bottom", label: "Снизу" },
                ]}
                onChange={(side) =>
                  updateToolsAnchor((prev) => (!isScreenAnchor(prev) ? { ...prev, side } : prev))
                }
              />
              <Segmented<ShellSideAlign>
                value={toolsPanel.anchor.align}
                options={[
                  { id: "start", label: "Начало" },
                  { id: "center", label: "Центр" },
                  { id: "end", label: "Конец" },
                ]}
                onChange={(align) =>
                  updateToolsAnchor((prev) => (!isScreenAnchor(prev) ? { ...prev, align } : prev))
                }
              />
              <SliderRow
                label="Зазор"
                value={toolsPanel.anchor.gap}
                min={0}
                max={64}
                onChange={(gap) =>
                  updateToolsAnchor((prev) => (!isScreenAnchor(prev) ? { ...prev, gap } : prev))
                }
              />
              <SliderRow
                label="Смещение вдоль стороны"
                value={toolsPanel.anchor.offset}
                min={-300}
                max={300}
                onChange={(offset) =>
                  updateToolsAnchor((prev) => (!isScreenAnchor(prev) ? { ...prev, offset } : prev))
                }
              />
            </>
          ) : (
            <Segmented<ShellSide | "free">
              value={toolsPanel.anchor.edge}
              options={[
                { id: "free", label: "Свободно" },
                { id: "left", label: "Лево" },
                { id: "right", label: "Право" },
                { id: "top", label: "Верх" },
                { id: "bottom", label: "Низ" },
              ]}
              onChange={(edge) =>
                updateToolsAnchor((prev) => (isScreenAnchor(prev) ? { ...prev, edge } : prev))
              }
            />
          )}
        </Section>
      ) : null}

      <Section title={container === "tools" ? "Элементы в правой панели" : "Элементы в панели приложений"}>
        <InlineOrderList
          key={container}
          container={container}
          items={inlineItems}
          allBlocks={layout.blocks}
          onSelectBlock={onSelectBlock}
          onReorderInline={onReorderInline}
          onSetInlineOrder={onSetInlineOrder}
        />
      </Section>

      <Section title="Позиция и монитор">
        <Segmented<DockEdge>
          value={dock.appsEdge}
          options={[
            { id: "bottom", label: "Снизу" },
            { id: "top", label: "Сверху" },
            { id: "left", label: "Слева" },
            { id: "right", label: "Справа" },
          ]}
          onChange={(appsEdge) => set({ appsEdge })}
        />
        <Segmented<ToolsPlace>
          value={dock.toolsPlace}
          options={
            isSide
              ? [
                  { id: "above", label: "Правая сверху" },
                  { id: "below", label: "Правая снизу" },
                ]
              : [
                  { id: "left", label: "Значки слева" },
                  { id: "right", label: "Значки справа" },
                ]
          }
          onChange={(toolsPlace) => {
            set({ toolsPlace });
            if (layout.toolsPanel && onToolsPanelUpdate) {
              const nextSide: ShellSide = isSide
                ? toolsPlace === "above"
                  ? "top"
                  : "bottom"
                : toolsPlace === "left"
                  ? "left"
                  : "right";
              onToolsPanelUpdate((prev) => ({
                ...prev,
                anchor: {
                  target: "apps",
                  side: nextSide,
                  align: "center",
                  gap: prev.mergeNotch ? 0 : 8,
                  offset: 0,
                },
              }));
            }
          }}
        />
        <Segmented<"primary" | "cursor">
          value={dock.monitor}
          options={[
            { id: "primary", label: "Основной монитор" },
            { id: "cursor", label: "Где курсор" },
          ]}
          onChange={(monitor) => set({ monitor })}
        />
      </Section>

      <Section title="Геометрия и стекло">
        <SliderRow label="Высота" value={dock.height} min={32} max={88} onChange={(height) => set({ height })} />
        <SliderRow label="Иконки" value={dock.icon} min={14} max={44} onChange={(icon) => set({ icon })} />
        <SliderRow label="Скругление" value={dock.radius} min={0} max={32} onChange={(radius) => set({ radius })} />
        <SliderRow label="Непрозрачность" value={dock.opacity} min={20} max={100} unit="%" onChange={(opacity) => set({ opacity })} />
        <SliderRow label="Отступ от края" value={dock.margin} min={0} max={48} onChange={(margin) => set({ margin })} />
        <SliderRow label="Зазор иконок" value={dock.gap} min={0} max={16} onChange={(gap) => set({ gap })} />
        <CheckRow label="Размытие фона (blur)" checked={dock.blur} onChange={(blur) => set({ blur })} />
      </Section>

      <Section title="Автоскрытие и поведение">
        <CheckRow label="Автоскрытие тулбара" checked={dock.autoHide} onChange={(autoHide) => set({ autoHide })} />
        {dock.autoHide ? (
          <>
            <SliderRow label="Показ" value={dock.showMs} min={0} max={600} step={20} unit=" мс" onChange={(showMs) => set({ showMs })} />
            <SliderRow label="Скрытие" value={dock.hideMs} min={0} max={600} step={20} unit=" мс" onChange={(hideMs) => set({ hideMs })} />
            <SliderRow label="Зона наведения" value={dock.revealZone} min={2} max={80} onChange={(revealZone) => set({ revealZone })} />
            <SliderRow label="Выступ (peek)" value={dock.peek} min={0} max={24} onChange={(peek) => set({ peek })} />
          </>
        ) : null}
        <CheckRow label="Поверх полноэкранных окон" checked={dock.overFullscreen} onChange={(overFullscreen) => set({ overFullscreen })} />
      </Section>

      <Section title="Тема тулбара">
        <div className="grid grid-cols-2 gap-1.5">
          {DOCK_THEMES.map((t) => (
            <button
              key={t.id}
              type="button"
              onClick={() => set({ theme: t.id, customTheme: null })}
              className={`rounded-lg border px-2.5 py-2 text-left text-[11.5px] transition-colors ${
                dock.theme === t.id && !dock.customTheme
                  ? "border-[#eabb39]/70 bg-[#eabb39]/15 text-white"
                  : "border-white/10 bg-white/5 text-white/70 hover:bg-white/10"
              }`}
            >
              {t.label}
            </button>
          ))}
        </div>
      </Section>
    </>
  );
}

function StartMenuSettingsBody({
  startMenu,
  onStartMenuChange,
}: {
  startMenu: StartMenuPrefs;
  onStartMenuChange: (next: StartMenuPrefs) => void;
}) {
  const set = (patch: Partial<StartMenuPrefs>) =>
    onStartMenuChange(clampStartMenu({ ...startMenu, ...patch }));

  return (
    <>
      <Section title="Размеры и позиция">
        <SliderRow label="Ширина" value={startMenu.width} min={520} max={960} onChange={(width) => set({ width })} />
        <SliderRow label="Высота" value={startMenu.height} min={400} max={820} onChange={(height) => set({ height })} />
        <SliderRow label="Скругление" value={startMenu.radius} min={0} max={40} onChange={(radius) => set({ radius })} />
        <SliderRow label="Непрозрачность" value={startMenu.opacity} min={30} max={100} unit="%" onChange={(opacity) => set({ opacity })} />
        <SliderRow label="Отступ от тулбара" value={startMenu.margin} min={0} max={48} onChange={(margin) => set({ margin })} />
        <Segmented<"center" | "start">
          value={startMenu.align}
          options={[
            { id: "center", label: "По центру" },
            { id: "start", label: "По кнопке Пуск" },
          ]}
          onChange={(align) => set({ align })}
        />
        <CheckRow label="Размытие фона (blur)" checked={startMenu.blur} onChange={(blur) => set({ blur })} />
      </Section>

      <Section title="Сетка и разделы">
        <SliderRow label="Колонок закреплённых" value={startMenu.pinnedCols} min={4} max={8} unit="" onChange={(pinnedCols) => set({ pinnedCols })} />
        <SliderRow label="Строк в свёрнутом виде" value={startMenu.collapsedRows} min={1} max={5} unit="" onChange={(collapsedRows) => set({ collapsedRows })} />
        <SliderRow label="Размер иконок" value={startMenu.iconSize} min={20} max={52} onChange={(iconSize) => set({ iconSize })} />
        <Segmented<StartMenuAllView>
          value={startMenu.allView}
          options={[
            { id: "categories", label: "Категории" },
            { id: "grid", label: "Сетка" },
            { id: "list", label: "Список" },
          ]}
          onChange={(allView) => set({ allView })}
        />
        <CheckRow label="Строка поиска" checked={startMenu.showSearch} onChange={(showSearch) => set({ showSearch })} />
        <CheckRow label="Рекомендации" checked={startMenu.showRecommended} onChange={(showRecommended) => set({ showRecommended })} />
        <CheckRow label="Раздел «Все приложения»" checked={startMenu.showAllSection} onChange={(showAllSection) => set({ showAllSection })} />
      </Section>

      <Section title="Быстрые папки">
        <CheckRow label="Загрузки" checked={startMenu.quickDownloads} onChange={(quickDownloads) => set({ quickDownloads })} />
        <CheckRow label="Настройки" checked={startMenu.quickSettings} onChange={(quickSettings) => set({ quickSettings })} />
        <CheckRow label="Проводник" checked={startMenu.quickExplorer} onChange={(quickExplorer) => set({ quickExplorer })} />
        <CheckRow label="Документы" checked={startMenu.quickDocuments} onChange={(quickDocuments) => set({ quickDocuments })} />
        <CheckRow label="Изображения" checked={startMenu.quickPictures} onChange={(quickPictures) => set({ quickPictures })} />
      </Section>

      <Section title="Тема меню «Пуск»">
        <CheckRow
          label="Синхронизировать с темой тулбара"
          checked={startMenu.syncDockTheme}
          onChange={(syncDockTheme) => set({ syncDockTheme })}
        />
        {!startMenu.syncDockTheme ? (
          <div className="grid grid-cols-2 gap-1.5">
            {START_MENU_THEMES.map((t) => (
              <button
                key={t.id}
                type="button"
                onClick={() => set({ theme: t.id, customTheme: null })}
                className={`rounded-lg border px-2.5 py-2 text-left text-[11.5px] transition-colors ${
                  startMenu.theme === t.id && !startMenu.customTheme
                    ? "border-[#eabb39]/70 bg-[#eabb39]/15 text-white"
                    : "border-white/10 bg-white/5 text-white/70 hover:bg-white/10"
                }`}
              >
                {t.label}
              </button>
            ))}
          </div>
        ) : null}
      </Section>
    </>
  );
}

function InlineOrderList({
  container,
  items,
  allBlocks,
  onSelectBlock,
  onReorderInline,
  onSetInlineOrder,
}: {
  container: ShellInlineContainer;
  items: ShellBlock[];
  allBlocks: ShellBlock[];
  onSelectBlock: (id: string) => void;
  onReorderInline: (container: ShellInlineContainer, blockId: string, delta: -1 | 1) => void;
  onSetInlineOrder: (container: ShellInlineContainer, orderedIds: string[]) => void;
}) {
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);
  const didDragRef = useRef(false);

  if (items.length === 0) {
    return (
      <p className="text-[11px] text-white/45">
        Пусто — перетащи сюда блоки или добавь из каталога.
      </p>
    );
  }

  if (items.length === 1) {
    const only = items[0];
    return (
      <div className="flex flex-col gap-1">
        <button
          type="button"
          onClick={() => onSelectBlock(only.id)}
          className="flex cursor-pointer items-center justify-between gap-2 rounded-lg border border-transparent bg-white/5 px-2.5 py-1.5 text-left transition-colors hover:bg-white/10"
        >
          <span className="min-w-0 flex-1 truncate text-[11.5px] text-white/90">
            {blockDisplayLabel(only, allBlocks)}
          </span>
        </button>
      </div>
    );
  }

  const itemIds = items.map((b) => b.id);

  return (
    <Reorder.Group
      ref={listRef}
      as="div"
      axis="y"
      values={itemIds}
      onReorder={(nextIds) => onSetInlineOrder(container, nextIds)}
      role="list"
      className="flex flex-col gap-1"
    >
      {items.map((b) => {
        const label = blockDisplayLabel(b, allBlocks);
        const isDragged = draggingId === b.id;
        return (
          <Reorder.Item
            as="div"
            key={b.id}
            value={b.id}
            role="listitem"
            tabIndex={0}
            dragConstraints={listRef}
            dragElastic={0.08}
            layout="position"
            transition={INLINE_REORDER_SPRING}
            whileDrag={{ scale: 1.02, zIndex: 20, cursor: "grabbing" }}
            onPointerDown={() => {
              didDragRef.current = false;
            }}
            onDragStart={() => {
              didDragRef.current = true;
              setDraggingId(b.id);
            }}
            onDragEnd={() => setDraggingId(null)}
            onClick={() => {
              if (!didDragRef.current) onSelectBlock(b.id);
            }}
            onKeyDown={(event) => {
              if (event.key === "ArrowUp") {
                event.preventDefault();
                onReorderInline(container, b.id, -1);
              } else if (event.key === "ArrowDown") {
                event.preventDefault();
                onReorderInline(container, b.id, 1);
              } else if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                onSelectBlock(b.id);
              }
            }}
            style={isDragged ? { zIndex: 20 } : undefined}
            aria-label={`${label} — перетащите или используйте стрелки вверх и вниз`}
            className={`group relative flex cursor-grab items-center justify-between gap-2 rounded-lg border px-2.5 py-1.5 select-none touch-none transition-[background-color,border-color,box-shadow] duration-150 active:cursor-grabbing ${
              isDragged
                ? "border-white/25 bg-white/15 shadow-[0_8px_20px_rgba(0,0,0,0.4)]"
                : `border-transparent bg-white/5${draggingId === null ? " hover:bg-white/10" : ""}`
            }`}
          >
            <span className="min-w-0 flex-1 truncate text-[11.5px] text-white/90">
              {label}
            </span>
            <span
              className={`inline-flex shrink-0 transition-colors duration-150 ${
                isDragged ? "text-white" : "text-white/35 group-hover:text-white/65"
              }`}
              aria-hidden="true"
            >
              <GripIcon />
            </span>
          </Reorder.Item>
        );
      })}
    </Reorder.Group>
  );
}

function PhoneBlockInspectorSection({
  block,
  setSettings,
}: {
  block: ShellBlock;
  setSettings: (patch: Partial<ShellBlockSettings>) => void;
}) {
  const [devices, setDevices] = useState<PairedDeviceSummary[]>([]);

  useEffect(() => {
    let active = true;
    void api
      .phoneCompanionInfo()
      .then((info) => {
        if (active) setDevices(info.devices ?? []);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  const currentDeviceId = block.settings.deviceId ?? "";

  return (
    <Section title="Отображение телефона">
      <label className="flex flex-col gap-1">
        <span className="text-[11px] text-white/65">Устройство для статуса и медиа</span>
        <select
          value={currentDeviceId}
          onChange={(e) => setSettings({ deviceId: e.target.value || null })}
          className="w-full rounded-lg border border-white/15 bg-black/35 px-2.5 py-1.5 text-[11.5px] text-white outline-none focus:border-white/35"
        >
          <option value="">Активное устройство (по умолчанию)</option>
          {devices.map((dev) => (
            <option key={dev.id} value={dev.id}>
              {dev.deviceName} ({dev.host})
            </option>
          ))}
        </select>
      </label>
      <CheckRow
        label="Быстрые действия"
        checked={block.settings.showActions !== false}
        onChange={(showActions) => setSettings({ showActions })}
      />
      <CheckRow
        label="Галерея медиа"
        checked={block.settings.showMedia !== false}
        onChange={(showMedia) => setSettings({ showMedia })}
      />
    </Section>
  );
}
