import { beforeEach, describe, expect, it, vi } from "vitest";
import type {
  CompanionInfo,
  CompanionLiveStatus,
  CompanionMediaItem,
  PhoneStatus,
} from "@shared/model/types";

const mockApi = vi.hoisted(() => ({
  phoneCompanionInfo: vi.fn(),
  phoneCompanionStatus: vi.fn(),
  phoneCompanionMedia: vi.fn(),
  phoneCompanionThumb: vi.fn(),
  phoneStatus: vi.fn(),
}));

const mockDesktop = vi.hoisted(() => vi.fn(() => true));

vi.mock("@shared/api", () => ({
  api: mockApi,
  desktop: mockDesktop,
}));

import {
  getCachedSidebarLargeThumb,
  getCachedSidebarThumb,
  getPhoneSidebarSnapshot,
  loadSidebarLargeThumb,
  loadSidebarThumb,
  markPhoneMediaDirty,
  refreshPhoneSidebarCache,
  resetPhoneSidebarCacheForTests,
  SIDEBAR_MEDIA_DISPLAY_LIMIT,
  SIDEBAR_MEDIA_FETCH_LIMIT,
} from "./phone-sidebar-cache";

function makeInfo(overrides?: Partial<CompanionInfo>): CompanionInfo {
  return {
    paired: true,
    host: "192.168.1.40",
    port: 18765,
    deviceName: "Pixel 8",
    discovered: [],
    apkPath: null,
    downloadDir: "C:\\Users\\User\\Downloads\\Lumen",
    customDownloadDir: false,
    ...overrides,
  };
}

function makeLive(overrides?: Partial<CompanionLiveStatus>): CompanionLiveStatus {
  return {
    deviceName: "Pixel 8",
    androidVersion: "17",
    connected: true,
    latencyMs: 42,
    batteryPercent: 35,
    charging: true,
    fastCharging: true,
    powerSave: false,
    batteryEstimate: "~1 ч 3 м до 100%",
    batteryTempC: 38,
    wifiEnabled: true,
    wifiSsid: "Home",
    wifiBand: "5 GHz",
    wifiSpeedMbps: 866,
    wifiBars: 4,
    cellularCarrier: "Beeline",
    cellularType: "LTE",
    cellularBars: 3,
    bluetoothEnabled: true,
    bluetoothDevice: null,
    bluetoothBattery: null,
    ringer: "sound",
    dnd: false,
    screenOn: false,
    finding: false,
    ...overrides,
  };
}

function makeMedia(count: number, prefix = "img"): CompanionMediaItem[] {
  return Array.from({ length: count }, (_, idx) => ({
    id: `${prefix}_${idx + 1}`,
    kind: "photo",
    filename: `IMG_${idx + 1}.jpg`,
    takenAtMs: 1_700_000_000_000 - idx * 1000,
    width: 1920,
    height: 1080,
    sizeBytes: 123_456,
    durationSec: null,
  }));
}

function makePhoneStatus(): PhoneStatus {
  return {
    scrcpyFound: false,
    scrcpyPath: null,
    adbFound: false,
    adbPath: null,
    installing: false,
    running: false,
    runningSerial: null,
    lastError: null,
    devices: [],
    qr: null,
  };
}

