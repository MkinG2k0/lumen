import { describe, expect, it } from "vitest";

import {
  applyCustomTheme,
  applyPresetTheme,
  deriveThemeVariables,
  readStoredCustomThemes,
  restoreThemeOnStartup,
  subscribeThemeSync,
  upsertCustomTheme,
  writeStoredTheme,
} from "./theme";

const contrast = {
  panel: "#3a4bdb",
  ink: "#ffffff",
  line: "#0c1024",
  signal: "#3dcc6a",
};

function withMockWindowStorage(run: (ctx: {
  store: Map<string, string>;
  props: Map<string, string>;
  dataset: Record<string, string | undefined>;
  emitStorage: (key: string | null) => void;
}) => void) {
  const store = new Map<string, string>();
  const props = new Map<string, string>();
  const dataset: Record<string, string | undefined> = {};
  const listeners = new Map<string, Set<(event: unknown) => void>>();
  const prevWindow = (globalThis as { window?: unknown }).window;
  const prevDocument = (globalThis as { document?: unknown }).document;
  (globalThis as { window?: unknown }).window = {
    localStorage: {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => {
        store.set(key, value);
      },
      removeItem: (key: string) => {
        store.delete(key);
      },
    },
    addEventListener: (type: string, fn: (event: unknown) => void) => {
      const set = listeners.get(type) ?? new Set();
      set.add(fn);
      listeners.set(type, set);
    },
    removeEventListener: (type: string, fn: (event: unknown) => void) => {
      listeners.get(type)?.delete(fn);
    },
  };
  (globalThis as { document?: unknown }).document = {
    documentElement: {
      dataset,
      style: {
        colorScheme: "",
        setProperty: (key: string, value: string) => {
          props.set(key, value);
        },
        removeProperty: (key: string) => {
          if (key === "color-scheme") {
            (globalThis as { document: { documentElement: { style: { colorScheme: string } } } })
              .document.documentElement.style.colorScheme = "";
          }
          props.delete(key);
        },
      },
    },
  };
  const emitStorage = (key: string | null) => {
    for (const fn of listeners.get("storage") ?? []) {
      fn({ key });
    }
  };
  try {
    run({ store, props, dataset, emitStorage });
  } finally {
    if (prevWindow === undefined) {
      delete (globalThis as { window?: unknown }).window;
    } else {
      (globalThis as { window?: unknown }).window = prevWindow;
    }
    if (prevDocument === undefined) {
      delete (globalThis as { document?: unknown }).document;
    } else {
      (globalThis as { document?: unknown }).document = prevDocument;
    }
  }
}

describe("deriveThemeVariables", () => {
  it("keeps the four chosen colors on the surfaces that show them", () => {
    const vars = deriveThemeVariables(contrast);
    expect(vars["--color-panel"]).toBe("#3a4bdb");
    expect(vars["--color-ink"]).toBe("#ffffff");
    expect(vars["--color-line"]).toBe("#0c1024");
    expect(vars["--color-signal"]).toBe("#3dcc6a");
    expect(vars["--color-meter"]).toBe("#0c1024");
    expect(vars["--color-meter-fill"]).toBe("#3dcc6a");
    expect(vars["--color-surface"]).not.toBe("#3a4bdb");
    expect(vars["--color-glyph-edge"]).toBe("#0c1024");
  });

  it("moves cards toward the line color when it contrasts with the page", () => {
    const vars = deriveThemeVariables(contrast);
    const surface = vars["--color-surface"] ?? "";
    const blue = Number.parseInt(surface.slice(3, 5), 16);
    expect(blue).toBeLessThan(0x4b);
  });
});

describe("upsertCustomTheme", () => {
  it("updates an existing custom theme in place when id is passed", () => {
    withMockWindowStorage(() => {
      const first = upsertCustomTheme("Первая", contrast);
      const second = upsertCustomTheme("Вторая", {
        panel: "#101012",
        ink: "#f4f4f5",
        line: "#2a2a2e",
        signal: "#d5ddd0",
      });
      expect(first).not.toBeNull();
      expect(second).not.toBeNull();

      const updated = upsertCustomTheme(
        "Первая ред.",
        { panel: "#121316", ink: "#fafafa", line: "#30323a", signal: "#ff8844" },
        first!.id,
      );
      expect(updated).toEqual({
        id: first!.id,
        name: "Первая ред.",
        panel: "#121316",
        ink: "#fafafa",
        line: "#30323a",
        signal: "#ff8844",
      });

      const list = readStoredCustomThemes();
      expect(list).toHaveLength(2);
      expect(list[0]).toEqual(updated);
      expect(list[1]?.id).toBe(second!.id);
    });
  });
});

