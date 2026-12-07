import { describe, expect, it } from "vitest";

import {
  DEFAULT_MIRROR_PREFS,
  createConcurrencyQueue,
  normalizeMirrorPrefs,
} from "./phone-prefs";

describe("phone preferences and thumb queue", () => {
  it("normalizes mirror prefs with defaults and valid maxSize clamping", () => {
    expect(normalizeMirrorPrefs(null)).toEqual(DEFAULT_MIRROR_PREFS);
    expect(
      normalizeMirrorPrefs({
        turnScreenOff: true,
        maxSize: 720,
        alwaysOnTop: false,
        audio: true,
        borderless: true,
      }),
    ).toEqual({
      turnScreenOff: true,
      maxSize: 720,
      alwaysOnTop: false,
      audio: true,
      borderless: true,
    });
    expect(normalizeMirrorPrefs({ maxSize: 999 as 1080 }).maxSize).toBe(1080);
  });

  it("caps concurrent thumbnail requests to maxConcurrent", async () => {
    const enqueue = createConcurrencyQueue(4);
    let active = 0;
    let maxSeen = 0;

    const tasks = Array.from({ length: 12 }, (_, idx) =>
      enqueue(async () => {
        active++;
        if (active > maxSeen) maxSeen = active;
        await new Promise((r) => setTimeout(r, 10));
        active--;
        return idx;
      }),
    );

    const results = await Promise.all(tasks);
    expect(results).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
    expect(maxSeen).toBeLessThanOrEqual(4);
    expect(maxSeen).toBe(4);
  });

  it("cancels queued tasks when AbortSignal aborts before execution", async () => {
    const enqueue = createConcurrencyQueue(1);
    let releaseFirst!: () => void;
    const firstGate = new Promise<void>((resolve) => {
      releaseFirst = resolve;
    });

    const ran: string[] = [];
    const c1 = new AbortController();
    const c2 = new AbortController();
    const c3 = new AbortController();

    const p1 = enqueue(async () => {
      ran.push("t1");
      await firstGate;
      return "r1";
    }, c1.signal);

    const p2 = enqueue(async () => {
      ran.push("t2");
      return "r2";
    }, c2.signal);

    const p3 = enqueue(async () => {
      ran.push("t3");
      return "r3";
    }, c3.signal);

    // Abort p2 while p1 is still holding the single concurrency slot
    c2.abort();
    await expect(p2).resolves.toBeNull();
    expect(ran).toEqual(["t1"]);

    releaseFirst();
    await expect(p1).resolves.toBe("r1");
    await expect(p3).resolves.toBe("r3");
    expect(ran).toEqual(["t1", "t3"]);
  });
});