describe("phone-sidebar-cache", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockDesktop.mockReturnValue(true);
    resetPhoneSidebarCacheForTests();
    mockApi.phoneStatus.mockResolvedValue(makePhoneStatus());
  });

  it("caches status, media, and thumbnails across refreshes within TTL", async () => {
    const items = makeMedia(24);
    mockApi.phoneCompanionInfo.mockResolvedValue(makeInfo());
    mockApi.phoneCompanionStatus.mockResolvedValue(makeLive());
    mockApi.phoneCompanionMedia.mockResolvedValue(items);
    mockApi.phoneCompanionThumb.mockImplementation(async (id: string) => `data:image/jpeg;base64,${id}`);

    const snap1 = await refreshPhoneSidebarCache({ now: 1_000 });
    expect(snap1.live?.batteryPercent).toBe(35);
    expect(snap1.media).toHaveLength(24);
    expect(SIDEBAR_MEDIA_DISPLAY_LIMIT).toBeGreaterThan(9);
    expect(mockApi.phoneCompanionMedia).toHaveBeenCalledWith(SIDEBAR_MEDIA_FETCH_LIMIT);
    expect(mockApi.phoneCompanionStatus).toHaveBeenCalledTimes(1);
    expect(mockApi.phoneCompanionMedia).toHaveBeenCalledTimes(1);

    // Reopening within 5s reuses cached status & media without network requests
    const snap2 = await refreshPhoneSidebarCache({ now: 3_000 });
    expect(snap2.media).toHaveLength(24);
    expect(mockApi.phoneCompanionStatus).toHaveBeenCalledTimes(1);
    expect(mockApi.phoneCompanionMedia).toHaveBeenCalledTimes(1);

    // After 6s status refreshes, but media stays cached (< 30s)
    mockApi.phoneCompanionStatus.mockResolvedValue(makeLive({ batteryPercent: 38 }));
    const snap3 = await refreshPhoneSidebarCache({ now: 7_000 });
    expect(snap3.live?.batteryPercent).toBe(38);
    expect(mockApi.phoneCompanionStatus).toHaveBeenCalledTimes(2);
    expect(mockApi.phoneCompanionMedia).toHaveBeenCalledTimes(1);

    // Marking dirty forces media reload on next refresh
    markPhoneMediaDirty();
    await refreshPhoneSidebarCache({ now: 8_000 });
    expect(mockApi.phoneCompanionMedia).toHaveBeenCalledTimes(2);
  });

  it("deduplicates and caches thumbnail loads", async () => {
    mockApi.phoneCompanionThumb.mockResolvedValue("data:image/jpeg;base64,thumb-1");

    const [a, b] = await Promise.all([loadSidebarThumb("img_99"), loadSidebarThumb("img_99")]);
    expect(a).toBe("data:image/jpeg;base64,thumb-1");
    expect(b).toBe("data:image/jpeg;base64,thumb-1");
    expect(mockApi.phoneCompanionThumb).toHaveBeenCalledTimes(1);
    expect(getCachedSidebarThumb("img_99")).toBe("data:image/jpeg;base64,thumb-1");

    const c = await loadSidebarThumb("img_99");
    expect(c).toBe("data:image/jpeg;base64,thumb-1");
    expect(mockApi.phoneCompanionThumb).toHaveBeenCalledTimes(1);

    mockApi.phoneCompanionThumb.mockResolvedValue("data:image/jpeg;base64,large-1");
    const large = await loadSidebarLargeThumb("img_99");
    expect(large).toBe("data:image/jpeg;base64,large-1");
    expect(getCachedSidebarLargeThumb("img_99")).toBe("data:image/jpeg;base64,large-1");
    await loadSidebarLargeThumb("img_99");
    expect(mockApi.phoneCompanionThumb).toHaveBeenCalledTimes(2);
  });

  it("clears cached media and thumbs when unpaired or switching devices", async () => {
    mockApi.phoneCompanionInfo.mockResolvedValue(makeInfo());
    mockApi.phoneCompanionStatus.mockResolvedValue(makeLive());
    mockApi.phoneCompanionMedia.mockResolvedValue(makeMedia(5));
    mockApi.phoneCompanionThumb.mockResolvedValue("data:image/jpeg;base64,abc");

    await refreshPhoneSidebarCache({ now: 1_000 });
    await loadSidebarThumb("img_1");
    expect(getCachedSidebarThumb("img_1")).toBe("data:image/jpeg;base64,abc");

    // Switching to another phone invalidates previous media and thumbs
    mockApi.phoneCompanionInfo.mockResolvedValue(
      makeInfo({ host: "192.168.1.55", deviceName: "Pixel 9" }),
    );
    mockApi.phoneCompanionStatus.mockResolvedValue(makeLive({ deviceName: "Pixel 9" }));
    mockApi.phoneCompanionMedia.mockResolvedValue(makeMedia(3, "p9"));

    const switched = await refreshPhoneSidebarCache({ now: 10_000 });
    expect(switched.media.map((m) => m.id)).toEqual(["p9_1", "p9_2", "p9_3"]);
    expect(getCachedSidebarThumb("img_1")).toBeNull();

    // Unpairing clears everything
    mockApi.phoneCompanionInfo.mockResolvedValue(makeInfo({ paired: false, host: null, deviceName: null }));
    const unpaired = await refreshPhoneSidebarCache({ now: 20_000 });
    expect(unpaired.live).toBeNull();
    expect(unpaired.media).toEqual([]);
    expect(getPhoneSidebarSnapshot().media).toEqual([]);
  });

  it("preserves cached media if media fetch transiently fails", async () => {
    mockApi.phoneCompanionInfo.mockResolvedValue(makeInfo());
    mockApi.phoneCompanionStatus.mockResolvedValue(makeLive());
    mockApi.phoneCompanionMedia.mockResolvedValue(makeMedia(4));
    mockApi.phoneCompanionThumb.mockResolvedValue("data:image/jpeg;base64,ok");

    await refreshPhoneSidebarCache({ now: 1_000 });

    mockApi.phoneCompanionMedia.mockRejectedValue(new Error("timeout"));
    const afterErr = await refreshPhoneSidebarCache({ forceMedia: true, now: 2_000 });
    expect(afterErr.live?.deviceName).toBe("Pixel 8");
    expect(afterErr.media).toHaveLength(4);
  });
});
