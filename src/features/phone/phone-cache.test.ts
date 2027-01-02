import { beforeEach, describe, expect, it, vi } from "vitest";
import type {
  CompanionInfo,
  CompanionLiveStatus,
  CompanionMediaItem,
  PcReceivedFile,
} from "@shared/model/types";

const mockApi = vi.hoisted(() => ({
  phoneCompanionInfo: vi.fn(),
  phoneCompanionStatus: vi.fn(),
  phoneCompanionMedia: vi.fn(),
  phoneCompanionPcFiles: vi.fn(),
  phoneCompanionThumb: vi.fn(),
}));

const mockDesktop = vi.hoisted(() => vi.fn(() => true));

vi.mock("@shared/api", () => ({
  api: mockApi,
  desktop: mockDesktop,
}));

import {
  getCachedPhoneLargeThumb,
  getCachedPhoneThumb,
  getPhoneSnapshot,
  loadPhoneLargeThumb,
  loadPhoneThumb,
  markPhoneViewMediaDirty,
  refreshPhoneCache,
  refreshPhonePcFiles,
  resetPhoneCacheForTests,
  setPhoneViewFilter,
  setPhoneViewPage,
} from "./phone-cache";

function makeInfo(overrides?: Partial<CompanionInfo>): CompanionInfo {
  return {
    paired: true,
    host: "192.168.1.40",
    port: 18765,
    deviceName: "Pixel 8",
    activeDeviceId: "dev-1",
    devices: [
      {
        id: "dev-1",
        host: "192.168.1.40",
        port: 18765,
        deviceName: "Pixel 8",
        role: "phone",
        active: true,
        online: true,
      },
    ],
    discovered: [],
    apkPath: null,
    downloadDir: "C:\\Users\\User\\Downloads\\Lumen",
    customDownloadDir: false,
    pairCode: "482917",
    pairPort: 18767,
    pcHosts: ["192.168.1.10"],
    pcName: "Lumen PC",
    qrPayload: "lumen://pair?v=1&h=192.168.1.10&p=18767&c=482917&n=Lumen%20PC",
    ...overrides,
  };
}

function makeLive(overrides?: Partial<CompanionLiveStatus>): CompanionLiveStatus {
  return {
    deviceName: "Pixel 8",
    androidVersion: "17",
    connected: true,
    latencyMs: 32,
    batteryPercent: 72,
    charging: false,
    fastCharging: false,
    powerSave: false,
    batteryEstimate: "~6 ч",
    batteryTempC: 31,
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
    screenOn: true,
    finding: false,
    ...overrides,
  };
}

function makeMedia(count: number): CompanionMediaItem[] {
  return Array.from({ length: count }, (_, idx) => ({
    id: `img_${idx + 1}`,
    kind: "photo",
    filename: `IMG_${idx + 1}.jpg`,
    takenAtMs: 1_700_000_000_000 - idx * 1000,
    width: 1920,
    height: 1080,
    sizeBytes: 123_456,
    durationSec: null,
  }));
}

function makePcFiles(count: number): PcReceivedFile[] {
  return Array.from({ length: count }, (_, idx) => ({
    name: `file_${idx + 1}.png`,
    path: `C:\\Downloads\\file_${idx + 1}.png`,
    sizeBytes: 1024 * (idx + 1),
    modifiedMs: 1_700_000_000_000 - idx * 1000,
    kind: "image",
  }));
}

