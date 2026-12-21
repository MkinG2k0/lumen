import { describe, expect, it } from "vitest";

import {
  appOrderKey,
  reorderAppsByKeys,
  reorderArray,
  shouldSuppressAppClickAfterDrag,
} from "./apps-dnd";

describe("apps-dnd", () => {
  it("resolves stable order key with hwnd fallback", () => {
    expect(appOrderKey({ hwnd: "0x1", orderKey: "pin:browser" })).toBe("pin:browser");
    expect(appOrderKey({ hwnd: "pin:Explorer" })).toBe("pin:Explorer");
  });

  it("reorders apps by keys while ignoring unknown keys and preserving unmentioned apps", () => {
    const a = { hwnd: "pin:A", orderKey: "pin:a" };
    const b = { hwnd: "0x1", orderKey: "pin:b" };
    const c = { hwnd: "0x2", orderKey: "hwnd:0x2" };
    const d = { hwnd: "0x3" };

    expect(
      reorderAppsByKeys([a, b, c, d], ["hwnd:0x2", "pin:a", "missing", "pin:a"]),
    ).toEqual([c, a, b, d]);

    expect(reorderAppsByKeys([a, b, c], ["unknown", "pin:b", "pin:a"])).toEqual([b, a, c]);
    expect(reorderAppsByKeys([a, b, c], ["pin:b", "pin:a", "hwnd:0x2"])).toEqual([b, a, c]);
  });

  it("reorders array cleanly and clamps out-of-bounds indices", () => {
    expect(reorderArray(["a", "b", "c", "d"], 0, 2)).toEqual(["b", "c", "a", "d"]);
    expect(reorderArray(["a", "b", "c", "d"], 3, 1)).toEqual(["a", "d", "b", "c"]);
    expect(reorderArray(["a", "b", "c", "d"], 1, 1)).toEqual(["a", "b", "c", "d"]);
    expect(reorderArray(["a", "b", "c"], 0, 99)).toEqual(["b", "c", "a"]);
  });

  it("suppresses app click only after an actual reorder or meaningful drag distance", () => {
    expect(shouldSuppressAppClickAfterDrag(1, 1, 0, 0)).toBe(false);
    expect(shouldSuppressAppClickAfterDrag(1, 1, 3, 4)).toBe(false);
    expect(shouldSuppressAppClickAfterDrag(1, 1, 7.9, 0)).toBe(false);
    expect(shouldSuppressAppClickAfterDrag(1, 1, 8, 0)).toBe(true);
    expect(shouldSuppressAppClickAfterDrag(1, 1, 6, 6)).toBe(true);
    expect(shouldSuppressAppClickAfterDrag(1, 2, 0, 0)).toBe(true);
    expect(shouldSuppressAppClickAfterDrag(0, 0, 2, 1)).toBe(false);
  });
});
