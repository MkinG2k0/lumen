import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import type { AudioSnapshot } from "@shared/model/types";
import { AudioView } from "./view";

const SAMPLE: AudioSnapshot = {
  devices: [
    { id: "headset", name: "Наушники (Wireless Headset)", form: "headphones", selected: true },
    { id: "earbuds", name: "Наушники (Bluetooth Earbuds)", form: "headphones", selected: false },
    { id: "display", name: "Монитор (Display Audio)", form: "display", selected: false },
  ],
  sessions: [
    { id: "tg", name: "Telegram", icon: "", volume: 70, muted: false },
    { id: "chrome", name: "Chrome", icon: "", volume: 45, muted: false },
  ],
  master: 80,
  masterMuted: false,
  followPlug: true,
};

const EMPTY: AudioSnapshot = {
  devices: [],
  sessions: [],
  master: 0,
  masterMuted: false,
  followPlug: true,
};

type Props = {
  popup?: boolean;
  hotkey: string;
  onHide?: () => void;
};

export function AudioScreen({ popup = false, hotkey, onHide }: Props) {
  const live = desktop();
  const [snap, setSnap] = useState<AudioSnapshot>(live ? EMPTY : SAMPLE);
  const [error, setError] = useState("");
  const draft = useRef<{ id: string; volume: number } | null>(null);
  const timers = useRef(new Map<string, number>());

  useEffect(() => {
    if (!live) return;
    let stop = false;
    const load = () => {
      void api
        .audioSnapshot()
        .then((next) => {
          if (stop) return;
          setSnap(() => {
            const hold = draft.current;
            if (!hold) return next;
            if (hold.id === "master") return { ...next, master: hold.volume };
            return {
              ...next,
              sessions: next.sessions.map((row) => (row.id === hold.id ? { ...row, volume: hold.volume } : row)),
            };
          });
          setError("");
        })
        .catch((reason: unknown) => {
          if (!stop) setError(reason instanceof Error ? reason.message : "Звук не прочитался");
        });
    };
    load();
    const poll = window.setInterval(load, 1000);
    const sub = listen("audio-changed", load);
    return () => {
      stop = true;
      window.clearInterval(poll);
      void sub.then((unlisten) => unlisten());
    };
  }, [live]);

  function fail(reason: unknown) {
    setError(reason instanceof Error ? reason.message : "Не применилось");
  }

  function setLevel(id: string, volume: number) {
    draft.current = { id, volume };
    setSnap((current) => applyLevel(current, id, volume));
    if (!live) return;
    const prev = timers.current.get(id);
    if (prev) window.clearTimeout(prev);
    const handle = window.setTimeout(() => {
      void api.audioSetLevel(id, volume).catch(fail);
      if (draft.current?.id === id && draft.current.volume === volume) draft.current = null;
    }, 40);
    timers.current.set(id, handle);
  }

  return (
    <AudioView
      popup={popup}
      hotkey={hotkey}
      devices={snap.devices}
      sessions={snap.sessions}
      master={snap.master}
      masterMuted={snap.masterMuted}
      error={error}
      onDevice={(id) => {
        setSnap((current) => ({
          ...current,
          devices: current.devices.map((device) => ({ ...device, selected: device.id === id })),
        }));
        if (!live) return;
        void api
          .audioSetDevice(id)
          .then(() => api.audioSnapshot())
          .then(setSnap)
          .catch(fail);
      }}
      onLevel={setLevel}
      onMuted={(id, muted) => {
        setSnap((current) => applyMute(current, id, muted));
        if (!live) return;
        void api.audioSetMuted(id, muted).catch(fail);
      }}
      onHide={onHide}
    />
  );
}

function applyLevel(snap: AudioSnapshot, id: string, volume: number): AudioSnapshot {
  if (id === "master") return { ...snap, master: volume, masterMuted: volume === 0 ? snap.masterMuted : false };
  return {
    ...snap,
    sessions: snap.sessions.map((row) =>
      row.id === id ? { ...row, volume, muted: volume === 0 ? row.muted : false } : row,
    ),
  };
}

function applyMute(snap: AudioSnapshot, id: string, muted: boolean): AudioSnapshot {
  if (id === "master") return { ...snap, masterMuted: muted };
  return {
    ...snap,
    sessions: snap.sessions.map((row) => (row.id === id ? { ...row, muted } : row)),
  };
}
