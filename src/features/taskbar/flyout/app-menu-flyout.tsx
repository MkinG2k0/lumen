import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";

import { api, desktop } from "@shared/api";
import type { DockAppMenuAction, DockAppMenuInfo } from "@shared/model/types";
import { FlyoutCard } from "./shell";

export const APP_MENU_FLYOUT_WIDTH = 232;

export function AppMenuFlyout({ seq }: { seq: number }) {
  const cardRef = useRef<HTMLDivElement>(null);
  const [info, setInfo] = useState<DockAppMenuInfo | null>(null);

  useEffect(() => {
    let stop = false;
    void api
      .dockAppMenuInfo()
      .then((next) => {
        if (!stop) setInfo(next);
      })
      .catch(() => {
        if (!stop) setInfo(null);
      });
    return () => {
      stop = true;
    };
  }, [seq]);

  useLayoutEffect(() => {
    const el = cardRef.current;
    if (!el || !desktop()) return;
    const h = Math.min(440, Math.max(80, Math.ceil(el.offsetHeight)));
    void api.dockFlyoutResize(APP_MENU_FLYOUT_WIDTH, h);
  }, [info, seq]);

  const run = (action: DockAppMenuAction) => {
    if (!info) return;
    void api.dockAppMenuAction(info.orderKey, action);
  };

  const hasLaunchGroup = Boolean(
    info && (info.canLaunch || info.canRunAsAdmin || info.canOpenLocation),
  );
  const hasPinAction = Boolean(info && (info.pinned || info.canPin));
  const winCount = info?.windowCount ?? 1;

  return (
    <div
      ref={cardRef}
      style={{ width: APP_MENU_FLYOUT_WIDTH }}
      onContextMenu={(event) => event.preventDefault()}
    >
      <FlyoutCard style={{ width: APP_MENU_FLYOUT_WIDTH }}>
        {!info ? (
          <div className="px-3 py-2 text-[12px] text-[var(--dock-muted,rgba(255,255,255,0.62))]">
            Загрузка…
          </div>
        ) : (
          <div className="flex flex-col gap-0.5 p-1.5 text-[var(--dock-ink,#f3f3f3)]">
            {info.canLaunch ? (
              <MenuItem
                icon={
                  info.icon ? (
                    <img
                      src={info.icon}
                      alt=""
                      draggable={false}
                      className="size-4 shrink-0 object-contain"
                    />
                  ) : (
                    <AppGlyph />
                  )
                }
                label={info.running ? "Открыть новое окно" : "Открыть"}
                onClick={() => run("open")}
              />
            ) : (
              <div className="flex items-center gap-2.5 px-2.5 py-1.5 text-[12px] font-medium text-[var(--dock-muted,rgba(255,255,255,0.68))]">
                {info.icon ? (
                  <img
                    src={info.icon}
                    alt=""
                    draggable={false}
                    className="size-4 shrink-0 object-contain"
                  />
                ) : (
                  <AppGlyph />
                )}
                <span className="truncate">{info.title}</span>
              </div>
            )}

            {info.canRunAsAdmin ? (
              <MenuItem
                icon={<ShieldGlyph />}
                label="От имени администратора"
                onClick={() => run("run_admin")}
              />
            ) : null}

            {info.canOpenLocation ? (
              <MenuItem
                icon={<FolderGlyph />}
                label="Расположение файла"
                onClick={() => run("open_location")}
              />
            ) : null}

            {hasLaunchGroup && (hasPinAction || info.running) ? <MenuSep /> : null}

            {info.pinned ? (
              <MenuItem
                icon={<PinGlyph off />}
                label="Открепить от панели задач"
                onClick={() => run("unpin")}
              />
            ) : info.canPin ? (
              <MenuItem
                icon={<PinGlyph />}
                label="Закрепить на панели задач"
                onClick={() => run("pin")}
              />
            ) : null}

            {info.running ? (
              <>
                {hasPinAction ? <MenuSep /> : null}
                {info.minimized ? (
                  <MenuItem
                    icon={<RestoreGlyph />}
                    label={winCount > 1 ? "Восстановить все" : "Восстановить"}
                    onClick={() => run("restore")}
                  />
                ) : (
                  <>
                    <MenuItem
                      icon={<MinimizeGlyph />}
                      label={winCount > 1 ? "Свернуть все" : "Свернуть"}
                      onClick={() => run("minimize")}
                    />
                    {info.maximized ? (
                      <MenuItem
                        icon={<RestoreGlyph />}
                        label="Восстановить размер"
                        onClick={() => run("restore")}
                      />
                    ) : (
                      <MenuItem
                        icon={<MaximizeGlyph />}
                        label="Развернуть"
                        onClick={() => run("maximize")}
                      />
                    )}
                  </>
                )}
                <MenuItem
                  icon={<CloseGlyph />}
                  label={winCount > 1 ? `Закрыть все окна (${winCount})` : "Закрыть окно"}
                  danger
                  onClick={() => run("close")}
                />
              </>
            ) : null}
          </div>
        )}
      </FlyoutCard>
    </div>
  );
}

