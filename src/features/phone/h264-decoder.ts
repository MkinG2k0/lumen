export type VideoPacket = {
  isConfig: boolean;
  isKeyFrame: boolean;
  ptsUs: number;
  width: number;
  height: number;
  payload: Uint8Array;
};

function toHex2(byte: number): string {
  return byte.toString(16).padStart(2, "0");
}

export function concatBytes(a: Uint8Array, b: Uint8Array): Uint8Array {
  const out = new Uint8Array(a.length + b.length);
  out.set(a, 0);
  out.set(b, a.length);
  return out;
}

export function parseSpsCodecString(annexB: Uint8Array): string | null {
  for (let i = 0; i + 4 < annexB.length; i++) {
    let nalOffset = -1;
    if (annexB[i] === 0 && annexB[i + 1] === 0 && annexB[i + 2] === 1) {
      nalOffset = i + 3;
    } else if (
      i + 5 < annexB.length &&
      annexB[i] === 0 &&
      annexB[i + 1] === 0 &&
      annexB[i + 2] === 0 &&
      annexB[i + 3] === 1
    ) {
      nalOffset = i + 4;
    }

    if (nalOffset >= 0 && nalOffset + 3 < annexB.length) {
      const nalType = annexB[nalOffset] & 0x1f;
      if (nalType === 7) {
        const profile = annexB[nalOffset + 1];
        const constraints = annexB[nalOffset + 2];
        const level = annexB[nalOffset + 3];
        return `avc1.${toHex2(profile)}${toHex2(constraints)}${toHex2(level)}`;
      }
      i = nalOffset;
    }
  }
  return null;
}

export function unpackVideoPacket(raw: ArrayBuffer | Uint8Array): VideoPacket {
  const bytes = raw instanceof Uint8Array ? raw : new Uint8Array(raw);
  if (bytes.byteLength < 17) {
    throw new Error(`Invalid video packet length: ${bytes.byteLength}`);
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const flags = view.getUint8(0);
  const lo = view.getUint32(1, true);
  const hi = view.getUint32(5, true);
  const ptsUs = hi * 4294967296 + lo;
  const width = view.getUint32(9, true);
  const height = view.getUint32(13, true);
  const payload = bytes.subarray(17);

  return {
    isConfig: (flags & 1) !== 0,
    isKeyFrame: (flags & 2) !== 0,
    ptsUs,
    width,
    height,
    payload,
  };
}

export class PhoneVideoPlayer {
  private readonly canvas: HTMLCanvasElement;
  private readonly ctx: CanvasRenderingContext2D | null;
  private readonly onResize?: (width: number, height: number) => void;
  private readonly onError?: (message: string) => void;
  private decoder: VideoDecoder | null = null;
  private lastConfig: Uint8Array | null = null;
  private configuredCodec: string | null = null;
  private waitingForKeyFrame = true;
  private closed = false;

  constructor(
    canvas: HTMLCanvasElement,
    opts?: {
      onResize?: (width: number, height: number) => void;
      onError?: (message: string) => void;
    },
  ) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.onResize = opts?.onResize;
    this.onError = opts?.onError;
  }

  private ensureDecoder(): VideoDecoder | null {
    if (this.closed) return null;
    if (typeof VideoDecoder === "undefined") {
      this.onError?.("WebCodecs VideoDecoder не поддерживается в этом WebView");
      return null;
    }
    if (this.decoder && this.decoder.state !== "closed") {
      return this.decoder;
    }

    this.decoder = new VideoDecoder({
      output: (frame) => {
        try {
          if (this.closed) return;
          const w = frame.displayWidth || frame.codedWidth;
          const h = frame.displayHeight || frame.codedHeight;
          if (w > 0 && h > 0 && (this.canvas.width !== w || this.canvas.height !== h)) {
            this.canvas.width = w;
            this.canvas.height = h;
            this.onResize?.(w, h);
          }
          this.ctx?.drawImage(frame, 0, 0);
        } finally {
          frame.close();
        }
      },
      error: (err) => {
        if (!this.closed) {
          this.onError?.(`Ошибка декодирования видео: ${err.message}`);
        }
      },
    });
    return this.decoder;
  }

  pushPacket(raw: ArrayBuffer | Uint8Array): void {
    if (this.closed) return;
    const pkt = unpackVideoPacket(raw);

    if (pkt.isConfig) {
      this.lastConfig = new Uint8Array(pkt.payload);
      const codec = parseSpsCodecString(this.lastConfig) ?? "avc1.42e01f";
      const dec = this.ensureDecoder();
      if (!dec) return;
      if (this.configuredCodec !== codec || dec.state !== "configured") {
        dec.configure({
          codec,
          optimizeForLatency: true,
          hardwareAcceleration: "prefer-hardware",
        });
        this.configuredCodec = codec;
      }
      this.waitingForKeyFrame = true;
      return;
    }

    const dec = this.ensureDecoder();
    if (!dec || dec.state !== "configured") return;

    if (this.waitingForKeyFrame && !pkt.isKeyFrame) {
      return;
    }

    if (!pkt.isKeyFrame && dec.decodeQueueSize > 4) {
      return;
    }

    let data = pkt.payload;
    if (pkt.isKeyFrame && this.lastConfig) {
      data = concatBytes(this.lastConfig, pkt.payload);
      this.waitingForKeyFrame = false;
    } else if (pkt.isKeyFrame) {
      this.waitingForKeyFrame = false;
    }

    dec.decode(
      new EncodedVideoChunk({
        type: pkt.isKeyFrame ? "key" : "delta",
        timestamp: pkt.ptsUs,
        data,
      }),
    );
  }

  close(): void {
    this.closed = true;
    if (this.decoder) {
      try {
        if (this.decoder.state !== "closed") {
          this.decoder.close();
        }
      } catch {
        // Игнорируем ошибку закрытия уже остановленного декодера
      }
      this.decoder = null;
    }
    this.lastConfig = null;
    this.configuredCodec = null;
  }
}
