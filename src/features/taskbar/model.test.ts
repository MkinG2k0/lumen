import { describe, expect, it } from "vitest";

import { clampDock, defaultDock, shortTitle } from "./model";

describe("dock title", () => {
  it("keeps the folder name from an explorer caption", () => {
    expect(shortTitle("mk - File Explorer", 18)).toBe("mk");
    expect(shortTitle("mk — Проводник", 18)).toBe("mk");
  });

  it("drops the browser name and trims a long page", () => {
    expect(shortTitle("Заметки - Google Chrome", 18)).toBe("Заметки");
    expect(shortTitle("Очень длинный заголовок окна", 8)).toBe("Очень д…");
  });
});

describe("dock prefs", () => {
  it("clamps sliders and keeps a valid accent", () => {
    const next = clampDock({ ...defaultDock(), height: 4, opacity: 200, accent: "gold", monitor: "cursor" });
    expect(next.height).toBe(40);
    expect(next.opacity).toBe(100);
    expect(next.accent).toBe("#EABB39");
    expect(next.monitor).toBe("cursor");
  });
});
