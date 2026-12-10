import type { ReactNode } from "react";

import { COLOR_PALETTE, SIZE_PRESETS, type SizePreset, type ToolKind } from "./types";

type Props = {
  tool: ToolKind;
  color: string;
  size: SizePreset;
  canUndo: boolean;
  canRedo: boolean;
  busy: boolean;
  onTool: (tool: ToolKind) => void;
  onColor: (color: string) => void;
  onSize: (size: SizePreset) => void;
  onUndo: () => void;
  onRedo: () => void;
  onConfirm: () => void;
  onCancel: () => void;
};

const TOOLS: Array<{ id: ToolKind; label: string; key: string; icon: ReactNode }> = [
  {
    id: "select",
    label: "Область",
    key: "1",
    icon: (
      <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
        <path d="M2.5 5.5V3a.5.5 0 0 1 .5-.5h2.5M10.5 2.5H13a.5.5 0 0 1 .5.5v2.5M13.5 10.5V13a.5.5 0 0 1-.5.5h-2.5M5.5 13.5H3a.5.5 0 0 1-.5-.5v-2.5" strokeLinecap="round" />
      </svg>
    ),
  },
  {
    id: "pen",
    label: "Ручка",
    key: "2",
    icon: (
      <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
        <path d="M11.3 2.3a1.4 1.4 0 0 1 2 2L5.5 12.1 2.5 13l.9-3 7.9-7.7Z" strokeLinejoin="round" />
      </svg>
    ),
  },
  {
    id: "rect",
    label: "Квадрат",
    key: "3",
    icon: (
      <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
        <rect x="2.5" y="3" width="11" height="10" rx="1.4" />
      </svg>
    ),
  },
  {
    id: "arrow",
    label: "Стрелка",
    key: "4",
    icon: (
      <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
        <path d="M3 13 13 3M7.5 3H13v5.5" strokeLinecap="round" strokeLinejoin="round" />
      </svg>
    ),
  },
  {
    id: "blur",
    label: "Блюр",
    key: "5",
    icon: (
      <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4">
        <rect x="2.5" y="3" width="11" height="10" rx="1.5" strokeDasharray="2.2 1.8" />
        <circle cx="6.2" cy="8" r="1.2" fill="currentColor" stroke="none" />
        <circle cx="9.8" cy="8" r="1.2" fill="currentColor" stroke="none" />
      </svg>
    ),
  },
];

export function OverlayToolbar({
  tool,
  color,
  size,
  canUndo,
  canRedo,
  busy,
  onTool,
  onColor,
  onSize,
  onUndo,
  onRedo,
  onConfirm,
  onCancel,
}: Props) {
  const showColors = tool === "pen" || tool === "rect" || tool === "arrow";
  const showSizes = tool !== "select";

  return (
    <div
      className="fixed top-2.5 left-1/2 z-20 flex -translate-x-1/2 select-none items-center gap-0.5 rounded-xl border border-white/15 bg-[#101012]/92 px-1.5 py-1 text-[#f4f4f5] shadow-[0_10px_28px_rgba(0,0,0,0.55)] backdrop-blur-md"
      onMouseDown={(e) => e.stopPropagation()}
      onMouseUp={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
    >
      <div className="flex items-center gap-0.5">
        {TOOLS.map((item) => {
          const active = tool === item.id;
          return (
            <button
              key={item.id}
              type="button"
              disabled={busy}
              title={`${item.label} (${item.key})`}
              aria-label={item.label}
              aria-pressed={active}
              onClick={() => onTool(item.id)}
              className={`inline-flex size-6.5 items-center justify-center rounded-lg border transition-colors ${
                active
                  ? "border-white/25 bg-white/16 text-white"
                  : "border-transparent bg-transparent text-[#a1a1aa] hover:bg-white/8 hover:text-white"
              }`}
            >
              {item.icon}
            </button>
          );
        })}
      </div>

      {showColors && (
        <>
          <span className="mx-0.5 h-4 w-px bg-white/12" />
          <div className="flex items-center gap-1 px-0.5" role="group" aria-label="Цвет">
            {COLOR_PALETTE.map((swatch) => {
              const active = color === swatch;
              return (
                <button
                  key={swatch}
                  type="button"
                  disabled={busy}
                  aria-label={`Цвет ${swatch}`}
                  aria-pressed={active}
                  onClick={() => onColor(swatch)}
                  className={`size-3.5 rounded-full border transition-transform ${
                    active ? "scale-110 border-white ring-1 ring-white/40" : "border-white/25 hover:scale-110"
                  }`}
                  style={{ backgroundColor: swatch }}
                />
              );
            })}
          </div>
        </>
      )}

      {showSizes && (
        <>
          <span className="mx-0.5 h-4 w-px bg-white/12" />
          <div className="flex items-center gap-0.5 rounded-lg bg-white/6 p-0.5" role="group" aria-label="Размер">
            {(["s", "m", "l"] as const).map((preset) => {
              const active = size === preset;
              return (
                <button
                  key={preset}
                  type="button"
                  disabled={busy}
                  aria-pressed={active}
                  onClick={() => onSize(preset)}
                  className={`rounded-md border-0 px-1.5 py-0.5 text-[11px] font-medium transition-colors ${
                    active ? "bg-white/18 text-white" : "bg-transparent text-[#a1a1aa] hover:text-white"
                  }`}
                >
                  {SIZE_PRESETS[preset].label}
                </button>
              );
            })}
          </div>
        </>
      )}

      <span className="mx-0.5 h-4 w-px bg-white/12" />

      <div className="flex items-center gap-0.5">
        <button
          type="button"
          disabled={busy || !canUndo}
          title="Отменить (Ctrl+Z)"
          aria-label="Отменить"
          onClick={onUndo}
          className="inline-flex size-6.5 items-center justify-center rounded-lg border-0 bg-transparent text-[#a1a1aa] hover:bg-white/10 hover:text-white"
        >
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
            <path d="M5.5 4.5 2.5 7.5l3 3M3 7.5h7a3.5 3.5 0 1 1 0 7H8" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        </button>
        <button
          type="button"
          disabled={busy || !canRedo}
          title="Повторить (Ctrl+Y)"
          aria-label="Повторить"
          onClick={onRedo}
          className="inline-flex size-6.5 items-center justify-center rounded-lg border-0 bg-transparent text-[#a1a1aa] hover:bg-white/10 hover:text-white"
        >
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
            <path d="M10.5 4.5 13.5 7.5l-3 3M13 7.5H6a3.5 3.5 0 1 0 0 7h2" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        </button>
      </div>

      <span className="mx-0.5 h-4 w-px bg-white/12" />

      <button
        type="button"
        disabled={busy}
        title="Сохранить и скопировать (Enter)"
        onClick={onConfirm}
        className="inline-flex h-6.5 items-center gap-1 rounded-lg border border-emerald-400/35 bg-emerald-500/20 px-2 text-[11px] font-medium text-emerald-100 hover:bg-emerald-500/30"
      >
        ✓ Готово
      </button>
      <button
        type="button"
        disabled={busy}
        title="Отмена (Esc)"
        aria-label="Отмена"
        onClick={onCancel}
        className="inline-flex size-6.5 items-center justify-center rounded-lg border-0 bg-transparent text-[12px] text-[#a1a1aa] hover:bg-white/10 hover:text-white"
      >
        ✕
      </button>
    </div>
  );
}