describe("subscribeThemeSync", () => {
  it("syncs preset and custom theme changes from storage events and clears overrides", () => {
    withMockWindowStorage(({ store, props, dataset, emitStorage }) => {
      const custom = upsertCustomTheme("Зелёная", contrast)!;
      applyCustomTheme(custom, false);
      expect(dataset.theme).toBe(custom.id);
      expect(props.get("--color-signal")).toBe("#3dcc6a");

      const stop = subscribeThemeSync();

      // Unrelated storage key should not disturb current theme.
      store.set("lumen.upsHistory", "[]");
      emitStorage("lumen.upsHistory");
      expect(dataset.theme).toBe(custom.id);

      // Switching to a preset theme clears custom variables and updates dataset.theme.
      store.delete("lumen.customThemeActive");
      store.set("lumen.theme", "windows");
      emitStorage("lumen.customThemeActive");
      expect(dataset.theme).toBe("windows");
      expect(props.has("--color-signal")).toBe(false);

      // Switching back to a custom theme restores custom CSS variables.
      store.set("lumen.customThemeActive", custom.id);
      emitStorage("lumen.customThemeActive");
      expect(dataset.theme).toBe(custom.id);
      expect(props.get("--color-signal")).toBe("#3dcc6a");

      stop();
      store.delete("lumen.customThemeActive");
      store.set("lumen.theme", "midnight");
      emitStorage("lumen.theme");
      expect(dataset.theme).toBe(custom.id);
    });
  });

  it("applies preset theme cleanly after custom theme and restores on startup", () => {
    withMockWindowStorage(({ props, dataset }) => {
      const custom = upsertCustomTheme("Тест", contrast)!;
      applyCustomTheme(custom, false);
      expect(props.get("--color-panel")).toBe("#3a4bdb");

      applyPresetTheme("windows", true);
      expect(dataset.theme).toBe("windows");
      expect(props.size).toBe(0);

      writeStoredTheme("liquid-glass");
      restoreThemeOnStartup(false);
      expect(dataset.theme).toBe("liquid-glass");

      writeStoredTheme("apple-widgets");
      restoreThemeOnStartup(false);
      expect(dataset.theme).toBe("apple-widgets");
    });
  });

  it("derives 5 signal tokens and preserves optional signals in storage", () => {
    const fallback = deriveThemeVariables(contrast);
    expect(fallback["--color-signal"]).toBe("#3dcc6a");
    expect(fallback["--color-signal-2"]).toBe("#3dcc6a");
    expect(fallback["--color-signal-5"]).toBe("#3dcc6a");

    withMockWindowStorage(({ props }) => {
      const multi = upsertCustomTheme("Мульти", {
        ...contrast,
        signal2: "#64d2ff",
        signal3: "#bf5af2",
        signal4: "#5e5ce6",
        signal5: "#ff9f0a",
        mid: "#30d158",
        warn: "#ff453a",
      })!;
      expect(multi.signal2).toBe("#64d2ff");
      expect(multi.signal5).toBe("#ff9f0a");
      expect(multi.mid).toBe("#30d158");
      applyCustomTheme(multi, false);
      expect(props.get("--color-signal-2")).toBe("#64d2ff");
      expect(props.get("--color-signal-3")).toBe("#bf5af2");
      expect(props.get("--color-signal-4")).toBe("#5e5ce6");
      expect(props.get("--color-signal-5")).toBe("#ff9f0a");
      expect(props.get("--color-mid")).toBe("#30d158");
      expect(props.get("--color-warn")).toBe("#ff453a");
      expect(readStoredCustomThemes().find((t) => t.id === multi.id)?.signal3).toBe("#bf5af2");
      expect(readStoredCustomThemes().find((t) => t.id === multi.id)?.mid).toBe("#30d158");
    });
  });
});
