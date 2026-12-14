import { useRef, useState } from "react";

import type { FeatureId, ShellBlock, ShellBlockKind, ShellLayout } from "@shared/model/types";
import { blockDisplayLabel, SHELL_BLOCK_CATALOG } from "../shell-layout";

type Props = {
  layout: ShellLayout;
  selectedBlockId: string | null;
  features: Partial<Record<FeatureId, boolean>>;
  enablingFeatureId?: FeatureId | null;
  onSelectBlock: (blockId: string) => void;
  onToggleBlock: (blockId: string) => void;
  onDuplicateBlock: (blockId: string) => void;
  onEnableFeatureAndAdd: (featureId: FeatureId, blockId: string) => void;
};

export function EditorCatalogPanel({
  layout,
  selectedBlockId,
  features,
  enablingFeatureId = null,
  onSelectBlock,
  onToggleBlock,
  onDuplicateBlock,
  onEnableFeatureAndAdd,
}: Props) {
  const [tab, setTab] = useState<"feature" | "system">("feature");
  const [collapsed, setCollapsed] = useState(false);
  const [pos, setPos] = useState({ x: 20, y: 74 });
  const dragRef = useRef<{ sx: number; sy: number; ox: number; oy: number } | null>(null);

  const featureBlocks = layout.blocks.filter((b) => SHELL_BLOCK_CATALOG[b.kind].category === "feature");
  const systemBlocks = layout.blocks.filter((b) => SHELL_BLOCK_CATALOG[b.kind].category === "system");

  const activeFeatureBlocks = featureBlocks.filter((b) => {
    const fid = SHELL_BLOCK_CATALOG[b.kind].featureId;
    return !fid || features[fid] !== false;
  });
  const disabledFeatureBlocks = featureBlocks.filter((b) => {
    const fid = SHELL_BLOCK_CATALOG[b.kind].featureId;
    return Boolean(fid && features[fid] === false);
  });

  const onHeaderDown = (e: React.PointerEvent) => {
    if ((e.target as HTMLElement).closest("button")) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = { sx: e.clientX, sy: e.clientY, ox: pos.x, oy: pos.y };
  };
  const onHeaderMove = (e: React.PointerEvent) => {
    const d = dragRef.current;
    if (!d) return;
    setPos({
      x: Math.max(8, Math.min(window.innerWidth - 332, d.ox + (e.clientX - d.sx))),
      y: Math.max(8, Math.min(window.innerHeight - 100, d.oy + (e.clientY - d.sy))),
    });
  };
  const onHeaderUp = () => {
    dragRef.current = null;
  };

  const renderActiveCard = (block: ShellBlock) => {
    const meta = SHELL_BLOCK_CATALOG[block.kind as ShellBlockKind];
    const isSelected = selectedBlockId === block.id;
    const sameKindCount = layout.blocks.filter((b) => b.kind === block.kind).length;
    const canDuplicate = block.enabled && block.kind !== "apps" && meta.allowStandalone;
    const modeLabel =
      block.placement.mode === "inline"
        ? block.placement.container === "apps"
          ? "В приложениях"
          : "В правой панели"
        : "Отдельный блок";
    return (
      <div
        key={block.id}
        onClick={() => onSelectBlock(block.id)}
        className={`group flex cursor-pointer items-start justify-between gap-2 rounded-xl border p-2.5 transition-colors ${
          isSelected
            ? "border-[#eabb39]/70 bg-[#eabb39]/12"
            : "border-white/6 bg-white/[0.03] hover:border-white/15 hover:bg-white/[0.07]"
        }`}
      >
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-[12px] font-medium text-white">
              {blockDisplayLabel(block, layout.blocks)}
            </span>
            <span className="rounded bg-white/10 px-1.5 py-0.5 text-[9.5px] text-white/70">
              {block.whenVisible === "start-menu" ? "Пуск" : "Тулбар"}
            </span>
          </div>
          <p className="mt-0.5 text-[10.5px] leading-snug text-white/50">{modeLabel}</p>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <button
            type="button"
            disabled={block.kind === "apps"}
            title={
              block.enabled
                ? sameKindCount > 1
                  ? "Удалить эту копию"
                  : "Скрыть блок"
                : "Добавить блок на экран"
            }
            onClick={(e) => {
              e.stopPropagation();
              onToggleBlock(block.id);
            }}
            className={`shrink-0 rounded-lg px-2 py-1 text-[10.5px] font-medium transition-colors disabled:opacity-40 ${
              block.enabled
                ? "bg-[#eabb39]/22 text-[#f6d56a] hover:bg-[#eabb39]/32"
                : "bg-white/10 text-white/75 hover:bg-white/20"
            }`}
          >
            {block.enabled ? "Вкл" : "+ Добавить"}
          </button>
          {canDuplicate ? (
            <button
              type="button"
              title="Добавить ещё раз на экран"
              onClick={(e) => {
                e.stopPropagation();
                onDuplicateBlock(block.id);
              }}
              className="shrink-0 whitespace-nowrap rounded-lg bg-white/10 px-2 py-1 text-[10.5px] font-medium text-white/80 transition-colors hover:bg-white/20 hover:text-white"
            >
              + Добавить
            </button>
          ) : null}
        </div>
      </div>
    );
  };

  return (
    <aside
      style={{ left: `${pos.x}px`, top: `${pos.y}px` }}
      className="fixed z-40 flex w-[324px] flex-col overflow-hidden rounded-2xl border border-white/14 bg-[#111216]/94 text-white shadow-[0_20px_60px_rgba(0,0,0,0.65)] backdrop-blur-xl select-none"
      onClick={(e) => e.stopPropagation()}
    >
      <div
        onPointerDown={onHeaderDown}
        onPointerMove={onHeaderMove}
        onPointerUp={onHeaderUp}
        onPointerCancel={onHeaderUp}
        className="flex cursor-grab items-center justify-between border-b border-white/10 px-3.5 py-2.5 active:cursor-grabbing"
      >
        <div className="flex items-center gap-2">
          <span className="inline-block size-2 rounded-full bg-[#eabb39]" />
          <span className="text-[12.5px] font-semibold tracking-tight">Добавить фичи</span>
        </div>
        <button
          type="button"
          onClick={() => setCollapsed((v) => !v)}
          className="rounded-md px-1.5 py-0.5 text-[11px] text-white/60 hover:bg-white/10 hover:text-white"
        >
          {collapsed ? "Развернуть" : "Свернуть"}
        </button>
      </div>

      {!collapsed ? (
        <>
          <div className="grid grid-cols-2 gap-1 border-b border-white/10 p-2">
            <button
              type="button"
              onClick={() => setTab("feature")}
              className={`rounded-lg py-1.5 text-[11.5px] font-medium transition-colors ${
                tab === "feature"
                  ? "bg-white/15 text-white"
                  : "text-white/55 hover:bg-white/5 hover:text-white/85"
              }`}
            >
              Фичи ({activeFeatureBlocks.length})
            </button>
            <button
              type="button"
              onClick={() => setTab("system")}
              className={`rounded-lg py-1.5 text-[11.5px] font-medium transition-colors ${
                tab === "system"
                  ? "bg-white/15 text-white"
                  : "text-white/55 hover:bg-white/5 hover:text-white/85"
              }`}
            >
              Системные ({systemBlocks.length})
            </button>
          </div>

          <div className="flex max-h-[calc(100vh-210px)] flex-col gap-1.5 overflow-y-auto p-2">
            {tab === "feature" ? (
              <>
                {activeFeatureBlocks.map(renderActiveCard)}

                {disabledFeatureBlocks.length > 0 ? (
                  <div className="mt-2 flex flex-col gap-1.5 border-t border-white/10 pt-2.5">
                    <div className="px-1 text-[10px] font-semibold uppercase tracking-[0.06em] text-white/45">
                      Отключены в Настройках ({disabledFeatureBlocks.length})
                    </div>
                    {disabledFeatureBlocks.map((block) => {
                      const meta = SHELL_BLOCK_CATALOG[block.kind];
                      const featureId = meta.featureId!;
                      const busy = enablingFeatureId === featureId;
                      return (
                        <div
                          key={block.id}
                          className="flex flex-col gap-2 rounded-xl border border-white/8 bg-white/[0.02] p-2.5 opacity-85"
                        >
                          <div className="min-w-0">
                            <div className="flex items-center justify-between gap-1.5">
                              <span className="text-[12px] font-medium text-white/80">
                                {meta.label}
                              </span>
                              <span className="rounded bg-white/8 px-1.5 py-0.5 text-[9.5px] text-white/45">
                                выкл
                              </span>
                            </div>
                            <p className="mt-0.5 text-[10.5px] leading-snug text-white/45">
                              {meta.description}
                            </p>
                          </div>
                          <button
                            type="button"
                            disabled={busy}
                            onClick={(e) => {
                              e.stopPropagation();
                              onEnableFeatureAndAdd(featureId, block.id);
                            }}
                            className="w-full rounded-lg border border-[#eabb39]/40 bg-[#eabb39]/14 py-1.5 text-[11px] font-medium text-[#f7d877] transition-colors hover:bg-[#eabb39]/25 disabled:opacity-50"
                          >
                            {busy ? "Включаю…" : "Включить фичу и добавить"}
                          </button>
                        </div>
                      );
                    })}
                  </div>
                ) : null}
              </>
            ) : (
              systemBlocks.map(renderActiveCard)
            )}
          </div>
        </>
      ) : null}
    </aside>
  );
}
