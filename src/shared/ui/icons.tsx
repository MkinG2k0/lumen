import type { ReactNode } from "react";

import type { FeatureId, Mode } from "@shared/model/types";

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

const SETTINGS_PATHS = (
  <>
    <path d="M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z" />
    <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06A1.65 1.65 0 0 0 9 4.68a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0 .33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z" />
  </>
);

function featurePaths(id: FeatureId): ReactNode {
  switch (id) {
    case "hub":
      return (
        <>
          <rect x="3" y="3" width="7.5" height="9.5" rx="1.5" />
          <rect x="13.5" y="3" width="7.5" height="5.5" rx="1.5" />
          <rect x="13.5" y="11.5" width="7.5" height="9.5" rx="1.5" />
          <rect x="3" y="15.5" width="7.5" height="5.5" rx="1.5" />
        </>
      );
    case "clipboard":
      return (
        <>
          <rect x="8" y="2" width="8" height="4" rx="1" />
          <path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2" />
        </>
      );
    case "load":
      return <path d="M22 12h-4l-3 9L9 3l-3 9H2" />;
    case "sensors":
      return (
        <>
          <path d="M14 14.76V3.5a2 2 0 0 0-4 0v11.26a4.5 4.5 0 1 0 4 0z" />
          <circle cx="12" cy="17.5" r="1.5" fill="currentColor" stroke="none" />
        </>
      );
    case "fans":
      return (
        <>
          <path d="M12 12c-2-2.7-5.5-3.2-7-1s-.5 5 2.5 5c2.2 0 3.7-1.6 4.5-4z" />
          <path d="M12 12c2.7-2 3.2-5.5 1-7s-5-.5-5 2.5c0 2.2 1.6 3.7 4 4.5z" />
          <path d="M12 12c2 2.7 5.5 3.2 7 1s.5-5-2.5-5c-2.2 0-3.7 1.6-4.5 4z" />
          <path d="M12 12c-2.7 2-3.2 5.5-1 7s5 .5 5-2.5c0-2.2-1.6-3.7-4-4.5z" />
        </>
      );
    case "rgb":
      return (
        <>
          <path d="M12 2.5 14.4 8.2 20.5 9.2 15.8 13.2 17.2 19.3 12 16 6.8 19.3 8.2 13.2 3.5 9.2 9.6 8.2Z" />
          <circle cx="12" cy="11.5" r="1.5" fill="currentColor" stroke="none" />
        </>
      );
    case "ambilight":
      return (
        <>
          <rect x="4" y="6" width="16" height="11" rx="2" />
          <path d="M9 20h6" />
          <path d="M12 17v3" />
          <path d="M2 9v5M22 9v5M8 3h8" strokeLinecap="round" />
        </>
      );
    case "hud":
      return (
        <>
          <rect x="2.5" y="4" width="19" height="14" rx="2" />
          <path d="M6 12.5h2.5l1.5-3.5 2 5 1.5-2.5H18" />
          <path d="M8 21h8" />
        </>
      );
    case "audio":
      return (
        <>
          <path d="M4 10v4h4l5 4V6L8 10H4z" />
          <path d="M16 9a5 5 0 0 1 0 6" />
        </>
      );
    case "media":
      return (
        <>
          <circle cx="12" cy="12" r="9.5" />
          <polygon points="10 8.5 16 12 10 15.5 10 8.5" fill="currentColor" stroke="none" />
        </>
      );
    case "devices":
      return (
        <>
          <rect x="2" y="7" width="18" height="10" rx="2" />
          <rect x="20" y="10" width="2" height="4" rx="0.5" />
          <path d="M6 12h8" />
        </>
      );
    case "ups":
      return (
        <>
          <rect x="7" y="7" width="10" height="14" rx="2" />
          <path d="M10 7V4h4v3" />
          <path d="M12 11v4" />
          <path d="M10 13h4" />
        </>
      );
    case "climate":
      return (
        <>
          <path d="M12 2v20" />
          <path d="M2 12h20" />
          <path d="m4.93 4.93 14.14 14.14" />
          <path d="m19.07 4.93-14.14 14.14" />
          <path d="m9 4 3 3 3-3" />
          <path d="m9 20 3-3 3 3" />
          <path d="m4 9 3 3-3 3" />
          <path d="m20 9-3 3 3 3" />
        </>
      );
    case "prayer":
      return (
        <>
          <path d="M14.5 3.5a8.5 8.5 0 1 0 6 14.5 7 7 0 0 1-6-14.5z" />
          <path d="M17.5 6.5v2" />
          <path d="M16.5 7.5h2" />
        </>
      );
    case "weather":
      return (
        <>
          <circle cx="9.5" cy="9" r="3.2" />
          <path d="M9.5 3.5v1.3M4.7 5.2l.9.9M3.5 9h1.3M14.3 5.2l-.9.9" />
          <path d="M8.5 18.5h8.2a3.3 3.3 0 0 0 .4-6.58A4.6 4.6 0 0 0 8.2 11a3.2 3.2 0 0 0 .3 7.5z" />
        </>
      );
    case "phone":
      return (
        <>
          <rect x="6" y="2" width="12" height="20" rx="2.5" />
          <path d="M10.5 18h3" />
        </>
      );
    case "phone_panel":
      return (
        <>
          <rect x="2.5" y="5.5" width="19" height="13" rx="2.5" />
          <rect x="5.5" y="8.5" width="5.5" height="7" rx="1" />
          <path d="M13.5 9h5" />
          <path d="M13.5 12h5" />
          <path d="M13.5 15h3.5" />
        </>
      );
    case "dispatcher":
      return (
        <>
          <circle cx="4" cy="6" r="1.25" fill="currentColor" stroke="none" />
          <circle cx="4" cy="12" r="1.25" fill="currentColor" stroke="none" />
          <circle cx="4" cy="18" r="1.25" fill="currentColor" stroke="none" />
          <path d="M9 6h12" />
          <path d="M9 12h12" />
          <path d="M9 18h12" />
        </>
      );
    case "translate":
      return (
        <>
          <path d="M4 5h7" />
          <path d="M8 5c0 6-3.5 9-7 11" />
          <path d="M5 9c1 2.5 3 4.5 6 6" />
          <path d="M14 19l4-10 4 10" />
          <path d="M15.5 16h5" />
        </>
      );
    case "dictation":
      return (
        <>
          <rect x="9" y="3" width="6" height="10" rx="3" />
          <path d="M6 10.5a6 6 0 0 0 12 0" />
          <path d="M12 16.5V21" />
          <path d="M9 21h6" />
        </>
      );
    case "capture":
      return (
        <>
          <path d="M7 3H4a1 1 0 0 0-1 1v3" />
          <path d="M17 3h3a1 1 0 0 1 1 1v3" />
          <path d="M21 17v3a1 1 0 0 1-1 1h-3" />
          <path d="M3 17v3a1 1 0 0 0 1 1h3" />
        </>
      );
    case "notes":
      return (
        <>
          <path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z" />
          <path d="M14 3v6h6" />
          <path d="M8 13h8" />
          <path d="M8 17h5" />
        </>
      );
    case "obsidian":
      return (
        <>
          <path d="M12 3 19 8v8l-7 5-7-5V8z" />
          <path d="M12 8v13" />
          <path d="m8.5 10.5 3.5 2 3.5-2" />
        </>
      );
    case "timer":
      return (
        <>
          <circle cx="12" cy="13" r="8" />
          <path d="M12 9v4l2.5 1.5" />
          <path d="M9 2h6" />
        </>
      );
    case "units":
      return (
        <>
          <path d="M4 4v16" />
          <path d="M4 8h4" />
          <path d="M4 12h6" />
          <path d="M4 16h4" />
          <path d="M12 6h8" />
          <path d="M16 6v12" />
          <path d="M12 18h8" />
        </>
      );
    case "chat":
      return (
        <path d="M5 6h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H9l-4 3v-3H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z" />
      );
    case "debug":
      return (
        <>
          <path d="M8 2v3" />
          <path d="M16 2v3" />
          <rect x="6" y="5" width="12" height="14" rx="3" />
          <path d="M9 10h.01" />
          <path d="M15 10h.01" />
          <path d="M9 14h6" />
          <path d="M4 9H2" />
          <path d="M22 9h-2" />
          <path d="M4 15H2" />
          <path d="M22 15h-2" />
        </>
      );
    case "taskbar":
      return (
        <>
          <rect x="3" y="3.5" width="18" height="13" rx="1.5" />
          <path d="M3 20h18" />
        </>
      );
    case "panel":
      return (
        <>
          <rect x="3" y="5" width="18" height="12" rx="2" />
          <path d="M8 21h8" />
          <path d="M12 17v4" />
        </>
      );
    case "zones":
      return (
        <>
          <rect x="3" y="4" width="18" height="16" rx="2" />
          <path d="M8.5 4v16" />
          <path d="M15.5 4v16" />
        </>
      );
  }
}

