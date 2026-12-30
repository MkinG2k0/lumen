import type { RefObject } from "react";
import { createPortal } from "react-dom";

import type { SelectOption } from "./select";
import type { SelectMenuBox } from "./select-place";

export function SelectMenu({
  listId,
  menuRef,
  options,
  value,
  activeIndex,
  box,
  ariaLabel,
  ariaLabelledBy,
  onActiveIndex,
  onChoose,
}: {
  listId: string;
  menuRef: RefObject<HTMLDivElement | null>;
  options: readonly SelectOption[];
  value: string;
  activeIndex: number;
  box: SelectMenuBox | null;
  ariaLabel?: string;
  ariaLabelledBy?: string;
  onActiveIndex: (index: number) => void;
  onChoose: (value: string) => void;
}) {
  if (typeof document === "undefined") return null;

  return createPortal(
    <div
      ref={menuRef}
      id={listId}
      role="listbox"
      aria-label={ariaLabel}
      aria-labelledby={ariaLabelledBy}
      className="fixed z-[80] overflow-auto rounded-xl border border-line bg-panel p-1 shadow-[0_14px_36px_rgba(0,0,0,0.55)]"
      style={
        box
          ? { left: box.left, top: box.top, width: box.width, maxHeight: box.maxHeight }
          : { left: 0, top: 0, width: 0, visibility: "hidden" }
      }
    >
      {options.map((option, index) => {
        const isSelected = option.value === value;
        const isActive = index === activeIndex;
        return (
          <button
            key={option.value}
            id={`${listId}-${index}`}
            type="button"
            role="option"
            data-index={index}
            aria-selected={isSelected}
            className={`flex w-full items-center rounded-lg border-0 px-2.5 py-2 text-left text-[13px] text-ink ${
              isActive || isSelected
                ? "bg-[var(--color-hover-strong)]"
                : "bg-transparent enabled:hover:bg-[var(--color-hover)]"
            }`}
            onMouseEnter={() => onActiveIndex(index)}
            onClick={() => onChoose(option.value)}
          >
            {option.label}
          </button>
        );
      })}
    </div>,
    document.body,
  );
}