function MenuItem({
  icon,
  label,
  danger = false,
  onClick,
}: {
  icon: ReactNode;
  label: string;
  danger?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`flex w-full items-center gap-2.5 rounded-[7px] px-2.5 py-1.5 text-left text-[12.5px] leading-[1.3] transition-colors ${
        danger
          ? "hover:bg-rose-500/18 hover:text-rose-200"
          : "hover:bg-[var(--dock-hover,rgba(255,255,255,0.08))]"
      }`}
    >
      <span className="flex size-4 shrink-0 items-center justify-center opacity-85">{icon}</span>
      <span className="min-w-0 flex-1 truncate">{label}</span>
    </button>
  );
}

function MenuSep() {
  return <div className="my-1 h-px bg-[var(--dock-sep,rgba(255,255,255,0.1))]" />;
}

function AppGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
      <rect
        x="2"
        y="2"
        width="12"
        height="12"
        rx="2.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.4"
      />
    </svg>
  );
}

function ShieldGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M8 1.5 2.5 3.7v4.1c0 3.4 2.3 5.9 5.5 6.7 3.2-.8 5.5-3.3 5.5-6.7V3.7L8 1.5Z"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.35"
        strokeLinejoin="round"
      />
      <path d="M8 1.8v12.4M8 7.6h5.2" stroke="currentColor" strokeWidth="1.1" />
    </svg>
  );
}

function FolderGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M1.8 3.6c0-.7.5-1.2 1.2-1.2h3.1l1.4 1.4H13c.7 0 1.2.5 1.2 1.2v7.2c0 .7-.5 1.2-1.2 1.2H3c-.7 0-1.2-.5-1.2-1.2V3.6Z"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.3"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function PinGlyph({ off = false }: { off?: boolean }) {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M5.5 2.4h5l-.6 3.7 2.1 2.1v1.2H8.6v4.1L8 14.5l-.6-1V9.4H4V8.2l2.1-2.1-.6-3.7Z"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.25"
        strokeLinejoin="round"
      />
      {off ? (
        <path
          d="M2.2 2.2 13.8 13.8"
          stroke="currentColor"
          strokeWidth="1.35"
          strokeLinecap="round"
        />
      ) : null}
    </svg>
  );
}

function MinimizeGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M3 11.5h10" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
    </svg>
  );
}

function MaximizeGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
      <rect
        x="2.8"
        y="2.8"
        width="10.4"
        height="10.4"
        rx="1.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.35"
      />
    </svg>
  );
}

function RestoreGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
      <rect
        x="2.6"
        y="4.6"
        width="8.4"
        height="8.4"
        rx="1.3"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.3"
      />
      <path
        d="M5 4.6V3.5c0-.7.6-1.2 1.2-1.2h6.3c.7 0 1.2.5 1.2 1.2v6.3c0 .6-.5 1.2-1.2 1.2H11"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.3"
      />
    </svg>
  );
}

function CloseGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="m3.5 3.5 9 9m0-9-9 9"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinecap="round"
      />
    </svg>
  );
}