function modePaths(mode: Mode): ReactNode {
  switch (mode) {
    case "hub":
    case "clipboard":
    case "audio":
    case "media":
    case "load":
    case "sensors":
    case "fans":
    case "rgb":
    case "ambilight":
    case "hud":
    case "devices":
    case "ups":
    case "climate":
    case "prayer":
    case "weather":
    case "phone":
    case "phone_panel":
    case "dispatcher":
    case "translate":
    case "dictation":
    case "capture":
    case "notes":
    case "obsidian":
    case "chat":
    case "debug":
    case "taskbar":
    case "panel":
    case "zones":
      return featurePaths(mode);
    case "tools":
      return (
        <>
          <rect x="3.5" y="3.5" width="7" height="7" rx="1.5" />
          <rect x="13.5" y="3.5" width="7" height="7" rx="1.5" />
          <rect x="3.5" y="13.5" width="7" height="7" rx="1.5" />
          <rect x="13.5" y="13.5" width="7" height="7" rx="1.5" />
        </>
      );
    case "home":
      return (
        <>
          <path d="M3 11.5 12 4l9 7.5" />
          <path d="M6 10.5V20h12v-9.5" />
        </>
      );
    case "store":
      return STORE_PATHS;
    case "settings":
    default:
      return SETTINGS_PATHS;
  }
}

