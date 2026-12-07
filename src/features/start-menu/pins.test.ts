import { describe, expect, it } from "vitest";

import type { StartMenuApp, StartMenuPin } from "@shared/model/types";
import {
  combineIntoFolder,
  createFolderWithApp,
  deleteFolder,
  groupAppsByCategory,
  isAppPinned,
  mockCatalogSnapshot,
  moveAppToFolder,
  movePin,
  pinApp,
  removeAppFromFolder,
  renameFolder,
  ungroupFolder,
  unpinApp,
} from "./pins";

describe("start-menu pins helpers", () => {
  const sample: StartMenuPin[] = [
    { kind: "app", appId: "chrome" },
    { kind: "app", appId: "vscode" },
    { kind: "folder", id: "f1", name: "Система", appIds: ["calc", "term"] },
  ];

  it("pins and unpins apps without duplicates and removes empty folders", () => {
    expect(isAppPinned(sample, "chrome")).toBe(true);
    expect(isAppPinned(sample, "term")).toBe(true);
    expect(isAppPinned(sample, "steam")).toBe(false);

    expect(pinApp(sample, "chrome")).toEqual(sample);
    const added = pinApp(sample, "steam");
    expect(added[added.length - 1]).toEqual({ kind: "app", appId: "steam" });

    const minusTerm = unpinApp(sample, "term");
    expect(minusTerm[2]).toEqual({ kind: "folder", id: "f1", name: "Система", appIds: ["calc"] });

    const minusCalc = unpinApp(minusTerm, "calc");
    expect(minusCalc).toHaveLength(2);
  });

  it("reorders pins and combines apps/folders", () => {
    const moved = movePin(sample, 0, 2);
    expect(moved.map((p) => (p.kind === "app" ? p.appId : p.id))).toEqual(["vscode", "f1", "chrome"]);

    const grouped = combineIntoFolder(sample, 0, 1, "Браузер и код");
    expect(grouped).toHaveLength(2);
    expect(grouped[0]).toMatchObject({
      kind: "folder",
      name: "Браузер и код",
      appIds: ["vscode", "chrome"],
    });

    const mergedIntoExisting = combineIntoFolder(sample, 0, 2);
    expect(mergedIntoExisting).toEqual([
      { kind: "app", appId: "vscode" },
      { kind: "folder", id: "f1", name: "Система", appIds: ["calc", "term", "chrome"] },
    ]);
  });

  it("creates, renames, extracts from, ungroups, and deletes folders", () => {
    const created = createFolderWithApp(sample, "chrome", "Сеть");
    expect(created[0]).toMatchObject({ kind: "folder", name: "Сеть", appIds: ["chrome"] });

    const movedToFolder = moveAppToFolder(sample, "vscode", "f1");
    expect(movedToFolder).toEqual([
      { kind: "app", appId: "chrome" },
      { kind: "folder", id: "f1", name: "Система", appIds: ["calc", "term", "vscode"] },
    ]);

    const extracted = removeAppFromFolder(sample, "f1", "calc");
    expect(extracted).toEqual([
      { kind: "app", appId: "chrome" },
      { kind: "app", appId: "vscode" },
      { kind: "folder", id: "f1", name: "Система", appIds: ["term"] },
      { kind: "app", appId: "calc" },
    ]);

    const renamed = renameFolder(sample, "f1", "Утилиты");
    expect(renamed[2]).toMatchObject({ name: "Утилиты" });

    const ungrouped = ungroupFolder(sample, "f1");
    expect(ungrouped).toEqual([
      { kind: "app", appId: "chrome" },
      { kind: "app", appId: "vscode" },
      { kind: "app", appId: "calc" },
      { kind: "app", appId: "term" },
    ]);

    const deleted = deleteFolder(sample, "f1");
    expect(deleted).toEqual([
      { kind: "app", appId: "chrome" },
      { kind: "app", appId: "vscode" },
    ]);
  });

  it("groups apps into non-empty ordered categories and builds mock catalog", () => {
    const apps: StartMenuApp[] = [
      {
        id: "1",
        name: "Telegram",
        icon: "",
        categoryId: "social",
        category: "Социальные сети",
        canRunAsAdmin: true,
        canOpenLocation: true,
      },
      {
        id: "2",
        name: "VS Code",
        icon: "",
        categoryId: "dev",
        category: "Разработка",
        canRunAsAdmin: true,
        canOpenLocation: true,
      },
    ];
    const groups = groupAppsByCategory(apps);
    expect(groups.map((g) => g.id)).toEqual(["dev", "social"]);

    const mock = mockCatalogSnapshot();
    expect(mock.apps.length).toBeGreaterThan(10);
    expect(mock.pins.length).toBeGreaterThan(10);
    expect(mock.recent.length).toBeGreaterThan(0);
  });
});
