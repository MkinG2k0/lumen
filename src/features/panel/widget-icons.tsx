import type { PanelWidget } from "@entities/panel";

export function CardIcon({ kind }: { kind: PanelWidget["kind"] }) {
  const props = {
    width: 14,
    height: 14,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.7,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    "aria-hidden": true,
  };
  if (kind === "clock" || kind === "uptime") {
    return (
      <svg {...props}>
        <circle cx="12" cy="12" r="8" />
        <path d="M12 8v4l3 2" />
      </svg>
    );
  }
  if (kind === "cpu" || kind === "cores" || kind === "board") {
    return (
      <svg {...props}>
        <rect x="7" y="7" width="10" height="10" rx="1.5" />
        <path d="M9 3v3M12 3v3M15 3v3M9 18v3M12 18v3M15 18v3M3 9h3M3 12h3M3 15h3M18 9h3M18 12h3M18 15h3" />
      </svg>
    );
  }
  if (kind === "gpu" || kind === "vram") {
    return (
      <svg {...props}>
        <rect x="3" y="6" width="18" height="12" rx="2" />
        <path d="M7 10h4v4H7z" />
      </svg>
    );
  }
  if (kind === "ram" || kind === "disk") {
    return (
      <svg {...props}>
        <rect x="4" y="5" width="16" height="14" rx="2" />
        <path d="M8 9h8M8 13h5" />
      </svg>
    );
  }
  if (kind === "print") {
    return (
      <svg {...props}>
        <path d="M7 8V4h10v4" />
        <rect x="6" y="13" width="12" height="7" rx="1" />
        <path d="M6 11h12a2 2 0 0 1 2 2v3H4v-3a2 2 0 0 1 2-2z" />
      </svg>
    );
  }
  if (kind === "prayer") {
    return (
      <svg {...props}>
        <path d="M16 5a6.5 6.5 0 1 0 4.2 11.5A5.5 5.5 0 1 1 16 5z" />
      </svg>
    );
  }
  if (kind === "weather") {
    return (
      <svg {...props}>
        <circle cx="8" cy="9" r="3" />
        <path d="M8 4v1M8 13v1M4 9H3M13 9h-1M5.2 6.2l.7.7M10.8 11.1l.7.7M10.1 6.2l-.7.7M5.9 11.1l-.7.7M16 16H8a3 3 0 0 1 0-6 4 4 0 0 1 7.5 1.2A2.5 2.5 0 0 1 16 16z" />
      </svg>
    );
  }
  if (kind === "devices") {
    return (
      <svg {...props}>
        <path d="M8 4h8v16H8z" />
        <path d="M11 18h2M4 9h3M17 9h3M4 13h3M17 13h3" />
      </svg>
    );
  }
  if (kind === "top") {
    return (
      <svg {...props}>
        <path d="M4 18V8l4 4 4-8 4 6 4-2v10z" />
      </svg>
    );
  }
  return (
    <svg {...props}>
      <rect x="5" y="4" width="14" height="16" rx="2" />
      <path d="M8 9h8M8 13h8" />
    </svg>
  );
}
