import { describe, expect, it } from "vitest";

import { flipKeyboardLayout, searchStartApps } from "./search";

describe("start-menu app search", () => {
  it("returns empty list for blank queries", () => {
    expect(searchStartApps("")).toEqual([]);
    expect(searchStartApps("   ")).toEqual([]);
  });

  it("ranks prefix matches first and includes substring matches", () => {
    const steam = searchStartApps("ste");
    expect(steam[0]?.name).toBe("Steam");

    const code = searchStartApps("code");
    expect(code.some((item) => item.name === "VS Code")).toBe(true);
  });

  it("matches across Russian and English QWERTY layouts", () => {
    expect(flipKeyboardLayout("сркщьу")).toBe("chrome");
    const chromeHits = searchStartApps("сркщьу");
    expect(chromeHits.some((item) => item.name === "Google Chrome")).toBe(true);

    const calcHits = searchStartApps("rfkmr");
    expect(calcHits[0]?.name).toBe("Калькулятор");
  });

  it("supports custom generic app lists", () => {
    const custom = [
      { id: "a", name: "Obsidian", category: "Производительность" },
      { id: "b", name: "Blender", category: "Творчество" },
    ];
    expect(searchStartApps("obs", custom)).toEqual([custom[0]]);
  });
});