const STORE_PATHS = (
  <>
    <rect x="3.5" y="3.5" width="7" height="7" rx="1.5" />
    <rect x="13.5" y="3.5" width="7" height="7" rx="1.5" />
    <rect x="3.5" y="13.5" width="7" height="7" rx="1.5" />
    <path d="M17 13.5v7" />
    <path d="M13.5 17h7" />
  </>
);

export function FeatureIcon({ id }: { id: FeatureId }) {
  return <Glyph>{featurePaths(id)}</Glyph>;
}

export function ModeIcon({ mode }: { mode: Mode }) {
  return <Glyph>{modePaths(mode)}</Glyph>;
}

export function PinIcon({ filled }: { filled: boolean }) {
  return (
    <Glyph>
      <path d="M9 4h6l-1 7 3 3v2H7v-2l3-3z" fill={filled ? "currentColor" : "none"} />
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

export function SaveIcon() {
  return (
    <Glyph>
      <path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z" />
      <path d="M17 21v-8H7v8" />
      <path d="M7 3v5h8" />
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

export function SettingsIcon() {
  return <Glyph>{SETTINGS_PATHS}</Glyph>;
}

export function StoreIcon() {
  return <Glyph>{STORE_PATHS}</Glyph>;
}

export function HideIcon() {
  return (
    <Glyph>
      <path d="M6 6l12 12" />
      <path d="M18 6 6 18" />
    </Glyph>
  );
}

export function ReloadIcon() {
  return (
    <Glyph>
      <path d="M21 12a9 9 0 0 1-15.4 6.4" />
      <path d="M3 12a9 9 0 0 1 15.4-6.4" />
      <path d="M18 2.5V8h-5.5" />
      <path d="M6 21.5V16h5.5" />
    </Glyph>
  );
}

export function NoteIcon() {
  return (
    <Glyph>
      <path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z" />
      <path d="M14 3v6h6" />
      <path d="M8 13h8" />
      <path d="M8 17h5" />
    </Glyph>
  );
}

export function ObsidianIcon() {
  return (
    <Glyph>
      <path d="M12 3 19 8v8l-7 5-7-5V8z" />
      <path d="M12 8v13" />
      <path d="m8.5 10.5 3.5 2 3.5-2" />
    </Glyph>
  );
}

export function AppendNoteIcon() {
  return (
    <Glyph>
      <path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z" />
      <path d="M14 3v6h6" />
      <path d="M12 12v6" />
      <path d="M9 15h6" />
    </Glyph>
  );
}

export function CheckIcon() {
  return (
    <Glyph>
      <path d="M20 6 9 17l-5-5" />
    </Glyph>
  );
}

export function EditIcon() {
  return (
    <Glyph>
      <path d="M12 20h9" />
      <path d="M16.5 3.5a2.12 2.12 0 1 1 3 3L7 19l-4 1 1-4Z" />
    </Glyph>
  );
}

export function GripIcon() {
  return (
    <Glyph>
      <circle cx="9" cy="6" r="1.1" fill="currentColor" stroke="none" />
      <circle cx="15" cy="6" r="1.1" fill="currentColor" stroke="none" />
      <circle cx="9" cy="12" r="1.1" fill="currentColor" stroke="none" />
      <circle cx="15" cy="12" r="1.1" fill="currentColor" stroke="none" />
      <circle cx="9" cy="18" r="1.1" fill="currentColor" stroke="none" />
      <circle cx="15" cy="18" r="1.1" fill="currentColor" stroke="none" />
    </Glyph>
  );
}

export function EyeIcon() {
  return (
    <Glyph>
      <path d="M2 12s3.5-6 10-6 10 6 10 6-3.5 6-10 6-10-6-10-6z" />
      <circle cx="12" cy="12" r="3" />
    </Glyph>
  );
}

export function EyeOffIcon() {
  return (
    <Glyph>
      <path d="M9.88 9.88a3 3 0 1 0 4.24 4.24" />
      <path d="M10.73 5.08A10.43 10.43 0 0 1 12 5c6.5 0 10 7 10 7a13.16 13.16 0 0 1-1.67 2.68" />
      <path d="M6.61 6.61A13.53 13.53 0 0 0 2 12s3.5 7 10 7a9.74 9.74 0 0 0 5.39-1.61" />
      <path d="M2 2l20 20" />
    </Glyph>
  );
}

export function OpenIcon() {
  return (
    <Glyph>
      <path d="M14 4h6v6" />
      <path d="M10 14 20 4" />
      <path d="M18 13v5a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h5" />
    </Glyph>
  );
}
