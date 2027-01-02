import { beforeEach, describe, expect, it } from "vitest";

import { clampNotificationPrefs, DEFAULT_NOTIFICATION_PREFS } from "@shared/model/types";
import {
  accentSidesForPosition,
  computeStackCardStyle,
  computeStackHeight,
  extractErrorMessage,
  MAX_STACK_ITEMS,
  notify,
  type NoticePayload,
} from "./index";

describe("notifications", () => {
  beforeEach(() => {
    notify.setBrowserPrefs({ ...DEFAULT_NOTIFICATION_PREFS });
    notify.dismiss();
  });

  it("clamps notification prefs and normalizes invalid position/monitor", () => {
    const clamped = clampNotificationPrefs({
      enabled: false,
      position: "center" as never,
      monitor: "weird" as never,
      margin: 999,
      durationMs: 250,
      showProgress: false,
      compact: true,
      sound: true,
      replaceSystem: true,
    });
    expect(clamped).toEqual({
      enabled: false,
      position: "bottom-right",
      monitor: "cursor",
      margin: 120,
      durationMs: 1000,
      showProgress: false,
      compact: true,
      sound: true,
      replaceSystem: true,
      target: "pc",
      phoneDeviceId: null,
    });
  });

  it("dispatches browser notifications with configured position and options", () => {
    notify.setBrowserPrefs({
      position: "top-left",
      compact: true,
      durationMs: 4500,
      showProgress: false,
    });

    let latest: NoticePayload | null = null;
    const stop = notify.subscribeBrowser((item) => {
      latest = item;
    });

    notify.success("Скриншот сохранён", "shot.png · скопировано", { source: "Скриншот" });
    expect(latest).toMatchObject({
      title: "Скриншот сохранён",
      body: "shot.png · скопировано",
      tone: "success",
      source: "Скриншот",
      position: "top-left",
      compact: true,
      durationMs: 4500,
      showProgress: false,
    });

    notify.dismiss();
    expect(latest).toBeNull();
    stop();
  });

  it("suppresses notifications when disabled in prefs", () => {
    notify.setBrowserPrefs({ enabled: false });
    let latest: NoticePayload | null = null;
    const stop = notify.subscribeBrowser((item) => {
      latest = item;
    });

    notify.info("Скрытое уведомление");
    expect(latest).toBeNull();
    stop();
  });

  it("extracts messages from Error, string, and unknown reasons", () => {
    expect(extractErrorMessage(new Error("Нет доступа"))).toBe("Нет доступа");
    expect(extractErrorMessage("  Таймаут  ")).toBe("Таймаут");
    expect(extractErrorMessage(null, "Ошибка")).toBe("Ошибка");

    let latest: NoticePayload | null = null;
    const stop = notify.subscribeBrowser((item) => {
      latest = item;
    });

    notify.fromError(new Error("Диск заполнен"), "Не сохранилось", { source: "Система" });
    expect(latest).toMatchObject({
      title: "Не сохранилось",
      body: "Диск заполнен",
      tone: "error",
      source: "Система",
    });
    stop();
  });

  it("places accent strips based on screen position", () => {
    expect(accentSidesForPosition("top-right")).toEqual({ left: true, right: false });
    expect(accentSidesForPosition("bottom-right")).toEqual({ left: true, right: false });
    expect(accentSidesForPosition("top-left")).toEqual({ left: false, right: true });
    expect(accentSidesForPosition("bottom-left")).toEqual({ left: false, right: true });
    expect(accentSidesForPosition("top-center")).toEqual({ left: true, right: true });
    expect(accentSidesForPosition("bottom-center")).toEqual({ left: true, right: true });
  });

  it("stacks browser notifications newest-first, caps at MAX_STACK_ITEMS, and dismisses individually", () => {
    let stack: NoticePayload[] = [];
    const stop = notify.subscribeBrowserStack((items) => {
      stack = items;
    });

    for (let i = 1; i <= MAX_STACK_ITEMS + 2; i += 1) {
      notify.info(`Уведомление ${i}`);
    }
    expect(stack).toHaveLength(MAX_STACK_ITEMS);
    expect(stack[0].title).toBe(`Уведомление ${MAX_STACK_ITEMS + 2}`);

    const secondId = stack[1].id;
    notify.dismiss(secondId);
    expect(stack).toHaveLength(MAX_STACK_ITEMS - 1);
    expect(stack.some((item) => item.id === secondId)).toBe(false);

    notify.dismiss();
    expect(stack).toHaveLength(0);
    stop();
  });

  it("computes collapsed deck and expanded fan-out geometry for top and bottom positions", () => {
    // Снизу: свёрнутый стек уходит вверх (отрицательный translateY), масштаб и прозрачность падают
    const b0 = computeStackCardStyle(0, 4, false, "bottom-right", false);
    const b1 = computeStackCardStyle(1, 4, false, "bottom-right", false);
    const b3 = computeStackCardStyle(3, 4, false, "bottom-right", false);
    expect(b0).toMatchObject({ translateY: 0, scale: 1, opacity: 1, interactive: true });
    expect(b1.translateY).toBeLessThan(0);
    expect(b1.scale).toBeLessThan(1);
    expect(b1.interactive).toBe(false);
    expect(b3.opacity).toBe(0);

    // При наведении (expanded) все карточки раскрываются в полный размер и становятся кликабельными
    const b1Expanded = computeStackCardStyle(1, 4, true, "bottom-right", false);
    const t1Expanded = computeStackCardStyle(1, 4, true, "top-right", false);
    expect(b1Expanded).toMatchObject({ scale: 1, opacity: 1, interactive: true });
    expect(b1Expanded.translateY).toBeLessThan(b1.translateY);
    expect(t1Expanded.translateY).toBeGreaterThan(0);

    // Высота стека растёт при раскрытии
    expect(computeStackHeight(3, true, false)).toBeGreaterThan(computeStackHeight(3, false, false));
    expect(computeStackHeight(5, false, false)).toBe(computeStackHeight(3, false, false));
  });

  it("keeps priority notifications at the top of the stack with extended duration", () => {
    let stack: NoticePayload[] = [];
    const stop = notify.subscribeBrowserStack((items) => {
      stack = items;
    });

    notify.info("Обычное 1");
    notify.info("Приоритетное", "Скоро намаз", { source: "Намаз", priority: true });
    notify.info("Обычное 2");

    expect(stack[0].title).toBe("Приоритетное");
    expect(stack[0].priority).toBe(true);
    expect(stack[0].durationMs).toBeGreaterThanOrEqual(12000);
    expect(stack[0].sound).toBe(true);
    expect(stack[1].title).toBe("Обычное 2");
    expect(stack[2].title).toBe("Обычное 1");

    stop();
  });
});
