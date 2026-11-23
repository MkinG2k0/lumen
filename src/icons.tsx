import type { ReactNode } from "react";

import type { Mode } from "./types";

function Glyph({ children }: { children: ReactNode }) {
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.75"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

export function ModeIcon({ mode }: { mode: Mode }) {
  if (mode === "clipboard") {
    return (
      <Glyph>
        <rect x="8" y="2" width="8" height="4" rx="1" />
        <path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2" />
      </Glyph>
    );
  }
  if (mode === "load") {
    return (
      <Glyph>
        <path d="M22 12h-4l-3 9L9 3l-3 9H2" />
      </Glyph>
    );
  }
  if (mode === "devices") {
    return (
      <Glyph>
        <rect x="6" y="7" width="12" height="12" rx="2" />
        <path d="M10 7V5a2 2 0 0 1 4 0v2" />
        <path d="M10 12h4" />
      </Glyph>
    );
  }
  if (mode === "dispatcher") {
    return (
      <Glyph>
        <rect x="4" y="4" width="16" height="16" rx="2" />
        <path d="M8 9h8" />
        <path d="M8 12h8" />
        <path d="M8 15h5" />
      </Glyph>
    );
  }
  if (mode === "translate") {
    return (
      <Glyph>
        <path d="M4 5h7" />
        <path d="M8 5c0 6-3.5 9-7 11" />
        <path d="M5 9c1 2.5 3 4.5 6 6" />
        <path d="M14 19l4-10 4 10" />
        <path d="M15.5 16h5" />
      </Glyph>
    );
  }
  if (mode === "capture") {
    return (
      <Glyph>
        <path d="M7 3H4a1 1 0 0 0-1 1v3" />
        <path d="M17 3h3a1 1 0 0 1 1 1v3" />
        <path d="M21 17v3a1 1 0 0 1-1 1h-3" />
        <path d="M3 17v3a1 1 0 0 0 1 1h3" />
      </Glyph>
    );
  }
  if (mode === "notes") {
    return (
      <Glyph>
        <path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z" />
        <path d="M14 3v6h6" />
        <path d="M8 13h8" />
        <path d="M8 17h5" />
      </Glyph>
    );
  }
  if (mode === "tools") {
    return (
      <Glyph>
        <path d="M4 21v-7" />
        <path d="M4 10V3" />
        <path d="M12 21v-9" />
        <path d="M12 8V3" />
        <path d="M20 21v-5" />
        <path d="M20 12V3" />
        <path d="M2 14h4" />
        <path d="M10 8h4" />
        <path d="M18 16h4" />
      </Glyph>
    );
  }
  if (mode === "chat") {
    return (
      <Glyph>
        <path d="M5 6h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H9l-4 3v-3H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z" />
      </Glyph>
    );
  }
  if (mode === "cursor") {
    return (
      <Glyph>
        <path d="M4 4l7.5 16 2.2-6.3L20 11.5z" />
      </Glyph>
    );
  }
  if (mode === "panel") {
    return (
      <Glyph>
        <rect x="3" y="5" width="18" height="12" rx="2" />
        <path d="M8 21h8" />
        <path d="M12 17v4" />
      </Glyph>
    );
  }
  return (
    <Glyph>
      <circle cx="12" cy="12" r="3" />
      <path d="M12 3v2" />
      <path d="M12 19v2" />
      <path d="M3 12h2" />
      <path d="M19 12h2" />
      <path d="M5.6 5.6l1.4 1.4" />
      <path d="M17 17l1.4 1.4" />
      <path d="M18.4 5.6 17 7" />
      <path d="M7 17l-1.4 1.4" />
    </Glyph>
  );
}

export function PinIcon({ filled }: { filled: boolean }) {
  return (
    <Glyph>
      <path
        d="M9 4h6l-1 7 3 3v2H7v-2l3-3z"
        fill={filled ? "currentColor" : "none"}
      />
      <path d="M12 16v5" />
    </Glyph>
  );
}

export function TrashIcon() {
  return (
    <Glyph>
      <path d="M4 7h16" />
      <path d="M9 7V4h6v3" />
      <path d="M7 7l1 13h8l1-13" />
    </Glyph>
  );
}

export function ExpandIcon({ open }: { open: boolean }) {
  return (
    <Glyph>
      {open ? <path d="m6 14 6-6 6 6" /> : <path d="m6 10 6 6 6-6" />}
    </Glyph>
  );
}

export function HideIcon() {
  return (
    <Glyph>
      <path d="M6 6l12 12" />
      <path d="M18 6 6 18" />
    </Glyph>
  );
}
