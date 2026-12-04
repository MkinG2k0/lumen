import { describe, expect, it } from "vitest";

import { deriveThemeVariables } from "./theme";

const contrast = {
  panel: "#3a4bdb",
  ink: "#ffffff",
  line: "#0c1024",
  signal: "#3dcc6a",
};

describe("deriveThemeVariables", () => {
  it("keeps the four chosen colors on the surfaces that show them", () => {
    const vars = deriveThemeVariables(contrast);
    expect(vars["--color-panel"]).toBe("#3a4bdb");
    expect(vars["--color-ink"]).toBe("#ffffff");
    expect(vars["--color-line"]).toBe("#0c1024");
    expect(vars["--color-signal"]).toBe("#3dcc6a");
    expect(vars["--color-meter"]).toBe("#0c1024");
    expect(vars["--color-meter-fill"]).toBe("#3dcc6a");
    expect(vars["--color-surface"]).not.toBe("#3a4bdb");
    expect(vars["--color-glyph-edge"]).toBe("#0c1024");
  });

  it("moves cards toward the line color when it contrasts with the page", () => {
    const vars = deriveThemeVariables(contrast);
    const surface = vars["--color-surface"] ?? "";
    const blue = Number.parseInt(surface.slice(3, 5), 16);
    expect(blue).toBeLessThan(0x4b);
  });
});
