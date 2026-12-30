import { useCallback, useId, useRef, useState, type KeyboardEvent } from "react";

import { useEscapeClose } from "@shared/lib/escape-stack";
import { ExpandIcon } from "./icons";
import { selectKeyAction, wrapIndex } from "./select-keys";
import { SelectMenu } from "./select-menu";
import { type SelectMenuBox } from "./select-place";
import { useSelectActiveScroll, useSelectDismiss, useSelectMenuBox } from "./use-select-menu";

export type SelectOption = {
  value: string;
  label: string;
};

const TRIGGER_CLASS =
  "lumen-input flex w-full items-center justify-between gap-2 rounded-xl border border-line bg-surface px-3 py-2.5 text-left text-[13px] text-ink outline-none transition-[border-color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

function optionIndex(options: readonly SelectOption[], value: string) {
  const index = options.findIndex((option) => option.value === value);
  return index >= 0 ? index : 0;
}

export function Select({
  value,
  options,
  onChange,
  disabled = false,
  id,
  "aria-label": ariaLabel,
  "aria-labelledby": ariaLabelledBy,
}: {
  value: string;
  options: readonly SelectOption[];
  onChange: (value: string) => void;
  disabled?: boolean;
  id?: string;
  "aria-label"?: string;
  "aria-labelledby"?: string;
}) {
  const listId = useId();
  const triggerRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState(() => optionIndex(options, value));
  const [box, setBox] = useState<SelectMenuBox | null>(null);
  const selected = options.find((option) => option.value === value);
  const close = useCallback(() => setOpen(false), []);

  const openMenu = () => {
    if (disabled || options.length === 0) return;
    setActiveIndex(optionIndex(options, value));
    setOpen(true);
  };

  const choose = (next: string) => {
    if (next !== value) onChange(next);
    setOpen(false);
    triggerRef.current?.focus();
  };

  useEscapeClose(open, close);
  useSelectMenuBox(open, options.length, triggerRef, menuRef, setBox);
  useSelectDismiss(open, triggerRef, menuRef, close);
  useSelectActiveScroll(open, activeIndex, menuRef);

  const onTriggerKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (disabled) return;
    const action = selectKeyAction(event.key, open);
    if (action.type === "none") return;
    if (action.type !== "close") event.preventDefault();
    if (action.type === "open") openMenu();
    else if (action.type === "close") setOpen(false);
    else if (action.type === "choose") {
      const option = options[activeIndex];
      if (option) choose(option.value);
    } else if (action.type === "move") {
      setActiveIndex((current) => wrapIndex(current, action.delta, options.length));
    } else if (action.type === "home") setActiveIndex(0);
    else if (action.type === "end") setActiveIndex(options.length - 1);
  };

  return (
    <>
      <button
        ref={triggerRef}
        id={id}
        type="button"
        className={TRIGGER_CLASS}
        disabled={disabled}
        role="combobox"
        aria-expanded={open}
        aria-controls={listId}
        aria-haspopup="listbox"
        aria-activedescendant={open ? `${listId}-${activeIndex}` : undefined}
        aria-label={ariaLabel}
        aria-labelledby={ariaLabelledBy}
        onClick={() => (open ? close() : openMenu())}
        onKeyDown={onTriggerKeyDown}
      >
        <span className="min-w-0 truncate">{selected?.label ?? ""}</span>
        <span className="shrink-0 text-muted">
          <ExpandIcon open={open} />
        </span>
      </button>
      {open ? (
        <SelectMenu
          listId={listId}
          menuRef={menuRef}
          options={options}
          value={value}
          activeIndex={activeIndex}
          box={box}
          ariaLabel={ariaLabel}
          ariaLabelledBy={ariaLabelledBy}
          onActiveIndex={setActiveIndex}
          onChoose={choose}
        />
      ) : null}
    </>
  );
}
