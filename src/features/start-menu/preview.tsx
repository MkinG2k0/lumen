import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api, desktop } from "@shared/api";
import type {
  DockPrefs,
  EditorPreviewItemResult,
  StartMenuPrefs,
} from "@shared/model/types";

export function StartMenuPreview({
  prefs,
  dockPrefs,
  refreshNonce = 0,
}: {
  prefs: StartMenuPrefs;
  dockPrefs: DockPrefs;
  refreshNonce?: number;
}) {
  const boxRef = useRef<HTMLDivElement>(null);
  const [scale, setScale] = useState(0.5);
  const [preview, setPreview] = useState<EditorPreviewItemResult | null>(null);
  const [sourcesVersion, setSourcesVersion] = useState(0);
  const seqRef = useRef(0);
  const loadedRef = useRef(false);

  const requestKey = useMemo(
    () => JSON.stringify({ prefs, dockPrefs, v: sourcesVersion, n: refreshNonce }),
    [prefs, dockPrefs, sourcesVersion, refreshNonce],
  );

  useEffect(() => {
    if (!desktop()) return;
    const sub = listen("dock-editor-preview-sources", () => {
      setSourcesVersion((prev) => prev + 1);
    });
    return () => {
      void sub.then((drop) => drop());
    };
  }, []);

  useEffect(() => {
    if (!desktop()) return;
    let cancelled = false;

    const run = () => {
      const seq = ++seqRef.current;
      void api
        .dockEditorNativePreview({
          dock: dockPrefs,
          startMenu: prefs,
          scale: Math.max(1, window.devicePixelRatio || 1),
          startOpen: true,
          items: [
            {
              id: "start-menu",
              kind: "start-main",
              width: prefs.width,
              height: prefs.height,
            },
          ],
        })
        .then((res) => {
          if (cancelled || seq !== seqRef.current) return;
          const item = res.items.find((i) => i.id === "start-menu");
          if (!item) return;
          loadedRef.current = true;
          setPreview(item);
        })
        .catch(() => undefined);
    };

    if (!loadedRef.current) {
      run();
      return () => {
        cancelled = true;
      };
    }

    const timer = window.setTimeout(run, 60);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [requestKey, prefs, dockPrefs]);

  useLayoutEffect(() => {
    const recompute = () => {
      const box = boxRef.current;
      if (!box) return;
      const availW = Math.max(80, box.clientWidth - 28);
      const availH = Math.max(80, box.clientHeight - 24);
      const next = Math.min(1, availW / prefs.width, availH / prefs.height);
      setScale((prev) => (Math.abs(prev - next) < 0.005 ? prev : next));
    };

    recompute();
    const obs =
      typeof ResizeObserver !== "undefined" ? new ResizeObserver(recompute) : null;
    if (boxRef.current) obs?.observe(boxRef.current);
    return () => obs?.disconnect();
  }, [prefs.width, prefs.height]);

  const radius = Math.max(10, Math.min(26, prefs.radius)) * scale;

  return (
    <div
      ref={boxRef}
      className="relative flex h-[232px] w-full items-center justify-center overflow-hidden rounded-lg border border-line bg-[linear-gradient(120deg,#223149,#18212e_55%,#111821)]"
      inert
    >
      <div
        style={{
          width: prefs.width * scale,
          height: prefs.height * scale,
          borderRadius: `${radius}px`,
        }}
        className="overflow-hidden shadow-[0_12px_30px_rgba(0,0,0,0.42)]"
      >
        {preview ? (
          <img
            src={preview.dataUrl}
            alt="Предпросмотр меню «Пуск»"
            draggable={false}
            className="block h-full w-full select-none"
          />
        ) : (
          <div className="flex h-full w-full items-center justify-center border border-white/10 bg-[#12141a]/80 text-[11px] text-white/45">
            Меню «Пуск»
          </div>
        )}
      </div>
    </div>
  );
}
