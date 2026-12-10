import { describe, expect, it } from "vitest";

import { buildCrashDetails, formatCrashReport } from "./error-boundary";

describe("error-boundary", () => {
  it("preserves full error name, message, stack, and componentStack without truncation", () => {
    const longMsg =
      "Cannot read properties of undefined (reading 'kind') while rendering very deep peripheral configuration tree";
    const err = new TypeError(longMsg);
    err.stack = `TypeError: ${longMsg}\n    at ActionPicker (src/features/devices/action-editor.tsx:92:10)`;

    const details = buildCrashDetails(
      err,
      "\n    at ActionPicker\n    at MouseDetail",
      "окно: main · #/main/devices",
    );

    expect(details.name).toBe("TypeError");
    expect(details.message).toBe(longMsg);
    expect(details.where).toBe("окно: main · #/main/devices");
    expect(details.stack).toContain("action-editor.tsx:92:10");
    expect(details.componentStack).toContain("at ActionPicker");

    const report = formatCrashReport(details);
    expect(report).toContain(`TypeError: ${longMsg}`);
    expect(report).toContain("Место: окно: main · #/main/devices");
    expect(report).toContain("Стек:");
    expect(report).toContain("Компоненты React:");
  });

  it("handles non-Error thrown values cleanly", () => {
    const details = buildCrashDetails("boom", "", "");
    expect(details.name).toBe("Error");
    expect(details.message).toBe("boom");
    expect(details.stack).toBe("");
  });
});
