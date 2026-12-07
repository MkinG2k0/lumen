import { describe, expect, it } from "vitest";

import { concatBytes, parseSpsCodecString, unpackVideoPacket } from "./h264-decoder";

describe("H.264 decoder helpers", () => {
  it("parses SPS codec string from 4-byte and 3-byte Annex-B start codes", () => {
    const highProfile = new Uint8Array([0x00, 0x00, 0x00, 0x01, 0x67, 0x64, 0x00, 0x2a, 0xac]);
    expect(parseSpsCodecString(highProfile)).toBe("avc1.64002a");

    const baseline3Byte = new Uint8Array([0x00, 0x00, 0x01, 0x67, 0x42, 0xe0, 0x1f]);
    expect(parseSpsCodecString(baseline3Byte)).toBe("avc1.42e01f");

    const ppsOnly = new Uint8Array([0x00, 0x00, 0x00, 0x01, 0x68, 0xee, 0x3c, 0x80]);
    expect(parseSpsCodecString(ppsOnly)).toBeNull();
  });

  it("unpacks 17-byte video packet header and payload slice", () => {
    const buf = new ArrayBuffer(17 + 4);
    const view = new DataView(buf);
    view.setUint8(0, 3); // config + keyframe
    view.setUint32(1, 500_000, true);
    view.setUint32(5, 0, true);
    view.setUint32(9, 1080, true);
    view.setUint32(13, 2400, true);
    const bytes = new Uint8Array(buf);
    bytes.set([0x00, 0x00, 0x01, 0x65], 17);

    const pkt = unpackVideoPacket(buf);
    expect(pkt.isConfig).toBe(true);
    expect(pkt.isKeyFrame).toBe(true);
    expect(pkt.ptsUs).toBe(500_000);
    expect(pkt.width).toBe(1080);
    expect(pkt.height).toBe(2400);
    expect(Array.from(pkt.payload)).toEqual([0x00, 0x00, 0x01, 0x65]);
  });

  it("concatenates config and keyframe byte buffers", () => {
    const out = concatBytes(new Uint8Array([1, 2]), new Uint8Array([3, 4, 5]));
    expect(Array.from(out)).toEqual([1, 2, 3, 4, 5]);
  });
});
