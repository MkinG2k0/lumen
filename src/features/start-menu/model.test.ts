import { describe, expect, it } from "vitest";

import { clampDock, defaultDock } from "@features/taskbar";
import { clampStartMenu, defaultStartMenu, startMenuPrefsKey } from "./model";
import { deriveStartMenuThemeVars, START_MENU_THEMES } from "./themes";

describe("start-menu model", () => {
  it("provides screenshot-faithful defaults", () => {
    const def = defaultStartMenu();
    expect(def.width).toBe(680);
    expect(def.height).toBe(526);
    expect(def.radius).toBe(26);
    expect(def.opacity).toBe(88);
    expect(def.pinnedCols).toBe(6);
    expect(def.collapsedRows).toBe(3);
    expect(def.iconSize).toBe(38);
    expect(def.allView).toBe("categories");
    expect(def.showSearch).toBe(false);
    expect(def.theme).toBe("glass");
    expect(def.avatarColor).toBe("#D91B5C");
  });

  it("clamps out-of-range dimensions and invalid fields", () => {
    const clamped = clampStartMenu({
      width: 200,
      height: 1200,
      radius: 99,
      opacity: 5,
      margin: 200,
      pinnedCols: 20,
      collapsedRows: 0,
      iconSize: 10,
      align: "invalid" as "center",
      allView: "invalid" as "categories",
      avatarColor: "bad",
      theme: "nonexistent",
      profileName: "   Камал Муталимов   ",
    });
    expect(clamped.width).toBe(520);
    expect(clamped.height).toBe(820);
    expect(clamped.radius).toBe(40);
    expect(clamped.opacity).toBe(30);
    expect(clamped.margin).toBe(48);
    expect(clamped.pinnedCols).toBe(8);
    expect(clamped.collapsedRows).toBe(1);
    expect(clamped.iconSize).toBe(26);
    expect(clamped.align).toBe("center");
    expect(clamped.allView).toBe("categories");
    expect(clamped.avatarColor).toBe("#D91B5C");
    expect(clamped.theme).toBe("glass");
    expect(clamped.profileName).toBe("Камал Муталимов");
  });

  it("derives theme variables and supports dock theme sync", () => {
    expect(START_MENU_THEMES.length).toBeGreaterThanOrEqual(5);
    const sm = defaultStartMenu();
    const vars = deriveStartMenuThemeVars(sm);
    expect(vars["--sm-bg-rgb"]).toBe("20, 23, 22");
    expect(vars["--sm-radius"]).toBe("26px");
    expect(vars["--sm-cols"]).toBe("6");

    const dock = clampDock({ ...defaultDock(), theme: "midnight", opacity: 75 });
    const synced = deriveStartMenuThemeVars({ ...sm, syncDockTheme: true }, dock);
    expect(synced["--sm-bg-rgb"]).toBe("15, 23, 42");
    expect(synced["--sm-alpha"]).toBe("0.75");
    expect(startMenuPrefsKey(sm)).toBe(startMenuPrefsKey(clampStartMenu(sm)));
  });
});
