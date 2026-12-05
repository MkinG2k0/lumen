import { useState } from "react";

import { applyNavOrder, useMainState } from "@entities/app";
import { moveNav, visibleNav } from "@entities/feature";
import { ExpandIcon, ModeIcon } from "@shared/ui";
import { settingsCardClass } from "./controls";

export function NavOrderSection() {
  const state = useMainState();
  const [navOrderOpen, setNavOrderOpen] = useState(false);

  return (
    <section className={`${settingsCardClass} !p-1.5`}>
      <button
        type="button"
        className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-2.5 py-[9px] text-left transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
        aria-expanded={navOrderOpen}
        onClick={() => setNavOrderOpen((open) => !open)}
      >
        <span className="text-[11px] tracking-[0.01em] text-muted">порядок внизу</span>
        <span className="flex shrink-0 items-center gap-2">
          <span className="text-[11px] text-faint">настройки справа</span>
          <ExpandIcon open={navOrderOpen} />
        </span>
      </button>
      {navOrderOpen ? (
        <div className="flex flex-col gap-1 px-1.5 pb-2">
          {visibleNav(state.features, state.navOrder)
            .filter((item) => item.id !== "settings")
            .map((item, index, list) => (
              <div key={item.id} className="flex items-center gap-2 rounded-xl px-1 py-1">
                <span className="inline-flex text-muted">
                  <ModeIcon mode={item.id} />
                </span>
                <span className="min-w-0 flex-1 truncate text-[13px] text-ink">{item.label}</span>
                <button
                  type="button"
                  className="inline-flex size-7 items-center justify-center rounded-lg border-0 bg-transparent text-[13px] text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                  aria-label={`Выше: ${item.label}`}
                  disabled={index === 0}
                  onClick={() =>
                    applyNavOrder(state, moveNav(state.navOrder, item.id, -1, state.features))
                  }
                >
                  ↑
                </button>
                <button
                  type="button"
                  className="inline-flex size-7 items-center justify-center rounded-lg border-0 bg-transparent text-[13px] text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                  aria-label={`Ниже: ${item.label}`}
                  disabled={index === list.length - 1}
                  onClick={() =>
                    applyNavOrder(state, moveNav(state.navOrder, item.id, 1, state.features))
                  }
                >
                  ↓
                </button>
              </div>
            ))}
        </div>
      ) : null}
    </section>
  );
}
