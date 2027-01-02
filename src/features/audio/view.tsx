import { useState } from "react";

import { HideIcon, ReloadButton } from "@shared/ui";
import { formatHotkey } from "@shared/lib/hotkeys";
import type { AudioApp, AudioDevice, AudioForm } from "@shared/model/types";

type Props = {
  popup?: boolean;
  hotkey: string;
  micHotkey?: string;
  devices: AudioDevice[];
  sessions: AudioApp[];
  master: number;
  masterMuted: boolean;
  inputDevices: AudioDevice[];
  micLevel: number;
  micMuted: boolean;
  error: string;
  onDevice: (id: string) => void;
  onInputDevice: (id: string) => void;
  onLevel: (id: string, level: number) => void;
  onMuted: (id: string, muted: boolean) => void;
  onHide?: () => void;
};

export function AudioView({
  popup = false,
  hotkey,
  micHotkey = "",
  devices,
  sessions,
  master,
  masterMuted,
  inputDevices,
  micLevel,
  micMuted,
  error,
  onDevice,
  onInputDevice,
  onLevel,
  onMuted,
  onHide,
}: Props) {
  const [micListCollapsed, setMicListCollapsed] = useState(false);
  const selected = devices.find((device) => device.selected);
  const selectedMic = inputDevices.find((device) => device.selected);
  const hasMultipleMics = inputDevices.length > 1;
  const showMicList = hasMultipleMics && (!popup || !micListCollapsed);
  const rows: AudioApp[] = [
    {
      id: "master",
      name: selected?.name ?? "Выход",
      icon: "",
      volume: master,
      muted: masterMuted,
    },
    ...sessions,
  ];

  return (
    <div className={popup ? "flex h-full min-h-0 flex-col overflow-hidden rounded-xl bg-panel" : "flex flex-col gap-3"}>
      {popup ? (
        <header className="flex items-center gap-2 px-3 pt-2.5 pb-1">
          <span className="text-[13px] font-medium tracking-tight text-ink" data-tauri-drag-region>
            Аудиовыход
          </span>
          <HotkeyKeys value={hotkey} />
          <ReloadButton className="ml-auto" />
          {onHide ? (
            <button
              type="button"
              className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink"
              title="Скрыть"
              aria-label="Скрыть"
              onClick={onHide}
            >
              <HideIcon />
            </button>
          ) : null}
        </header>
      ) : null}

      <section className={popup ? "px-2.5 pt-1" : ""}>
        <h2 className="px-1 pb-1.5 text-[11px] text-faint">Устройство вывода</h2>
        {devices.length === 0 ? (
          <p className="px-1 py-2 text-[13px] text-muted">Нет активных выходов.</p>
        ) : (
          <ul className="flex flex-col gap-0.5">
            {devices.map((device) => (
              <li key={device.id}>
                <button
                  type="button"
                  className="flex w-full items-center gap-2.5 rounded-lg border-0 bg-transparent px-2 py-1.5 text-left text-ink hover:bg-[var(--color-hover)] aria-selected:bg-[var(--color-hover-strong)]"
                  aria-selected={device.selected}
                  onClick={() => {
                    if (!device.selected) onDevice(device.id);
                  }}
                >
                  <FormGlyph form={device.form} />
                  <span className="min-w-0 flex-1 truncate text-[13px]">{device.name}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className={popup ? "mt-1 min-h-0 flex-1 overflow-auto px-2.5 pb-1" : ""}>
        <h2 className="px-1 pb-1.5 text-[11px] text-faint">Микшер громкости</h2>
        <ul className="flex flex-col gap-1.5">
          {rows.map((row) => (
            <li key={row.id} className="flex items-center gap-2.5 px-1">
              <button
                type="button"
                className={`inline-flex size-7 shrink-0 items-center justify-center rounded-md border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink ${row.muted ? "opacity-40" : ""}`}
                title={row.muted ? `Включить ${row.name}` : `Выключить ${row.name}`}
                aria-label={row.muted ? `Включить ${row.name}` : `Выключить ${row.name}`}
                aria-pressed={row.muted}
                onClick={() => onMuted(row.id, !row.muted)}
              >
                {row.id === "master" ? (
                  <FormGlyph form={selected?.form ?? "speakers"} />
                ) : (
                  <AppMark icon={row.icon} name={row.name} />
                )}
              </button>
              <input
                type="range"
                min={0}
                max={100}
                value={row.volume}
                aria-label={`Громкость ${row.name}`}
                className="w-full"
                style={{ "--fill": `${row.volume}%` }}
                onChange={(event) => onLevel(row.id, Number(event.target.value))}
              />
            </li>
          ))}
        </ul>
        {sessions.length === 0 ? (
          <p className="px-1 pt-2 text-[12px] text-muted">Приложения со звуком появятся здесь.</p>
        ) : null}
      </section>

      <section className={popup ? "border-t border-line px-2.5 pt-2 pb-2" : "border-t border-line pt-3"}>
        <div className="flex items-center justify-between gap-2 px-1 pb-1.5">
          <div className="flex min-w-0 items-center gap-1.5">
            <h2 className="text-[11px] text-faint">Микрофон (ввод)</h2>
            {micHotkey ? <HotkeyKeys value={micHotkey} /> : null}
          </div>
          {inputDevices.length > 0 ? (
            <div className="flex items-center gap-1.5">
              {popup && hasMultipleMics ? (
                <button
                  type="button"
                  className="rounded border-0 bg-transparent px-1.5 py-0.5 text-[11px] text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                  onClick={() => setMicListCollapsed((collapsed) => !collapsed)}
                >
                  {micListCollapsed ? "Выбрать" : "Скрыть"}
                </button>
              ) : null}
              <button
                type="button"
                aria-pressed={micMuted}
                className={`rounded-md border px-2 py-0.5 text-[11px] transition-colors ${
                  micMuted
                    ? "border-[color-mix(in_srgb,var(--color-warn)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-warn)_14%,transparent)] text-warn"
                    : "border-line bg-surface text-ink hover:bg-[var(--color-hover)]"
                }`}
                onClick={() => onMuted("mic", !micMuted)}
              >
                {micMuted ? "Выкл" : "Вкл"}
              </button>
            </div>
          ) : null}
        </div>

        {inputDevices.length === 0 ? (
          <p className="px-1 py-1 text-[12px] text-muted">Активных микрофонов нет.</p>
        ) : (
          <div className="flex flex-col gap-1.5">
            <div className="flex items-center gap-2.5 px-1">
              <button
                type="button"
                className={`inline-flex size-7 shrink-0 items-center justify-center rounded-md border-0 bg-transparent p-0 hover:bg-[var(--color-hover)] ${
                  micMuted ? "text-warn opacity-85" : "text-muted hover:text-ink"
                }`}
                title={micMuted ? "Включить микрофон" : "Выключить микрофон"}
                aria-label={micMuted ? "Включить микрофон" : "Выключить микрофон"}
                aria-pressed={micMuted}
                onClick={() => onMuted("mic", !micMuted)}
              >
                <MicGlyph muted={micMuted} />
              </button>
              <input
                type="range"
                min={0}
                max={100}
                value={micLevel}
                aria-label={`Громкость ${selectedMic?.name ?? "микрофона"}`}
                className="w-full"
                style={{ "--fill": `${micMuted ? 0 : micLevel}%` }}
                onChange={(event) => onLevel("mic", Number(event.target.value))}
              />
              <span className="w-8 shrink-0 text-right font-mono text-[11px] tabular-nums text-muted">
                {micLevel}%
              </span>
            </div>

            {!showMicList && selectedMic ? (
              popup && hasMultipleMics ? (
                <button
                  type="button"
                  className="flex w-full items-center justify-between gap-2 rounded-md border-0 bg-transparent px-1.5 py-1 text-left text-[11.5px] text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                  title={selectedMic.name}
                  onClick={() => setMicListCollapsed(false)}
                >
                  <span className="min-w-0 flex-1 truncate">{selectedMic.name}</span>
                  <span className="shrink-0 text-[10px]" aria-hidden="true">▾</span>
                </button>
              ) : (
                <p className="truncate px-1 text-[11px] text-muted" title={selectedMic.name}>
                  {selectedMic.name}
                </p>
              )
            ) : null}

            {showMicList ? (
              <ul className={popup ? "flex max-h-[126px] flex-col gap-0.5 overflow-auto" : "flex flex-col gap-0.5"}>
                {inputDevices.map((device) => (
                  <li key={device.id}>
                    <button
                      type="button"
                      className="flex w-full items-center gap-2.5 rounded-lg border-0 bg-transparent px-2 py-1.5 text-left text-ink hover:bg-[var(--color-hover)] aria-selected:bg-[var(--color-hover-strong)]"
                      aria-selected={device.selected}
                      onClick={() => {
                        if (!device.selected) onInputDevice(device.id);
                      }}
                    >
                      <MicGlyph muted={device.selected && micMuted} />
                      <span className="min-w-0 flex-1 truncate text-[13px]">{device.name}</span>
                    </button>
                  </li>
                ))}
              </ul>
            ) : null}
          </div>
        )}
      </section>

      {error ? <p className="px-3 pb-2 text-[12px] text-muted">{error}</p> : null}
    </div>
  );
}

function HotkeyKeys({ value }: { value: string }) {
  const label = formatHotkey(value);
  if (!label) return null;
  return (
    <span className="flex items-center gap-1">
      {label.split("+").map((part) => (
        <span
          key={part}
          className="inline-flex min-w-4 items-center justify-center rounded border border-line bg-surface px-1 py-px font-mono text-[10px] text-ink"
        >
          {part}
        </span>
      ))}
    </span>
  );
}

function AppMark({ icon, name }: { icon: string; name: string }) {
  if (icon) {
    return <img src={icon} alt="" className="size-5 rounded object-contain" />;
  }
  const letter = name.trim().charAt(0).toUpperCase() || "•";
  return (
    <span className="inline-flex size-5 items-center justify-center rounded bg-[var(--color-hover-strong)] text-[10px] text-ink">
      {letter}
    </span>
  );
}

function FormGlyph({ form }: { form: AudioForm | string }) {
  if (form === "headphones") {
    return (
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" aria-hidden="true">
        <path d="M4 13a8 8 0 0 1 16 0" />
        <rect x="3" y="13" width="4" height="7" rx="1.5" />
        <rect x="17" y="13" width="4" height="7" rx="1.5" />
      </svg>
    );
  }
  if (form === "display") {
    return (
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" aria-hidden="true">
        <rect x="3" y="4" width="18" height="12" rx="1.5" />
        <path d="M8 20h8" />
        <path d="M12 16v4" />
      </svg>
    );
  }
  if (form === "mic") {
    return <MicGlyph muted={false} />;
  }
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" aria-hidden="true">
      <path d="M4 10v4h4l5 4V6L8 10H4z" />
      <path d="M16 9.5a4 4 0 0 1 0 5" />
    </svg>
  );
}

function MicGlyph({ muted }: { muted: boolean }) {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="9" y="3" width="6" height="11" rx="3" />
      <path d="M5 11a7 7 0 0 0 14 0" />
      <path d="M12 18v3" />
      <path d="M8.5 21h7" />
      {muted ? <path d="M4 4l16 16" /> : null}
    </svg>
  );
}
