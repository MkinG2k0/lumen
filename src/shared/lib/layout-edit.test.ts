import { describe, expect, it } from "vitest";

import { defaultLayout } from "@entities/panel";
import { addPage, removeWidget } from "./layout-edit";

describe("layout edit", () => {
  it("adds a page and removes a widget", () => {
    const layout = defaultLayout();
    const added = addPage(layout);
    expect(added?.layout.pages.length).toBe(layout.pages.length + 1);
    const removed = removeWidget(layout, 0, 0);
    expect(removed?.layout.pages[0]?.widgets.length).toBe(layout.pages[0].widgets.length - 1);
  });
});
