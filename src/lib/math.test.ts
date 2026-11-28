import { describe, expect, it } from "vitest";

import { evaluateExpression } from "./math";

describe("math", () => {
  it("evaluates arithmetic and rejects a bare number", () => {
    expect(evaluateExpression("2+2")).toBe(4);
    expect(evaluateExpression("10/4")).toBe(2.5);
    expect(evaluateExpression("2^3")).toBe(8);
    expect(evaluateExpression("(2+3)*4")).toBe(20);
    expect(evaluateExpression("50%")).toBe(0.5);
    expect(evaluateExpression("42")).toBeNull();
    expect(evaluateExpression("1/0")).toBeNull();
  });
});
