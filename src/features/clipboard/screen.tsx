import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";

import { api, desktop } from "@shared/api";
import { notify } from "@shared/notifications";
import type { Clip, ClipboardLayout } from "@shared/model/types";
import { ClipboardView } from "./view";

type Props = {
  popup?: boolean;
  layout: ClipboardLayout;
  showSaveButton?: boolean;
  saveDir?: string;
  onRememberSaveDir?: (dir: string) => void | Promise<void>;
  onHide?: () => void;
  onReady?: () => void;
};

function savedFileName(path: string): string {
  const parts = path.split(/[/\\]/);
  return parts[parts.length - 1] || path;
}

export function ClipboardScreen({
  popup = false,
  layout,
  showSaveButton = true,
  saveDir = "",
  onRememberSaveDir,
  onHide,
  onReady,
}: Props) {
  const [clips, setClips] = useState<Clip[]>([]);
  const [pendingSaveDir, setPendingSaveDir] = useState<string | null>(null);
  const readyFiredRef = useRef(false);
  const onReadyRef = useRef(onReady);
  onReadyRef.current = onReady;

  useEffect(() => {
    let alive = true;
    const stops: Array<() => void> = [];
    const load = () => {
      void api
        .clips()
        .then((rows) => {
          if (alive) setClips(rows);
        })
        .catch(() => undefined)
        .finally(() => {
          if (alive && !readyFiredRef.current) {
            readyFiredRef.current = true;
            onReadyRef.current?.();
          }
        });
    };
    load();
    if (!desktop()) {
      return () => {
        alive = false;
      };
    }
    const keep = (unlisten: () => void) => {
      if (!alive) unlisten();
      else stops.push(unlisten);
    };
    void listen("clipboard-updated", load).then(keep);
    if (popup) void listen("clipboard-open", load).then(keep);
    return () => {
      alive = false;
      stops.forEach((unlisten) => unlisten());
    };
  }, [popup]);

  const handleSave = async (id: string) => {
    const remembered = saveDir.trim();
    if (remembered) {
      try {
        const savedPath = await api.clipboardSaveToDisk(id, remembered);
        notify.info(`Сохранено: ${savedFileName(savedPath)}`, undefined, { source: "Буфер" });
      } catch (reason: unknown) {
        notify.fromError(reason, "Не удалось сохранить", { source: "Буфер" });
      }
      return;
    }
    try {
      const picked = await api.clipboardPickDir();
      if (!picked) return;
      const savedPath = await api.clipboardSaveToDisk(id, picked);
      notify.info(`Сохранено: ${savedFileName(savedPath)}`, undefined, { source: "Буфер" });
      setPendingSaveDir(picked);
    } catch (reason: unknown) {
      notify.fromError(reason, "Не удалось сохранить", { source: "Буфер" });
    }
  };

  return (
    <ClipboardView
      popup={popup}
      layout={layout}
      showSaveButton={showSaveButton}
      pendingSaveDir={pendingSaveDir}
      clips={clips}
      onHide={onHide}
      onSave={(id) => void handleSave(id)}
      onConfirmRememberDir={() => {
        const dir = pendingSaveDir;
        setPendingSaveDir(null);
        if (!dir || !onRememberSaveDir) return;
        void Promise.resolve(onRememberSaveDir(dir)).catch((reason: unknown) => {
          notify.fromError(reason, "Не удалось запомнить путь", { source: "Буфер" });
        });
      }}
      onDismissRememberDir={() => setPendingSaveDir(null)}
      onCopy={(id) => {
        const action = popup ? api.pasteClip(id) : api.copyClip(id);
        void action.catch((reason: unknown) => {
          notify.fromError(reason, popup ? "Не вставилось" : "Не скопировалось", {
            source: "Буфер",
          });
          if (popup) void api.openClipboardPopup();
        });
      }}
      onPin={(id) => void api.pinClip(id).then(setClips)}
      onRemove={(id) => void api.removeClip(id).then(setClips)}
      onClear={() => void api.clearClips().then(setClips)}
    />
  );
}
