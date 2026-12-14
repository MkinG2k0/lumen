import { describe, expect, it, vi } from "vitest";

import { registerEscapeHandler } from "./escape-stack";

function createFakeDocument() {
  const listeners = new Map<string, Set<(event: KeyboardEvent) => void>>();
  return {
    addEventListener(type: string, fn: (event: KeyboardEvent) => void) {
      let set = listeners.get(type);
      if (!set) {
        set = new Set();
        listeners.set(type, set);
      }
      set.add(fn);
    },
    removeEventListener(type: string, fn: (event: KeyboardEvent) => void) {
      listeners.get(type)?.delete(fn);
    },
    dispatchKey(key: string, defaultPrevented = false) {
      const state = {
        key,
        defaultPrevented,
        preventDefault() {
          state.defaultPrevented = true;
        },
        stopPropagation: vi.fn(),
      };
      const event = state as unknown as KeyboardEvent;
      for (const fn of listeners.get("keydown") ?? []) {
        fn(event);
      }
      return event;
    },
  };
}

describe("escape-stack", () => {
  it("closes only the topmost registered modal and stops propagation", () => {
    const fakeDoc = createFakeDocument();
    vi.stubGlobal("document", fakeDoc);
    try {
      const first = vi.fn();
      const second = vi.fn();
      const unsubFirst = registerEscapeHandler(first);
      const unsubSecond = registerEscapeHandler(second);

      const ev1 = fakeDoc.dispatchKey("Escape");
      expect(second).toHaveBeenCalledTimes(1);
      expect(first).not.toHaveBeenCalled();
      expect(ev1.defaultPrevented).toBe(true);
      expect(ev1.stopPropagation).toHaveBeenCalledTimes(1);

      unsubSecond();

      const ev2 = fakeDoc.dispatchKey("Escape");
      expect(first).toHaveBeenCalledTimes(1);
      expect(ev2.defaultPrevented).toBe(true);

      unsubFirst();
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("ignores already defaultPrevented Escape events and non-Escape keys", () => {
    const fakeDoc = createFakeDocument();
    vi.stubGlobal("document", fakeDoc);
    try {
      const onClose = vi.fn();
      const unsub = registerEscapeHandler(onClose);

      fakeDoc.dispatchKey("Enter");
      fakeDoc.dispatchKey("Escape", true);
      expect(onClose).not.toHaveBeenCalled();

      unsub();
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
