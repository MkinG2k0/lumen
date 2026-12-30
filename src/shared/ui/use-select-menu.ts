import { useEffect, useLayoutEffect, type RefObject } from "react";

import { placeSelectMenu, type SelectMenuBox } from "./select-place";

export function useSelectMenuBox(
  open: boolean,
  optionCount: number,
  triggerRef: RefObject<HTMLButtonElement | null>,
  menuRef: RefObject<HTMLDivElement | null>,
  setBox: (box: SelectMenuBox | null) => void,
) {
  useLayoutEffect(() => {
    if (!open) {
      setBox(null);
      return;
    }
    const place = () => {
      const trigger = triggerRef.current;
      if (!trigger) return;
      const rect = trigger.getBoundingClientRect();
      const menuHeight = menuRef.current?.offsetHeight ?? optionCount * 36 + 8;
      setBox(
        placeSelectMenu(
          { left: rect.left, top: rect.top, width: rect.width, height: rect.height },
          { width: window.innerWidth, height: window.innerHeight },
          menuHeight,
        ),
      );
    };
    place();
    const frame = window.requestAnimationFrame(place);
    window.addEventListener("resize", place);
    window.addEventListener("scroll", place, true);
    return () => {
      window.cancelAnimationFrame(frame);
      window.removeEventListener("resize", place);
      window.removeEventListener("scroll", place, true);
    };
  }, [menuRef, open, optionCount, setBox, triggerRef]);
}

export function useSelectDismiss(
  open: boolean,
  triggerRef: RefObject<HTMLButtonElement | null>,
  menuRef: RefObject<HTMLDivElement | null>,
  onClose: () => void,
) {
  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target;
      if (!(target instanceof Node)) return;
      if (triggerRef.current?.contains(target) || menuRef.current?.contains(target)) return;
      onClose();
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => document.removeEventListener("pointerdown", onPointerDown, true);
  }, [menuRef, onClose, open, triggerRef]);
}

export function useSelectActiveScroll(
  open: boolean,
  activeIndex: number,
  menuRef: RefObject<HTMLDivElement | null>,
) {
  useEffect(() => {
    if (!open) return;
    const item = menuRef.current?.querySelector(`[data-index="${activeIndex}"]`);
    if (item instanceof HTMLElement) item.scrollIntoView({ block: "nearest" });
  }, [activeIndex, menuRef, open]);
}
