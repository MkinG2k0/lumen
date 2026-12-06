import { describe, expect, it } from "vitest";

import { deriveThemeVariables, readStoredCustomThemes, upsertCustomTheme } from "./theme";

const contrast = {
  panel: "#3a4bdb",
  ink: "#ffffff",
  line: "#0c1024",
  signal: "#3dcc6a",
};

function withMockWindowStorage(run: () => void) {
  const store = new Map<string, string>();
  const prevWindow = (globalThis as { window?: unknown }).window;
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
  };
  try {
    run();
  } finally {
    if (prevWindow === undefined) {
      delete (globalThis as { window?: unknown }).window;
    } else {
      (globalThis as { window?: unknown }).window = prevWindow;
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
