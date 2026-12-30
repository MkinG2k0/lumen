import { describe, expect, it } from "vitest";

import { selectKeyAction, wrapIndex } from "./select-keys";

describe("selectKeyAction", () => {
  it("opens from the closed trigger", () => {
    expect(selectKeyAction("ArrowDown", false)).toEqual({ type: "open" });
    expect(selectKeyAction("Enter", false)).toEqual({ type: "open" });
    expect(selectKeyAction("Home", false)).toEqual({ type: "none" });
  });

  it("moves and chooses while open", () => {
    expect(selectKeyAction("ArrowDown", true)).toEqual({ type: "move", delta: 1 });
    expect(selectKeyAction("ArrowUp", true)).toEqual({ type: "move", delta: -1 });
    expect(selectKeyAction("Enter", true)).toEqual({ type: "choose" });
    expect(selectKeyAction("Tab", true)).toEqual({ type: "close" });
  });
});

describe("wrapIndex", () => {
  it("wraps around the option list", () => {
    expect(wrapIndex(1, 1, 2)).toBe(0);
    expect(wrapIndex(0, -1, 2)).toBe(1);
  });
});
