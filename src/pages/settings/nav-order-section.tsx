import { useRef, useState } from "react";
import { Reorder } from "motion/react";

import { applyNavOrder, toggleNavVisibility, useMainState } from "@entities/app";
import { moveNav, reorderNav, visibleNav } from "@entities/feature";
import type { Mode } from "@shared/model/types";
import { ExpandIcon, EyeIcon, EyeOffIcon, GripIcon, ModeIcon } from "@shared/ui";
import { settingsCardClass } from "./controls";

const NAV_REORDER_SPRING = {
  type: "spring",
  stiffness: 520,
  damping: 34,
  mass: 0.7,
} as const;

export function NavOrderSection() {
  const state = useMainState();
  const [navOrderOpen, setNavOrderOpen] = useState(false);
  const [draggingId, setDraggingId] = useState<Mode | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);

  const items = visibleNav(state.features, state.navOrder).filter(
    (item) => item.id !== "settings",
  );
  const itemIds = items.map((item) => item.id);
  const hiddenCount = items.filter((item) => state.navHidden.includes(item.id)).length;

  const handleReorder = (nextIds: Mode[]) => {
    const next = reorderNav(state.navOrder, nextIds, state.features);
    if (next !== state.navOrder) applyNavOrder(state, next);
  };

  return (
    <section className={`${settingsCardClass} !p-1.5`}>
      <button
        type="button"
        className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
        aria-expanded={navOrderOpen}
        onClick={() =>
          setNavOrderOpen((open) => {
            if (open) setDraggingId(null);
            return !open;
          })
        }
      >
        <span className="text-[11px] tracking-[0.01em] text-muted">порядок внизу</span>
        <span className="flex shrink-0 items-center gap-2">
          <span className="text-[11px] text-faint">
            {hiddenCount > 0 ? `скрыто ${hiddenCount} · настройки справа` : "настройки справа"}
          </span>
          <ExpandIcon open={navOrderOpen} />
        </span>
      </button>
      {navOrderOpen ? (
        items.length > 1 ? (
          <Reorder.Group
            ref={listRef}
            as="div"
            axis="y"
            values={itemIds}
            onReorder={handleReorder}
            role="list"
            className="flex flex-col gap-1 px-1.5 pb-2"
          >
            {items.map((item) => {
              const isDragged = draggingId === item.id;
              const isHidden = state.navHidden.includes(item.id);
              return (
                <Reorder.Item
                  as="div"
                  key={item.id}
                  value={item.id}
                  role="listitem"
                  tabIndex={0}
                  dragConstraints={listRef}
                  dragElastic={0.08}
                  layout="position"
                  transition={NAV_REORDER_SPRING}
                  whileDrag={{ scale: 1.02, zIndex: 20, cursor: "grabbing" }}
                  onDragStart={() => setDraggingId(item.id)}
                  onDragEnd={() => setDraggingId(null)}
                  style={isDragged ? { zIndex: 20 } : undefined}
                  aria-label={`${item.label} — перетащите или используйте стрелки вверх и вниз`}
                  onKeyDown={(event) => {
                    if (event.key === "ArrowUp") {
                      event.preventDefault();
                      applyNavOrder(state, moveNav(state.navOrder, item.id, -1, state.features));
                    } else if (event.key === "ArrowDown") {
                      event.preventDefault();
                      applyNavOrder(state, moveNav(state.navOrder, item.id, 1, state.features));
                    }
                  }}
                  className={`group relative flex min-h-9 cursor-grab items-center gap-2 rounded-xl border px-2 py-1.5 select-none touch-none transition-[background-color,border-color,box-shadow] duration-150 active:cursor-grabbing ${
                    isDragged
                      ? "border-[color-mix(in_srgb,var(--color-ink)_16%,var(--color-line))] bg-[var(--color-hover-strong)] shadow-[0_8px_20px_rgba(0,0,0,0.28)]"
                      : `border-transparent bg-transparent${draggingId === null ? " hover:bg-[var(--color-hover)]" : ""}`
                  }`}
                >
                  <span className={`inline-flex text-muted${isHidden ? " opacity-50" : ""}`}>
                    <ModeIcon mode={item.id} />
                  </span>
                  <span
                    className={`min-w-0 flex-1 truncate text-[13px] ${
                      isHidden ? "text-muted opacity-50" : "text-ink"
                    }`}
                  >
                    {item.label}
                  </span>
                  <button
                    type="button"
                    className={`inline-flex size-7 shrink-0 items-center justify-center rounded-lg border-0 bg-transparent p-0 transition-[background-color,color] duration-150 [&_svg]:size-4 ${
                      isHidden
                        ? "text-faint hover:bg-[var(--color-hover)] hover:text-ink"
                        : "text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                    }`}
                    aria-pressed={isHidden}
                    title={isHidden ? "Показывать в тулбаре на главной" : "Не отображать в тулбаре на главной"}
                    aria-label={
                      isHidden
                        ? `Показывать в тулбаре: ${item.label}`
                        : `Не отображать в тулбаре: ${item.label}`
                    }
                    onPointerDown={(event) => event.stopPropagation()}
                    onClick={(event) => {
                      event.stopPropagation();
                      toggleNavVisibility(state, item.id);
                    }}
                  >
                    {isHidden ? <EyeOffIcon /> : <EyeIcon />}
                  </button>
                  <span
                    className={`inline-flex shrink-0 transition-colors duration-150 ${
                      isDragged ? "text-ink" : "text-faint group-hover:text-muted"
                    }`}
                    aria-hidden="true"
                  >
                    <GripIcon />
                  </span>
                </Reorder.Item>
              );
            })}
          </Reorder.Group>
        ) : (
          <div className="flex flex-col gap-1 px-1.5 pb-2">
            {items.map((item) => {
              const isHidden = state.navHidden.includes(item.id);
              return (
                <div
                  key={item.id}
                  className="flex min-h-9 items-center gap-2 rounded-xl border border-transparent px-2 py-1.5"
                >
                  <span className={`inline-flex text-muted${isHidden ? " opacity-50" : ""}`}>
                    <ModeIcon mode={item.id} />
                  </span>
                  <span
                    className={`min-w-0 flex-1 truncate text-[13px] ${
                      isHidden ? "text-muted opacity-50" : "text-ink"
                    }`}
                  >
                    {item.label}
                  </span>
                  <button
                    type="button"
                    className={`inline-flex size-7 shrink-0 items-center justify-center rounded-lg border-0 bg-transparent p-0 transition-[background-color,color] duration-150 [&_svg]:size-4 ${
                      isHidden
                        ? "text-faint hover:bg-[var(--color-hover)] hover:text-ink"
                        : "text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                    }`}
                    aria-pressed={isHidden}
                    title={isHidden ? "Показывать в тулбаре на главной" : "Не отображать в тулбаре на главной"}
                    aria-label={
                      isHidden
                        ? `Показывать в тулбаре: ${item.label}`
                        : `Не отображать в тулбаре: ${item.label}`
                    }
                    onClick={() => toggleNavVisibility(state, item.id)}
                  >
                    {isHidden ? <EyeOffIcon /> : <EyeIcon />}
                  </button>
                </div>
              );
            })}
          </div>
        )
      ) : null}
    </section>
  );
}
