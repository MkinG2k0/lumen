import { useEffect, useState } from "react";

import { api } from "@shared/api";
import type { DockLangItem } from "@shared/model/types";
import { getCachedLang, setCachedLang } from "./cache";
import { FlyoutCard, FlyoutFooter, FlyoutFooterLink, WinKeyGlyph } from "./shell";

export const LANG_FLYOUT_WIDTH = 308;

export function langFlyoutHeight(count: number) {
  const rows = Math.max(1, Math.min(6, count));
  return 54 + rows * 52 + 46;
}

export function LangFlyout({ seq }: { seq: number }) {
  const [items, setItems] = useState<DockLangItem[]>(() => getCachedLang() ?? []);

  useEffect(() => {
    let stop = false;
    const cached = getCachedLang();
    let lastHeight = cached ? langFlyoutHeight(cached.length) : null;
    if (lastHeight !== null) {
      void api.dockFlyoutResize(LANG_FLYOUT_WIDTH, lastHeight);
    }
    void api
      .dockLangList()
      .then((list) => {
        if (stop) return;
        setCachedLang(list);
        setItems(list);
        const nextHeight = langFlyoutHeight(list.length);
        if (lastHeight !== nextHeight) {
          lastHeight = nextHeight;
          void api.dockFlyoutResize(LANG_FLYOUT_WIDTH, nextHeight);
        }
      })
      .catch(() => undefined);
    return () => {
      stop = true;
    };
  }, [seq]);

  return (
    <FlyoutCard style={{ width: LANG_FLYOUT_WIDTH }}>
      <div className="flyout-head">
        <span className="flyout-title">Раскладка клавиатуры</span>
        <span className="flyout-kbd-group" aria-hidden="true">
          <span className="flyout-kbd">
            <WinKeyGlyph />
          </span>
          <span className="flyout-kbd-plus">+</span>
          <span className="flyout-kbd">ПРОБЕЛ</span>
        </span>
      </div>

      <div className="flyout-lang-list">
        {items.map((item) => (
          <button
            key={item.hkl}
            type="button"
            className={`flyout-lang-row${item.active ? " is-active" : ""}`}
            aria-pressed={item.active}
            onClick={() => void api.dockLangSet(item.hkl)}
          >
            {item.active ? <span className="flyout-row-pill" aria-hidden="true" /> : null}
            <span className="flyout-lang-code">{item.code}</span>
            <span className="flyout-lang-meta">
              <span className="flyout-lang-name">{item.name}</span>
              {item.layoutName ? (
                <span className="flyout-lang-sub">{item.layoutName}</span>
              ) : null}
            </span>
          </button>
        ))}
      </div>

      <FlyoutFooter>
        <FlyoutFooterLink
          label="Дополнительные настройки клавиатуры"
          onClick={() => void api.dockOpenSettings("ms-settings:typing")}
        />
      </FlyoutFooter>
    </FlyoutCard>
  );
}
