import { describe, expect, it } from "vitest";

import { FEATURES } from "@entities/feature";
import { welcomeFeatures } from "./welcome-features";

describe("welcomeFeatures", () => {
  it("starts with buffer, charge, load, translate and notes", () => {
    const features = welcomeFeatures();
    const on = FEATURES.filter((feature) => features[feature.id]).map((feature) => feature.id);
    expect(on.sort()).toEqual(["clipboard", "devices", "load", "notes", "translate"]);
  });
});
