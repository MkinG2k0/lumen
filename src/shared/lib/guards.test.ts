import { describe, expect, it } from "vitest";

import {
  isArray,
  isBoolean,
  isFiniteNumber,
  isNil,
  isNumber,
  isPlainObject,
  isString,
} from "./guards";

describe("guards", () => {
  it("checks strings and booleans", () => {
    expect(isString("")).toBe(true);
    expect(isString("abc")).toBe(true);
    expect(isString(123)).toBe(false);
    expect(isString(null)).toBe(false);

    expect(isBoolean(true)).toBe(true);
    expect(isBoolean(false)).toBe(true);
    expect(isBoolean(0)).toBe(false);
    expect(isBoolean("true")).toBe(false);
  });

  it("checks numbers and finite numbers", () => {
    expect(isNumber(0)).toBe(true);
    expect(isNumber(NaN)).toBe(true);
    expect(isNumber(Infinity)).toBe(true);
    expect(isNumber("1")).toBe(false);

    expect(isFiniteNumber(0)).toBe(true);
    expect(isFiniteNumber(42.5)).toBe(true);
    expect(isFiniteNumber(NaN)).toBe(false);
    expect(isFiniteNumber(Infinity)).toBe(false);
    expect(isFiniteNumber(-Infinity)).toBe(false);
    expect(isFiniteNumber("42")).toBe(false);
  });

  it("checks arrays, plain objects, and nil", () => {
    expect(isArray([])).toBe(true);
    expect(isArray([1, 2])).toBe(true);
    expect(isArray({})).toBe(false);

    expect(isPlainObject({})).toBe(true);
    expect(isPlainObject({ a: 1 })).toBe(true);
    expect(isPlainObject(Object.create(null))).toBe(true);
    expect(isPlainObject(null)).toBe(false);
    expect(isPlainObject([])).toBe(false);
    expect(isPlainObject(new Date())).toBe(false);
    expect(isPlainObject("str")).toBe(false);

    expect(isNil(null)).toBe(true);
    expect(isNil(undefined)).toBe(true);
    expect(isNil(0)).toBe(false);
    expect(isNil("")).toBe(false);
    expect(isNil(false)).toBe(false);
  });
});
