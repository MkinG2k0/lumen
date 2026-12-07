import { useLayoutEffect, useRef, useState } from "react";

import type { DockPrefs, StartMenuCatalogSnapshot, StartMenuPrefs } from "@shared/model/types";
import { StartMenuCard } from "./start-menu-card";

export function StartMenuPreview({
  prefs,
  dockPrefs,
  section,
  catalog = null,
  userName,
  userAvatar,
  userAvatarColor,
}: {
  prefs: StartMenuPrefs;
  dockPrefs: DockPrefs;
  section: "pinned" | "all";
  catalog?: StartMenuCatalogSnapshot | null;
  userName?: string;
  userAvatar?: string;
  userAvatarColor?: string;
}) {
  const boxRef = useRef<HTMLDivElement>(null);
  const cardWrapRef = useRef<HTMLDivElement>(null);
  const [scale, setScale] = useState(0.5);

  useLayoutEffect(() => {
    const recompute = () => {
      const box = boxRef.current;
      const wrap = cardWrapRef.current;
      if (!box || !wrap) return;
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

  return (
    <div
      ref={boxRef}
      className="relative flex h-[296px] w-full items-center justify-center overflow-hidden rounded-[12px] border border-[color-mix(in_srgb,var(--color-ink)_8%,transparent)]"
      style={{
        background:
          "radial-gradient(120% 95% at 15% 15%, rgba(44, 92, 168, 0.42), transparent 58%), radial-gradient(95% 85% at 85% 22%, rgba(92, 58, 152, 0.34), transparent 55%), radial-gradient(110% 90% at 50% 100%, rgba(24, 98, 118, 0.28), transparent 60%), linear-gradient(180deg, #0b0e14 0%, #07080b 100%)",
      }}
    >
      <div
        ref={cardWrapRef}
        style={{
          width: prefs.width * scale,
          height: prefs.height * scale,
          position: "relative",
        }}
      >
        <div
          style={{
            transform: `scale(${scale})`,
            transformOrigin: "top left",
            width: prefs.width,
            height: prefs.height,
          }}
        >
          <StartMenuCard
            prefs={prefs}
            dockPrefs={dockPrefs}
            catalog={catalog}
            userName={userName}
            userAvatar={userAvatar}
            userAvatarColor={userAvatarColor}
            interactive={false}
            previewSection={section}
          />
        </div>
      </div>
    </div>
  );
}
