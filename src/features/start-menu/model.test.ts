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
      theme: "nonexistent",
    });
    expect(clamped.width).toBe(520);
    expect(clamped.height).toBe(820);
    expect(clamped.radius).toBe(40);
    expect(clamped.opacity).toBe(30);
    expect(clamped.margin).toBe(48);
    expect(clamped.pinnedCols).toBe(8);
    expect(clamped.collapsedRows).toBe(1);
    expect(clamped.iconSize).toBe(20);
    expect(clamped.align).toBe("center");
    expect(clamped.allView).toBe("categories");
    expect(clamped.theme).toBe("glass");
  });

  it("derives theme variables and supports dock theme sync", () => {
    expect(START_MENU_THEMES.length).toBeGreaterThanOrEqual(5);
    const sm = defaultStartMenu();
    const vars = deriveStartMenuThemeVars(sm, null, "#e6e6e6");
    expect(vars["--sm-bg-rgb"]).toBe("20, 23, 22");
    expect(vars["--sm-radius"]).toBe("26px");
    expect(vars["--sm-icon"]).toBe("38px");
    expect(vars["--sm-icon-sm"]).toBe("27px");
    expect(vars["--sm-cat-card"]).toBe("128px");
    expect(vars["--sm-cols"]).toBe("6");
    expect(vars["--sm-avatar-bg"]).toBe("#E6E6E6");
    expect(vars["--sm-avatar-ink"]).toBe("#161616");

    const smallVars = deriveStartMenuThemeVars({ ...sm, iconSize: 20 }, null, "#e6e6e6");
    expect(smallVars["--sm-icon"]).toBe("20px");
    expect(smallVars["--sm-icon-sm"]).toBe("16px");
    expect(smallVars["--sm-cat-card"]).toBe("92px");

    const dock = clampDock({ ...defaultDock(), theme: "midnight", opacity: 75 });
    const synced = deriveStartMenuThemeVars({ ...sm, syncDockTheme: true }, dock, "#0078d4");
    expect(synced["--sm-bg-rgb"]).toBe("15, 23, 42");
    expect(synced["--sm-alpha"]).toBe("0.75");
    expect(synced["--shell-bg"]).toBe("rgba(15, 23, 42, 0.75)");
    expect(synced["--sm-upper-bg"]).toBe("transparent");
    expect(synced["--sm-footer-bg"]).toBe("transparent");
    expect(synced["--sm-avatar-bg"]).toBe("#0078D4");
    expect(synced["--sm-avatar-ink"]).toBe("#ffffff");
    const unsynced = deriveStartMenuThemeVars({ ...sm, syncDockTheme: false }, dock, "#0078d4");
    expect(unsynced["--shell-bg"]).toBe("rgba(15, 23, 42, 0.75)");
    expect(startMenuPrefsKey(sm)).toBe(startMenuPrefsKey(clampStartMenu(sm)));
  });
});
