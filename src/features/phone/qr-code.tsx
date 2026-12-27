import { useMemo } from "react";
import QRCode from "qrcode";

export function formatPairCode(raw: string | null | undefined): string {
  const digits = (raw ?? "").replace(/\D/g, "");
  if (digits.length === 6) {
    return `${digits.slice(0, 3)} ${digits.slice(3, 6)}`;
  }
  return digits;
}

export function buildQrSvgPath(value: string): { size: number; path: string } | null {
  const trimmed = value.trim();
  if (!trimmed) return null;
  try {
    const qr = QRCode.create(trimmed, { errorCorrectionLevel: "M" });
    const size = qr.modules.size;
    const data = qr.modules.data;
    const segments: string[] = [];
    for (let y = 0; y < size; y++) {
      let x = 0;
      while (x < size) {
        if (!data[y * size + x]) {
          x++;
          continue;
        }
        const start = x;
        while (x < size && data[y * size + x]) {
          x++;
        }
        segments.push(`M${start},${y}h${x - start}v1h-${x - start}z`);
      }
    }
    return { size, path: segments.join("") };
  } catch {
    return null;
  }
}

export function QrCodeSvg({
  value,
  size = 132,
  label = "QR-код подключения телефона",
}: {
  value: string;
  size?: number;
  label?: string;
}) {
  const matrix = useMemo(() => buildQrSvgPath(value), [value]);

  if (!matrix) {
    return (
      <div
        className="flex shrink-0 items-center justify-center rounded-xl border border-line bg-panel text-[10.5px] text-faint"
        style={{ width: size, height: size }}
      >
        Нет QR
      </div>
    );
  }

  const quiet = 2;
  const total = matrix.size + quiet * 2;

  return (
    <div
      className="inline-flex shrink-0 items-center justify-center rounded-xl bg-white p-1.5 shadow-[0_2px_10px_rgba(0,0,0,0.22)]"
      style={{ width: size, height: size }}
    >
      <svg
        width="100%"
        height="100%"
        viewBox={`0 0 ${total} ${total}`}
        role="img"
        aria-label={label}
        shapeRendering="crispEdges"
      >
        <rect width={total} height={total} fill="#ffffff" />
        <g transform={`translate(${quiet},${quiet})`}>
          <path d={matrix.path} fill="#0b0c10" />
        </g>
      </svg>
    </div>
  );
}