describe("phone-cache", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockDesktop.mockReturnValue(true);
    resetPhoneCacheForTests();
  });

  it("caches info, status, media, and pcFiles within TTL without redundant calls", async () => {
    mockApi.phoneCompanionInfo.mockResolvedValue(makeInfo());
    mockApi.phoneCompanionStatus.mockResolvedValue(makeLive());
    mockApi.phoneCompanionMedia.mockResolvedValue(makeMedia(12));
    mockApi.phoneCompanionPcFiles.mockResolvedValue(makePcFiles(4));

    const snap1 = await refreshPhoneCache({ now: 1_000 });
    expect(snap1.compInfo?.deviceName).toBe("Pixel 8");
    expect(snap1.live?.batteryPercent).toBe(72);
    expect(snap1.media).toHaveLength(12);
    expect(snap1.pcFiles).toHaveLength(4);
    expect(mockApi.phoneCompanionInfo).toHaveBeenCalledTimes(1);
    expect(mockApi.phoneCompanionStatus).toHaveBeenCalledTimes(1);
    expect(mockApi.phoneCompanionMedia).toHaveBeenCalledWith(0);
    expect(mockApi.phoneCompanionPcFiles).toHaveBeenCalledTimes(1);

    // Reopening the phone screen within 4s reuses all cached data with zero network calls
    const snap2 = await refreshPhoneCache({ now: 4_000 });
    expect(snap2.media).toHaveLength(12);
    expect(snap2.pcFiles).toHaveLength(4);
    expect(mockApi.phoneCompanionInfo).toHaveBeenCalledTimes(1);
    expect(mockApi.phoneCompanionStatus).toHaveBeenCalledTimes(1);
    expect(mockApi.phoneCompanionMedia).toHaveBeenCalledTimes(1);
    expect(mockApi.phoneCompanionPcFiles).toHaveBeenCalledTimes(1);

    // After 6s status refreshes, but info/media/pcFiles stay cached
    mockApi.phoneCompanionStatus.mockResolvedValue(makeLive({ batteryPercent: 71 }));
    const snap3 = await refreshPhoneCache({ now: 7_000 });
    expect(snap3.live?.batteryPercent).toBe(71);
    expect(mockApi.phoneCompanionStatus).toHaveBeenCalledTimes(2);
    expect(mockApi.phoneCompanionInfo).toHaveBeenCalledTimes(1);
    expect(mockApi.phoneCompanionMedia).toHaveBeenCalledTimes(1);

    // Marking media dirty triggers media reload on next refresh
    markPhoneViewMediaDirty();
    await refreshPhoneCache({ now: 8_000 });
    expect(mockApi.phoneCompanionMedia).toHaveBeenCalledTimes(2);
  });

  it("keeps paired device info and pcFiles when phone is offline", async () => {
    mockApi.phoneCompanionInfo.mockResolvedValue(makeInfo());
    mockApi.phoneCompanionStatus.mockRejectedValue(new Error("offline"));
    mockApi.phoneCompanionPcFiles.mockResolvedValue(makePcFiles(2));

    const snap = await refreshPhoneCache({ now: 1_000 });
    expect(snap.compInfo?.paired).toBe(true);
    expect(snap.compInfo?.deviceName).toBe("Pixel 8");
    expect(snap.live).toBeNull();
    expect(snap.pcFiles).toHaveLength(2);
    expect(snap.error).toBe("offline");
  });

  it("deduplicates and caches 360px and 720px thumbnails", async () => {
    mockApi.phoneCompanionThumb.mockResolvedValue("data:image/jpeg;base64,thumb-360");

    const [a, b] = await Promise.all([loadPhoneThumb("img_1"), loadPhoneThumb("img_1")]);
    expect(a).toBe("data:image/jpeg;base64,thumb-360");
    expect(b).toBe("data:image/jpeg;base64,thumb-360");
    expect(mockApi.phoneCompanionThumb).toHaveBeenCalledTimes(1);
    expect(mockApi.phoneCompanionThumb).toHaveBeenCalledWith("img_1", 360);
    expect(getCachedPhoneThumb("img_1")).toBe("data:image/jpeg;base64,thumb-360");

    mockApi.phoneCompanionThumb.mockResolvedValue("data:image/jpeg;base64,thumb-720");
    const large = await loadPhoneLargeThumb("img_1");
    expect(large).toBe("data:image/jpeg;base64,thumb-720");
    expect(mockApi.phoneCompanionThumb).toHaveBeenCalledWith("img_1", 720);
    expect(getCachedPhoneLargeThumb("img_1")).toBe("data:image/jpeg;base64,thumb-720");
  });

  it("preserves filter/page state and forces pcFiles refresh when requested", async () => {
    mockApi.phoneCompanionPcFiles.mockResolvedValue(makePcFiles(3));
    await refreshPhonePcFiles(true, 1_000);
    expect(getPhoneSnapshot().pcFiles).toHaveLength(3);

    setPhoneViewFilter("video");
    setPhoneViewPage(3);
    expect(getPhoneSnapshot().mediaFilter).toBe("video");
    expect(getPhoneSnapshot().mediaPage).toBe(3);

    // Within TTL, non-forced refresh skips API
    await refreshPhonePcFiles(false, 5_000);
    expect(mockApi.phoneCompanionPcFiles).toHaveBeenCalledTimes(1);

    // Forced refresh hits API
    mockApi.phoneCompanionPcFiles.mockResolvedValue(makePcFiles(4));
    await refreshPhonePcFiles(true, 5_000);
    expect(mockApi.phoneCompanionPcFiles).toHaveBeenCalledTimes(2);
    expect(getPhoneSnapshot().pcFiles).toHaveLength(4);
  });
});
