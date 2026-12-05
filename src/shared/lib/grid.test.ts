import { describe, expect, it } from "vitest";

import { makeWidget } from "@entities/panel";
import { placeAt, resizeWidget } from "./grid";

describe("grid", () => {
  it("places a widget and refuses an occupied cell", () => {
    const placed = placeAt([], { kind: "text" }, 0, 0);
    expect(placed?.widgets).toHaveLength(1);
    expect(placed?.note).toBe("");
    const neighbour = makeWidget("text", "b", { col: 2, row: 0 });
    const blocked = placeAt([...(placed?.widgets ?? []), neighbour], { from: 1 }, 0, 0);
    expect(blocked?.note).toBe("Ячейка занята");
    expect(blocked?.widgets[1]?.col).toBe(2);
  });

  it("rejects a resize that hits a neighbour", () => {
    const first = makeWidget("cpu", "", { col: 0, row: 0 });
    const second = makeWidget("gpu", "", { col: 2, row: 0 });
    const resized = resizeWidget([first, second], 0, 4, 2);
    expect(resized?.note).not.toBe("");
  });
});
