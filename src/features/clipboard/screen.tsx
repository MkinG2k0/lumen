import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

import { api, desktop } from "@shared/api";
import type { Clip, ClipboardLayout } from "@shared/model/types";
import { ClipboardView } from "./view";

type Props = {
  popup?: boolean;
  layout: ClipboardLayout;
  showObsidian: boolean;
  showAppendLast: boolean;
  onHide?: () => void;
  onToast: (text: string) => void;
};

export function ClipboardScreen({
  popup = false,
  layout,
  showObsidian,
  showAppendLast,
  onHide,
  onToast,
}: Props) {
  const [clips, setClips] = useState<Clip[]>([]);

  useEffect(() => {
    let alive = true;
    const stops: Array<() => void> = [];
    const load = () => {
      void api.clips().then((rows) => {
        if (alive) setClips(rows);
      }).catch(() => undefined);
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

  return (
    <ClipboardView
      popup={popup}
      layout={layout}
      clips={clips}
      showObsidian={showObsidian}
      showAppendLast={showAppendLast}
      onHide={onHide}
      onCopy={(id) => {
        const action = popup ? api.pasteClip(id) : api.copyClip(id);
        void action.catch((reason: unknown) => {
          onToast(reason instanceof Error ? reason.message : popup ? "Не вставилось" : "Не скопировалось");
          if (popup) void api.openClipboardPopup();
        });
      }}
      onPin={(id) => void api.pinClip(id).then(setClips)}
      onSaveToObsidian={
        showObsidian
          ? async (id) => {
              try {
                await api.obsidianFromClip(id, false);
              } catch (reason) {
                onToast(reason instanceof Error ? reason.message : "Не сохранилось");
              }
            }
          : undefined
      }
      onAppendToLast={
        showAppendLast
          ? async (id) => {
              try {
                await api.obsidianFromClip(id, true);
              } catch (reason) {
                onToast(reason instanceof Error ? reason.message : "Не дописалось");
              }
            }
          : undefined
      }
      onRemove={(id) => void api.removeClip(id).then(setClips)}
      onClear={() => void api.clearClips().then(setClips)}
    />
  );
}
