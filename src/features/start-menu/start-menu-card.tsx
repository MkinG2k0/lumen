import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";

import type {
  DockPrefs,
  StartMenuAllView,
  StartMenuApp,
  StartMenuCatalogSnapshot,
  StartMenuPin,
  StartMenuPrefs,
  StartMenuQuickAction,
} from "@shared/model/types";
import {
  combineIntoFolder,
  createFolderWithApp,
  deleteFolder,
  groupAppsByCategory,
  isAppPinned,
  mockCatalogSnapshot,
  moveAppToFolder,
  movePin,
  pinApp,
  removeAppFromFolder,
  renameFolder,
  ungroupFolder,
  unpinApp,
  type StartMenuCategoryGroup,
} from "./pins";
import { searchStartApps } from "./search";
import { deriveStartMenuThemeVars } from "./themes";
import "./start-menu.css";

type Props = {
  prefs: StartMenuPrefs;
  dockPrefs?: DockPrefs | null;
  catalog?: StartMenuCatalogSnapshot | null;
  userName?: string;
  userAvatar?: string;
  userAvatarColor?: string;
  interactive?: boolean;
  previewSection?: "pinned" | "all";
  focusSearchNonce?: number;
  onClose?: () => void;
  onLaunch?: (id: string, asAdmin: boolean) => Promise<void> | void;
  onOpenLocation?: (id: string) => Promise<void> | void;
  onQuickAction?: (action: StartMenuQuickAction) => Promise<void> | void;
  onChangePins?: (pins: StartMenuPin[]) => Promise<StartMenuPin[] | void> | void;
  onChangeAllView?: (view: StartMenuAllView) => void;
  onChangeIconSize?: (size: number) => void;
};

type ContextTarget =
  | { kind: "pinned-app"; app: StartMenuApp; pinIndex: number }
  | { kind: "folder-app"; app: StartMenuApp; folderId: string }
  | { kind: "app"; app: StartMenuApp }
  | { kind: "folder"; folderId: string; folderName: string; pinIndex: number };

type ContextMenuState = {
  x: number;
  y: number;
  target: ContextTarget;
};

type DragState = {
  fromIndex: number;
  startX: number;
  startY: number;
  x: number;
  y: number;
  active: boolean;
  label: string;
  icon: string;
  targetIndex: number | null;
  mode: "move" | "combine" | null;
};

function errorText(reason: unknown, fallback: string): string {
  if (reason instanceof Error && reason.message.trim()) return reason.message;
  if (typeof reason === "string" && reason.trim()) return reason;
  return fallback;
}

export function StartMenuCard({
  prefs,
  dockPrefs = null,
  catalog = null,
  userName = "Камал Муталимов",
  userAvatar = "",
  userAvatarColor = "#0078D4",
  interactive = true,
  previewSection,
  focusSearchNonce = 0,
  onClose,
  onLaunch,
  onOpenLocation,
  onQuickAction,
  onChangePins,
  onChangeAllView,
  onChangeIconSize,
}: Props) {
  const upperRef = useRef<HTMLDivElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const folderInputRef = useRef<HTMLInputElement>(null);
  const toastTimerRef = useRef<number | null>(null);
  const confirmTimerRef = useRef<number | null>(null);
  const searchRowRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const pinTileRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const suppressClickRef = useRef(false);

  const [localMockCatalog, setLocalMockCatalog] = useState<StartMenuCatalogSnapshot | null>(() =>
    catalog ? null : mockCatalogSnapshot(),
  );
  const [expanded, setExpanded] = useState(true);
  const [viewMode, setViewMode] = useState<StartMenuAllView>(prefs.allView);
  const [subView, setSubView] = useState<"main" | "recommended">("main");
  const [viewMenuOpen, setViewMenuOpen] = useState(false);
  const [openFolderId, setOpenFolderId] = useState<string | null>(null);
  const [openCategoryId, setOpenCategoryId] = useState<string | null>(null);
  const [editingFolderId, setEditingFolderId] = useState<string | null>(null);
  const [folderNameDraft, setFolderNameDraft] = useState("");
  const [footerMenu, setFooterMenu] = useState<"account" | "power" | null>(null);
  const [confirmAction, setConfirmAction] = useState<
    "signout" | "shutdown" | "restart" | null
  >(null);
  const [ctxMenu, setCtxMenu] = useState<ContextMenuState | null>(null);
  const [dragState, setDragState] = useState<DragState | null>(null);
  const [search, setSearch] = useState("");
  const [searchMode, setSearchMode] = useState(false);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [toast, setToast] = useState("");

  useEffect(() => {
    setViewMode(prefs.allView);
  }, [prefs.allView]);

  useEffect(() => {
    if (!previewSection || !scrollRef.current) return;
    scrollRef.current.scrollTop = previewSection === "all" ? 360 : 0;
  }, [previewSection]);

  useEffect(() => {
    return () => {
      if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
      if (confirmTimerRef.current !== null) window.clearTimeout(confirmTimerRef.current);
    };
  }, []);

  useEffect(() => {
    if (footerMenu === null) setConfirmAction(null);
  }, [footerMenu]);

  const showToast = useCallback(
    (message: string) => {
      if (!interactive) return;
      setToast(message);
      if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
      toastTimerRef.current = window.setTimeout(() => {
        toastTimerRef.current = null;
        setToast("");
      }, 2000);
    },
    [interactive],
  );

  const effectiveCatalog = catalog ?? localMockCatalog ?? mockCatalogSnapshot();
  const apps = effectiveCatalog.apps;
  const pins = effectiveCatalog.pins;
  const recent = effectiveCatalog.recent;

  const appsById = useMemo(() => {
    const map = new Map<string, StartMenuApp>();
    for (const app of apps) map.set(app.id, app);
    return map;
  }, [apps]);

  const categories = useMemo<StartMenuCategoryGroup[]>(
    () => groupAppsByCategory(apps),
    [apps],
  );

  const folders = useMemo(
    () =>
      pins.filter(
        (pin): pin is Extract<StartMenuPin, { kind: "folder" }> => pin.kind === "folder",
      ),
    [pins],
  );

  const openFolder = useMemo(
    () =>
      openFolderId
        ? folders.find((folder) => folder.id === openFolderId) ?? null
        : null,
    [folders, openFolderId],
  );

  const openCategory = useMemo(
    () =>
      openCategoryId
        ? categories.find((cat) => cat.id === openCategoryId) ?? null
        : null,
    [categories, openCategoryId],
  );

  useEffect(() => {
    if (openFolderId && !openFolder) {
      setOpenFolderId(null);
      setEditingFolderId(null);
    }
  }, [openFolderId, openFolder]);

  const displayName =
    (catalog?.userName || userName || effectiveCatalog.userName || "Пользователь").trim() ||
    "Пользователь";
  const avatarSrc = catalog?.userAvatar || userAvatar || effectiveCatalog.userAvatar || "";
  const avatarColor =
    catalog?.userAvatarColor || userAvatarColor || effectiveCatalog.userAvatarColor || "#0078D4";
  const initial = displayName.slice(0, 1).toUpperCase();

  const resolvedPins = useMemo(() => {
    const list: { pin: StartMenuPin; pinIndex: number; app?: StartMenuApp; children?: StartMenuApp[] }[] = [];
    for (let i = 0; i < pins.length; i += 1) {
      const pin = pins[i];
      if (pin.kind === "app") {
        const app = appsById.get(pin.appId);
        if (app) list.push({ pin, pinIndex: i, app });
      } else {
        const children = pin.appIds
          .map((id) => appsById.get(id))
          .filter((item): item is StartMenuApp => Boolean(item));
        if (children.length > 0) {
          list.push({ pin, pinIndex: i, children });
        }
      }
    }
    return list;
  }, [pins, appsById]);

  const visiblePinned = useMemo(() => {
    if (expanded) return resolvedPins;
    return resolvedPins.slice(0, prefs.pinnedCols * prefs.collapsedRows);
  }, [resolvedPins, expanded, prefs.pinnedCols, prefs.collapsedRows]);

  const filteredApps = useMemo(() => searchStartApps(search, apps), [search, apps]);
  const searchOpen = prefs.showSearch || searchMode || search.length > 0;
  const searchActive = search.trim().length > 0;
  const clampedIdx =
    filteredApps.length > 0 ? Math.min(selectedIdx, filteredApps.length - 1) : 0;
  const selectedApp = filteredApps[clampedIdx] ?? null;

  useEffect(() => {
    setSelectedIdx(0);
  }, [search]);

  useEffect(() => {
    if (!searchActive) return;
    searchRowRefs.current[clampedIdx]?.scrollIntoView({ block: "nearest" });
  }, [clampedIdx, searchActive]);

  const focusSearchInput = useCallback(() => {
    window.requestAnimationFrame(() => {
      const el = inputRef.current;
      if (!el) return;
      el.focus();
      const len = el.value.length;
      el.setSelectionRange(len, len);
    });
  }, []);

  useEffect(() => {
    if (!interactive || focusSearchNonce <= 0) return;
    setOpenFolderId(null);
    setOpenCategoryId(null);
    setEditingFolderId(null);
    setFooterMenu(null);
    setViewMenuOpen(false);
    setCtxMenu(null);
    setSubView("main");
    setSearchMode(true);
    focusSearchInput();
  }, [interactive, focusSearchNonce, focusSearchInput]);

  const commitPins = useCallback(
    (nextPins: StartMenuPin[], toastMsg?: string) => {
      if (!interactive) return;
      if (!catalog && !onChangePins) {
        setLocalMockCatalog((cur) => (cur ? { ...cur, pins: nextPins } : cur));
        if (toastMsg) showToast(toastMsg);
        return;
      }
      if (!onChangePins) return;
      Promise.resolve(onChangePins(nextPins))
        .then(() => {
          if (toastMsg) showToast(toastMsg);
        })
        .catch((reason: unknown) => {
          showToast(errorText(reason, "Не удалось сохранить закрепления"));
        });
    },
    [interactive, catalog, onChangePins, showToast],
  );

  const runLaunch = useCallback(
    (id: string, asAdmin = false) => {
      if (!interactive) return;
      setViewMenuOpen(false);
      setFooterMenu(null);
      setCtxMenu(null);
      if (!onLaunch) {
        const app = appsById.get(id);
        showToast(app ? `Запуск: ${app.name}` : "Элемент открыт");
        return;
      }
      Promise.resolve(onLaunch(id, asAdmin)).catch((reason: unknown) => {
        showToast(errorText(reason, "Не удалось запустить приложение"));
      });
    },
    [interactive, onLaunch, appsById, showToast],
  );

  const runOpenLocation = useCallback(
    (id: string) => {
      if (!interactive) return;
      setViewMenuOpen(false);
      setFooterMenu(null);
      setCtxMenu(null);
      if (!onOpenLocation) {
        showToast("Открыто расположение файла");
        return;
      }
      Promise.resolve(onOpenLocation(id)).catch((reason: unknown) => {
        showToast(errorText(reason, "Не удалось открыть расположение"));
      });
    },
    [interactive, onOpenLocation, showToast],
  );

  const runQuickAction = useCallback(
    (action: StartMenuQuickAction) => {
      if (!interactive) return;
      setViewMenuOpen(false);
      setFooterMenu(null);
      setCtxMenu(null);
      if (!onQuickAction) {
        showToast(`Действие: ${action}`);
        return;
      }
      Promise.resolve(onQuickAction(action)).catch((reason: unknown) => {
        showToast(errorText(reason, "Не удалось выполнить действие"));
      });
    },
    [interactive, onQuickAction, showToast],
  );

  const armConfirm = (kind: "signout" | "shutdown" | "restart") => {
    if (confirmAction === kind) {
      setConfirmAction(null);
      if (confirmTimerRef.current !== null) {
        window.clearTimeout(confirmTimerRef.current);
        confirmTimerRef.current = null;
      }
      runQuickAction(kind);
      return;
    }
    setConfirmAction(kind);
    if (confirmTimerRef.current !== null) window.clearTimeout(confirmTimerRef.current);
    confirmTimerRef.current = window.setTimeout(() => {
      confirmTimerRef.current = null;
      setConfirmAction(null);
    }, 4000);
  };

  const startFolderRename = useCallback((folderId: string, currentName: string) => {
    setOpenFolderId(folderId);
    setOpenCategoryId(null);
    setEditingFolderId(folderId);
    setFolderNameDraft(currentName);
    setCtxMenu(null);
    window.requestAnimationFrame(() => {
      folderInputRef.current?.focus();
      folderInputRef.current?.select();
    });
  }, []);

  const commitFolderRename = useCallback(() => {
    if (!editingFolderId) return;
    const trimmed = folderNameDraft.trim();
    const targetId = editingFolderId;
    setEditingFolderId(null);
    if (!trimmed) return;
    const cur = folders.find((f) => f.id === targetId);
    if (cur && cur.name === trimmed) return;
    commitPins(renameFolder(pins, targetId, trimmed));
  }, [editingFolderId, folderNameDraft, folders, pins, commitPins]);

  useEffect(() => {
    if (!interactive) return;

    const onKey = (event: KeyboardEvent) => {
      if (editingFolderId) {
        if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          setEditingFolderId(null);
        }
        return;
      }

      if (
        (event.ctrlKey || event.metaKey) &&
        (event.key === "f" ||
          event.key === "F" ||
          event.key === "k" ||
          event.key === "K" ||
          event.key.toLowerCase() === "а" ||
          event.key.toLowerCase() === "л")
      ) {
        event.preventDefault();
        setCtxMenu(null);
        setOpenFolderId(null);
        setOpenCategoryId(null);
        setFooterMenu(null);
        setViewMenuOpen(false);
        setSubView("main");
        setSearchMode(true);
        focusSearchInput();
        return;
      }

      if (event.key === "Escape") {
        if (ctxMenu) {
          event.preventDefault();
          event.stopPropagation();
          setCtxMenu(null);
          return;
        }
        if (viewMenuOpen) {
          event.preventDefault();
          event.stopPropagation();
          setViewMenuOpen(false);
          return;
        }
        if (footerMenu) {
          event.preventDefault();
          event.stopPropagation();
          setFooterMenu(null);
          return;
        }
        if (openFolder) {
          event.preventDefault();
          event.stopPropagation();
          setOpenFolderId(null);
          return;
        }
        if (openCategory) {
          event.preventDefault();
          event.stopPropagation();
          setOpenCategoryId(null);
          return;
        }
        if (searchMode || search.length > 0) {
          event.preventDefault();
          event.stopPropagation();
          setSearch("");
          setSearchMode(false);
          inputRef.current?.blur();
          return;
        }
        if (subView === "recommended") {
          event.preventDefault();
          event.stopPropagation();
          setSubView("main");
          return;
        }
        onClose?.();
        return;
      }

      if (searchActive) {
        if (event.key === "ArrowDown") {
          event.preventDefault();
          if (filteredApps.length > 0) {
            setSelectedIdx((cur) => (cur + 1) % filteredApps.length);
          }
          return;
        }
        if (event.key === "ArrowUp") {
          event.preventDefault();
          if (filteredApps.length > 0) {
            setSelectedIdx((cur) => (cur - 1 + filteredApps.length) % filteredApps.length);
          }
          return;
        }
        if (event.key === "Enter" && selectedApp) {
          event.preventDefault();
          const asAdmin = event.ctrlKey && event.shiftKey && selectedApp.canRunAsAdmin;
          runLaunch(selectedApp.id, asAdmin);
          return;
        }
      }

      if (event.key === "Backspace" && searchMode && search.length === 0) {
        event.preventDefault();
        setSearchMode(false);
        inputRef.current?.blur();
        return;
      }

      if (event.ctrlKey || event.altKey || event.metaKey) return;
      if (document.activeElement === inputRef.current) return;
      if (event.key.length === 1 && event.key !== " ") {
        event.preventDefault();
        setCtxMenu(null);
        setOpenFolderId(null);
        setOpenCategoryId(null);
        setFooterMenu(null);
        setViewMenuOpen(false);
        setSubView("main");
        setSearchMode(true);
        setSearch((prev) => prev + event.key);
        focusSearchInput();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [
    interactive,
    editingFolderId,
    ctxMenu,
    viewMenuOpen,
    footerMenu,
    openFolder,
    openCategory,
    subView,
    search,
    searchMode,
    searchActive,
    filteredApps.length,
    selectedApp,
    focusSearchInput,
    runLaunch,
    onClose,
  ]);

  // Pointer drag-and-drop for pinned grid
  useEffect(() => {
    if (!dragState) return;

    const findHit = (
      clientX: number,
      clientY: number,
      fromIndex: number,
    ): { targetIndex: number | null; mode: "move" | "combine" | null } => {
      const draggedPin = pins[fromIndex];
      for (let i = 0; i < visiblePinned.length; i += 1) {
        const el = pinTileRefs.current[i];
        if (!el) continue;
        const rect = el.getBoundingClientRect();
        if (
          clientX >= rect.left &&
          clientX <= rect.right &&
          clientY >= rect.top &&
          clientY <= rect.bottom
        ) {
          const pinIdx = visiblePinned[i].pinIndex;
          if (pinIdx === fromIndex) return { targetIndex: null, mode: null };
          const targetPin = pins[pinIdx];
          const relX = rect.width > 0 ? (clientX - rect.left) / rect.width : 0.5;
          const canCombine =
            draggedPin?.kind === "app" &&
            (targetPin?.kind === "folder" || (relX >= 0.28 && relX <= 0.72));
          return {
            targetIndex: pinIdx,
            mode: canCombine ? "combine" : "move",
          };
        }
      }
      return { targetIndex: null, mode: null };
    };

    const onMove = (event: PointerEvent) => {
      setDragState((cur) => {
        if (!cur) return null;
        const dist = Math.hypot(event.clientX - cur.startX, event.clientY - cur.startY);
        const active = cur.active || dist >= 6;
        if (!active) {
          return { ...cur, x: event.clientX, y: event.clientY };
        }
        const hit = findHit(event.clientX, event.clientY, cur.fromIndex);
        return {
          ...cur,
          active: true,
          x: event.clientX,
          y: event.clientY,
          targetIndex: hit.targetIndex,
          mode: hit.mode,
        };
      });
    };

    const onUp = () => {
      setDragState((cur) => {
        if (cur?.active) {
          suppressClickRef.current = true;
          window.setTimeout(() => {
            suppressClickRef.current = false;
          }, 80);
          if (cur.targetIndex !== null) {
            if (cur.mode === "combine") {
              commitPins(combineIntoFolder(pins, cur.fromIndex, cur.targetIndex));
            } else if (cur.mode === "move") {
              commitPins(movePin(pins, cur.fromIndex, cur.targetIndex));
            }
          }
        }
        return null;
      });
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp, { once: true });
    window.addEventListener("pointercancel", onUp, { once: true });
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
    };
  }, [dragState !== null, pins, visiblePinned, commitPins]);

  const openContextMenu = (
    event: ReactMouseEvent<HTMLElement>,
    target: ContextTarget,
  ) => {
    if (!interactive) return;
    event.preventDefault();
    event.stopPropagation();
    setViewMenuOpen(false);
    setFooterMenu(null);
    const box = upperRef.current?.getBoundingClientRect();
    const menuW = 228;
    const menuH = 260;
    let x = 16;
    let y = 16;
    if (box) {
      x = Math.max(8, Math.min(event.clientX - box.left, box.width - menuW - 8));
      y = Math.max(8, Math.min(event.clientY - box.top, box.height - menuH - 8));
    }
    setCtxMenu({ x, y, target });
  };

  const beginPinPointerDown = (
    event: ReactPointerEvent<HTMLButtonElement>,
    pinIndex: number,
    label: string,
    icon: string,
  ) => {
    if (!interactive || event.button !== 0) return;
    setDragState({
      fromIndex: pinIndex,
      startX: event.clientX,
      startY: event.clientY,
      x: event.clientX,
      y: event.clientY,
      active: false,
      label,
      icon,
      targetIndex: null,
      mode: null,
    });
  };

  const themeVars = deriveStartMenuThemeVars(prefs, dockPrefs, avatarColor);
  const style = {
    ...themeVars,
    "--sm-w": `${prefs.width}px`,
    "--sm-h": `${prefs.height}px`,
  } as CSSProperties;

  const dragGhostPos = (() => {
    if (!dragState?.active || !upperRef.current) return null;
    const rect = upperRef.current.getBoundingClientRect();
    return {
      left: dragState.x - rect.left + 10,
      top: dragState.y - rect.top + 10,
    };
  })();

  const loadingCatalog = interactive && catalog !== null && !catalog.loaded && apps.length === 0;

  return (
    <div
      className={`sm-shell${prefs.blur ? " is-blur" : ""}${interactive ? "" : " is-preview"}`}
      style={style}
      onClick={() => {
        if (viewMenuOpen) setViewMenuOpen(false);
        if (footerMenu) setFooterMenu(null);
        if (ctxMenu) setCtxMenu(null);
      }}
    >
      <div ref={upperRef} className="sm-upper-clip">
        <div ref={scrollRef} className="sm-scroll">
          {searchOpen ? (
            <div className="sm-search-wrap" onClick={(event) => event.stopPropagation()}>
              <span className="sm-search-icon">
                <SearchGlyph />
              </span>
              <input
                ref={inputRef}
                type="text"
                className="sm-search-input"
                placeholder="Поиск приложений..."
                value={search}
                onChange={(event) => {
                  setSearch(event.target.value);
                  if (event.target.value) setSearchMode(true);
                }}
                spellCheck={false}
              />
              {search || searchMode ? (
                <button
                  type="button"
                  className="sm-search-clear"
                  aria-label="Закрыть поиск"
                  onClick={() => {
                    setSearch("");
                    setSearchMode(false);
                    inputRef.current?.blur();
                  }}
                >
                  ×
                </button>
              ) : null}
            </div>
          ) : null}

          {searchActive ? (
            <section className="sm-section sm-search-view">
              <div className="sm-search-bar-row">
                <button
                  type="button"
                  className="sm-search-back"
                  title="Назад в Пуск"
                  aria-label="Назад в Пуск"
                  onClick={() => {
                    setSearch("");
                    setSearchMode(false);
                    inputRef.current?.blur();
                  }}
                >
                  <ChevronLeftGlyph />
                </button>
                <span className="sm-search-chip">Приложения</span>
                <span className="sm-count">{filteredApps.length}</span>
              </div>

              {filteredApps.length === 0 ? (
                <div className="sm-search-empty">
                  <p className="sm-empty">Ничего не найдено по запросу «{search.trim()}»</p>
                  <small>Нажмите Esc, чтобы вернуться</small>
                </div>
              ) : (
                <div className="sm-search-split">
                  <div className="sm-search-list">
                    <div className="sm-search-col-title">Лучшее совпадение</div>
                    <button
                      ref={(el) => {
                        searchRowRefs.current[0] = el;
                      }}
                      type="button"
                      className={`sm-search-row is-best${clampedIdx === 0 ? " is-selected" : ""}`}
                      onMouseEnter={() => setSelectedIdx(0)}
                      onClick={() => runLaunch(filteredApps[0].id, false)}
                      onContextMenu={(e) =>
                        openContextMenu(e, { kind: "app", app: filteredApps[0] })
                      }
                    >
                      <span className="sm-search-indicator" aria-hidden="true" />
                      <span className="flex size-8 shrink-0 items-center justify-center">
                        <AppIcon icon={filteredApps[0].icon} name={filteredApps[0].name} />
                      </span>
                      <span className="sm-search-row-text">
                        <b>{filteredApps[0].name}</b>
                        <small>{filteredApps[0].category || "Приложение"}</small>
                      </span>
                    </button>

                    {filteredApps.length > 1 ? (
                      <>
                        <div className="sm-search-col-title sm-search-col-gap">Приложения</div>
                        <div className="sm-search-rest">
                          {filteredApps.slice(1).map((item, offset) => {
                            const idx = offset + 1;
                            return (
                              <button
                                key={item.id}
                                ref={(el) => {
                                  searchRowRefs.current[idx] = el;
                                }}
                                type="button"
                                className={`sm-search-row${clampedIdx === idx ? " is-selected" : ""}`}
                                onMouseEnter={() => setSelectedIdx(idx)}
                                onClick={() => runLaunch(item.id, false)}
                                onContextMenu={(e) =>
                                  openContextMenu(e, { kind: "app", app: item })
                                }
                              >
                                <span className="sm-search-indicator" aria-hidden="true" />
                                <span className="flex size-6 shrink-0 items-center justify-center">
                                  <AppIcon icon={item.icon} name={item.name} small />
                                </span>
                                <span className="sm-search-row-text">
                                  <b>{item.name}</b>
                                </span>
                              </button>
                            );
                          })}
                        </div>
                      </>
                    ) : null}
                  </div>

                  {selectedApp ? (
                    <aside className="sm-search-detail">
                      <div className="sm-search-detail-hero">
                        <div className="mb-1 flex size-[52px] items-center justify-center">
                          <AppIcon icon={selectedApp.icon} name={selectedApp.name} />
                        </div>
                        <div className="sm-search-detail-title">{selectedApp.name}</div>
                        <div className="sm-search-detail-sub">
                          {selectedApp.category || "Приложение"}
                        </div>
                        <button
                          type="button"
                          className="sm-search-open-btn"
                          onClick={() => runLaunch(selectedApp.id, false)}
                        >
                          <span>Открыть</span>
                          <kbd>Enter</kbd>
                        </button>
                      </div>
                      <div className="sm-search-detail-actions">
                        {selectedApp.canRunAsAdmin ? (
                          <button
                            type="button"
                            className="sm-search-action-row"
                            onClick={() => runLaunch(selectedApp.id, true)}
                          >
                            Запуск от имени администратора
                          </button>
                        ) : null}
                        {selectedApp.canOpenLocation ? (
                          <button
                            type="button"
                            className="sm-search-action-row"
                            onClick={() => runOpenLocation(selectedApp.id)}
                          >
                            Открыть расположение файла
                          </button>
                        ) : null}
                        {(() => {
                          const pinned = isAppPinned(pins, selectedApp.id);
                          return (
                            <button
                              type="button"
                              className="sm-search-action-row"
                              onClick={() =>
                                commitPins(
                                  pinned
                                    ? unpinApp(pins, selectedApp.id)
                                    : pinApp(pins, selectedApp.id),
                                  pinned ? "Откреплено" : "Закреплено в Пуск",
                                )
                              }
                            >
                              {pinned
                                ? "Открепить от начального экрана"
                                : "Закрепить на начальном экране"}
                            </button>
                          );
                        })()}
                      </div>
                    </aside>
                  ) : null}
                </div>
              )}
            </section>
          ) : subView === "recommended" ? (
            <section className="sm-section">
              <div className="sm-section-head">
                <div className="sm-head-left">
                  <button
                    type="button"
                    className="sm-pill"
                    onClick={() => setSubView("main")}
                  >
                    <ChevronLeftGlyph />
                    <span>Назад</span>
                  </button>
                  <h2 className="sm-title">Рекомендуемые</h2>
                </div>
              </div>
              {recent.length === 0 ? (
                <p className="sm-empty">Пока нет недавних файлов и приложений</p>
              ) : (
                <div className="sm-rec-list">
                  {recent.map((item) => (
                    <button
                      key={item.id}
                      type="button"
                      className="sm-rec-row"
                      onClick={() => runLaunch(item.id, false)}
                    >
                      <span
                        className="flex shrink-0 items-center justify-center"
                        style={{
                          width: "var(--sm-icon-sm, 27px)",
                          height: "var(--sm-icon-sm, 27px)",
                        }}
                      >
                        <AppIcon icon={item.icon} name={item.name} small />
                      </span>
                      <span className="sm-rec-meta">
                        <b>{item.name}</b>
                        <small>{item.detail}</small>
                      </span>
                    </button>
                  ))}
                </div>
              )}
            </section>
          ) : loadingCatalog ? (
            <section className="sm-section">
              <div className="flex h-[280px] items-center justify-center text-[13px] text-[var(--sm-muted)]">
                Загрузка приложений…
              </div>
            </section>
          ) : (
            <>
              <section className="sm-section">
                <div className="sm-section-head">
                  <div className="sm-head-left">
                    <h2 className="sm-title">Закреплено</h2>
                    {resolvedPins.length > prefs.pinnedCols * prefs.collapsedRows ? (
                      <button
                        type="button"
                        className="sm-pill"
                        onClick={(event) => {
                          event.stopPropagation();
                          setExpanded((prev) => !prev);
                        }}
                      >
                        <span>{expanded ? "Меньше" : "Ещё"}</span>
                        <ChevronUpDownGlyph down={!expanded} />
                      </button>
                    ) : null}
                  </div>

                  {prefs.showRecommended || prefs.showViewSwitch ? (
                    <div
                      className="sm-seg-wrap"
                      onClick={(event) => event.stopPropagation()}
                    >
                      <div className="sm-seg-pill">
                        {prefs.showRecommended ? (
                          <button
                            type="button"
                            className="sm-seg-btn"
                            onClick={() => {
                              setViewMenuOpen(false);
                              setSubView("recommended");
                            }}
                          >
                            <span>Рекомендуемые</span>
                            <ChevronRightGlyph />
                          </button>
                        ) : null}
                        {prefs.showRecommended && prefs.showViewSwitch ? (
                          <i className="sm-seg-sep" aria-hidden="true" />
                        ) : null}
                        {prefs.showViewSwitch ? (
                          <button
                            type="button"
                            className={`sm-seg-btn${viewMenuOpen ? " is-open" : ""}`}
                            onClick={() => setViewMenuOpen((open) => !open)}
                          >
                            <span>Вид</span>
                            <ChevronUpDownGlyph down />
                          </button>
                        ) : null}
                      </div>

                      {viewMenuOpen && prefs.showViewSwitch ? (
                        <div className="sm-dropdown" role="menu">
                          {(
                            [
                              { id: "categories", label: "Категории" },
                              { id: "grid", label: "Сетка" },
                              { id: "list", label: "Список" },
                            ] as const
                          ).map((opt) => (
                            <button
                              key={opt.id}
                              type="button"
                              role="menuitemradio"
                              aria-checked={viewMode === opt.id}
                              className={`sm-dropdown-item${viewMode === opt.id ? " is-active" : ""}`}
                              onClick={() => {
                                setViewMode(opt.id);
                                setViewMenuOpen(false);
                                onChangeAllView?.(opt.id);
                              }}
                            >
                              <span className="sm-dropdown-dot" aria-hidden="true" />
                              <span>{opt.label}</span>
                            </button>
                          ))}
                          {onChangeIconSize ? (
                            <>
                              <div className="my-1 h-px bg-[var(--sm-border-soft)]" />
                              <div
                                className="flex items-center justify-between gap-2 px-2 py-1"
                                onClick={(event) => event.stopPropagation()}
                              >
                                <span className="whitespace-nowrap text-[11.5px] text-[var(--sm-muted)]">
                                  Иконки
                                </span>
                                <div className="flex items-center gap-1">
                                  <button
                                    type="button"
                                    aria-label="Уменьшить иконки"
                                    disabled={prefs.iconSize <= 20}
                                    onClick={() =>
                                      onChangeIconSize(Math.max(20, prefs.iconSize - 2))
                                    }
                                    className="inline-flex size-6 items-center justify-center rounded-md border border-[var(--sm-border-soft)] bg-transparent text-[13px] text-[var(--sm-ink)] transition-colors enabled:hover:bg-[var(--sm-hover)]"
                                  >
                                    −
                                  </button>
                                  <span className="min-w-[34px] whitespace-nowrap text-center font-mono text-[11px] text-[var(--sm-ink)]">
                                    {prefs.iconSize}px
                                  </span>
                                  <button
                                    type="button"
                                    aria-label="Увеличить иконки"
                                    disabled={prefs.iconSize >= 52}
                                    onClick={() =>
                                      onChangeIconSize(Math.min(52, prefs.iconSize + 2))
                                    }
                                    className="inline-flex size-6 items-center justify-center rounded-md border border-[var(--sm-border-soft)] bg-transparent text-[13px] text-[var(--sm-ink)] transition-colors enabled:hover:bg-[var(--sm-hover)]"
                                  >
                                    +
                                  </button>
                                </div>
                              </div>
                            </>
                          ) : null}
                        </div>
                      ) : null}
                    </div>
                  ) : null}
                </div>

                {visiblePinned.length === 0 ? (
                  <p className="sm-empty">
                    Закреплённых приложений пока нет — нажмите ПКМ на любом приложении ниже, чтобы закрепить
                  </p>
                ) : (
                  <div className="sm-pinned-grid">
                    {visiblePinned.map((entry, tileIdx) => {
                      const isDragging =
                        dragState?.active && dragState.fromIndex === entry.pinIndex;
                      const isDropMove =
                        dragState?.active &&
                        dragState.targetIndex === entry.pinIndex &&
                        dragState.mode === "move";
                      const isDropCombine =
                        dragState?.active &&
                        dragState.targetIndex === entry.pinIndex &&
                        dragState.mode === "combine";
                      const dragHighlightClass = isDragging
                        ? " opacity-40 scale-95"
                        : isDropCombine
                          ? " ring-2 ring-[var(--sm-accent)] bg-[var(--sm-active)] scale-[1.03]"
                          : isDropMove
                            ? " ring-1 ring-[var(--sm-accent)] bg-[var(--sm-hover)]"
                            : "";

                      if (entry.pin.kind === "folder") {
                        const folderPin = entry.pin;
                        const children = entry.children ?? [];
                        const firstIcon = children[0]?.icon ?? "";
                        return (
                          <button
                            key={folderPin.id}
                            ref={(el) => {
                              pinTileRefs.current[tileIdx] = el;
                            }}
                            type="button"
                            className={`sm-app-tile${dragHighlightClass}`}
                            onPointerDown={(e) =>
                              beginPinPointerDown(
                                e,
                                entry.pinIndex,
                                folderPin.name,
                                firstIcon,
                              )
                            }
                            onClick={() => {
                              if (suppressClickRef.current || !interactive) return;
                              setCtxMenu(null);
                              setViewMenuOpen(false);
                              setFooterMenu(null);
                              setOpenCategoryId(null);
                              setEditingFolderId(null);
                              setOpenFolderId(folderPin.id);
                            }}
                            onContextMenu={(e) =>
                              openContextMenu(e, {
                                kind: "folder",
                                folderId: folderPin.id,
                                folderName: folderPin.name,
                                pinIndex: entry.pinIndex,
                              })
                            }
                          >
                            <span className="sm-folder-icon">
                              {children.slice(0, 4).map((child) => (
                                <span
                                  key={child.id}
                                  className="flex h-full w-full items-center justify-center overflow-hidden"
                                >
                                  <AppIcon icon={child.icon} name={child.name} tiny />
                                </span>
                              ))}
                            </span>
                            <span className="sm-app-label">{folderPin.name}</span>
                          </button>
                        );
                      }

                      const app = entry.app!;
                      return (
                        <button
                          key={app.id}
                          ref={(el) => {
                            pinTileRefs.current[tileIdx] = el;
                          }}
                          type="button"
                          className={`sm-app-tile${dragHighlightClass}`}
                          onPointerDown={(e) =>
                            beginPinPointerDown(e, entry.pinIndex, app.name, app.icon)
                          }
                          onClick={() => {
                            if (suppressClickRef.current) return;
                            runLaunch(app.id, false);
                          }}
                          onContextMenu={(e) =>
                            openContextMenu(e, {
                              kind: "pinned-app",
                              app,
                              pinIndex: entry.pinIndex,
                            })
                          }
                        >
                          <span className="sm-app-icon-wrap">
                            <AppIcon icon={app.icon} name={app.name} />
                          </span>
                          <span className="sm-app-label">{app.name}</span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </section>

              {prefs.showAllSection ? (
                <section className="sm-all-section">
                  <div className="sm-section-head sm-all-head">
                    <h2 className="sm-title">Все</h2>
                  </div>

                  {viewMode === "categories" ? (
                    <div className="sm-cat-grid">
                      {categories.map((category) => {
                        const primary = category.items.slice(0, 3);
                        const fourth = category.items.length === 4 ? category.items[3] : null;
                        const cluster =
                          category.items.length > 4 ? category.items.slice(3, 7) : [];
                        return (
                          <div key={category.id} className="sm-cat-wrap">
                            <div
                              className="sm-cat-card"
                              onClick={() => {
                                if (interactive) {
                                  setCtxMenu(null);
                                  setOpenFolderId(null);
                                  setOpenCategoryId(category.id);
                                }
                              }}
                            >
                              {primary.map((app) => (
                                <button
                                  key={app.id}
                                  type="button"
                                  className="sm-cat-slot"
                                  title={app.name}
                                  onClick={(event) => {
                                    event.stopPropagation();
                                    runLaunch(app.id, false);
                                  }}
                                  onContextMenu={(e) =>
                                    openContextMenu(e, { kind: "app", app })
                                  }
                                >
                                  <AppIcon icon={app.icon} name={app.name} />
                                </button>
                              ))}
                              {fourth ? (
                                <button
                                  type="button"
                                  className="sm-cat-slot"
                                  title={fourth.name}
                                  onClick={(event) => {
                                    event.stopPropagation();
                                    runLaunch(fourth.id, false);
                                  }}
                                  onContextMenu={(e) =>
                                    openContextMenu(e, { kind: "app", app: fourth })
                                  }
                                >
                                  <AppIcon icon={fourth.icon} name={fourth.name} />
                                </button>
                              ) : cluster.length > 0 ? (
                                <button
                                  type="button"
                                  className="sm-cat-mini"
                                  title={`Открыть «${category.name}»`}
                                  onClick={(event) => {
                                    event.stopPropagation();
                                    if (interactive) {
                                      setCtxMenu(null);
                                      setOpenFolderId(null);
                                      setOpenCategoryId(category.id);
                                    }
                                  }}
                                >
                                  {cluster.map((mini) => (
                                    <span
                                      key={mini.id}
                                      className="flex h-full w-full items-center justify-center overflow-hidden"
                                    >
                                      <AppIcon icon={mini.icon} name={mini.name} tiny />
                                    </span>
                                  ))}
                                </button>
                              ) : (
                                <span />
                              )}
                            </div>
                            <span className="sm-cat-label">{category.name}</span>
                          </div>
                        );
                      })}
                    </div>
                  ) : viewMode === "grid" ? (
                    <div className="sm-pinned-grid">
                      {apps.map((item) => (
                        <button
                          key={item.id}
                          type="button"
                          className="sm-app-tile"
                          onClick={() => runLaunch(item.id, false)}
                          onContextMenu={(e) =>
                            openContextMenu(e, { kind: "app", app: item })
                          }
                        >
                          <span className="sm-app-icon-wrap">
                            <AppIcon icon={item.icon} name={item.name} />
                          </span>
                          <span className="sm-app-label">{item.name}</span>
                        </button>
                      ))}
                    </div>
                  ) : (
                    <div className="sm-list-grid">
                      {apps.map((item) => (
                        <button
                          key={item.id}
                          type="button"
                          className="sm-list-row"
                          onClick={() => runLaunch(item.id, false)}
                          onContextMenu={(e) =>
                            openContextMenu(e, { kind: "app", app: item })
                          }
                        >
                          <span
                            className="flex shrink-0 items-center justify-center"
                            style={{
                              width: "var(--sm-icon-sm, 27px)",
                              height: "var(--sm-icon-sm, 27px)",
                            }}
                          >
                            <AppIcon icon={item.icon} name={item.name} small />
                          </span>
                          <span className="sm-list-name">{item.name}</span>
                          {item.category ? (
                            <span className="sm-list-cat">{item.category}</span>
                          ) : null}
                        </button>
                      ))}
                    </div>
                  )}
                </section>
              ) : null}
            </>
          )}
        </div>

        {openFolder || openCategory ? (
          <div
            className="sm-overlay-backdrop"
            onClick={() => {
              if (editingFolderId) commitFolderRename();
              setOpenFolderId(null);
              setOpenCategoryId(null);
            }}
          >
            <div className="sm-overlay-card" onClick={(event) => event.stopPropagation()}>
              <div className="sm-overlay-head">
                {openFolder && editingFolderId === openFolder.id ? (
                  <input
                    ref={folderInputRef}
                    type="text"
                    value={folderNameDraft}
                    maxLength={40}
                    spellCheck={false}
                    onChange={(event) => setFolderNameDraft(event.target.value)}
                    onBlur={commitFolderRename}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") {
                        event.preventDefault();
                        commitFolderRename();
                      } else if (event.key === "Escape") {
                        event.preventDefault();
                        event.stopPropagation();
                        setEditingFolderId(null);
                      }
                    }}
                    className="mr-2 min-w-0 flex-1 rounded-lg border border-[var(--sm-border)] bg-[var(--sm-pill-bg)] px-2.5 py-1 text-[13.5px] font-semibold text-[var(--sm-ink)] outline-none focus:border-[var(--sm-accent)]"
                  />
                ) : openFolder ? (
                  <button
                    type="button"
                    title="Переименовать папку"
                    onClick={() => startFolderRename(openFolder.id, openFolder.name)}
                    className="group flex min-w-0 items-center gap-1.5 rounded-lg border-0 bg-transparent px-1 py-0.5 text-left text-[14px] font-semibold text-[var(--sm-ink)] transition-colors hover:bg-[var(--sm-hover)]"
                  >
                    <span className="truncate">{openFolder.name}</span>
                    <span className="text-[11px] font-normal text-[var(--sm-faint)] opacity-0 transition-opacity group-hover:opacity-100">
                      ✎
                    </span>
                  </button>
                ) : (
                  <h3>{openCategory?.name}</h3>
                )}
                <button
                  type="button"
                  className="sm-overlay-close"
                  aria-label="Закрыть"
                  onClick={() => {
                    if (editingFolderId) commitFolderRename();
                    setOpenFolderId(null);
                    setOpenCategoryId(null);
                  }}
                >
                  ×
                </button>
              </div>
              <div className="sm-overlay-grid">
                {(openFolder
                  ? openFolder.appIds
                      .map((id) => appsById.get(id))
                      .filter((item): item is StartMenuApp => Boolean(item))
                  : openCategory?.items ?? []
                ).map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    className="sm-app-tile"
                    onClick={() => {
                      setOpenFolderId(null);
                      setOpenCategoryId(null);
                      runLaunch(item.id, false);
                    }}
                    onContextMenu={(e) =>
                      openContextMenu(
                        e,
                        openFolder
                          ? { kind: "folder-app", app: item, folderId: openFolder.id }
                          : { kind: "app", app: item },
                      )
                    }
                  >
                    <span className="sm-app-icon-wrap">
                      <AppIcon icon={item.icon} name={item.name} />
                    </span>
                    <span className="sm-app-label">{item.name}</span>
                  </button>
                ))}
              </div>
            </div>
          </div>
        ) : null}

        {ctxMenu ? (
          <div
            role="menu"
            onClick={(e) => e.stopPropagation()}
            onContextMenu={(e) => {
              e.preventDefault();
              e.stopPropagation();
            }}
            style={{ left: ctxMenu.x, top: ctxMenu.y }}
            className="absolute z-40 flex w-[228px] flex-col gap-0.5 rounded-[14px] border border-[var(--sm-border)] bg-[var(--sm-popover-bg)] p-1.5 shadow-[0_14px_36px_rgba(0,0,0,0.48)] backdrop-blur-[22px]"
          >
            {ctxMenu.target.kind === "folder" ? (
              <>
                <CtxButton
                  label="Открыть"
                  onClick={() => {
                    const id = (ctxMenu.target as { folderId: string }).folderId;
                    setCtxMenu(null);
                    setOpenFolderId(id);
                  }}
                />
                <CtxButton
                  label="Переименовать"
                  onClick={() => {
                    const t = ctxMenu.target as { folderId: string; folderName: string };
                    startFolderRename(t.folderId, t.folderName);
                  }}
                />
                <CtxButton
                  label="Расформировать папку"
                  onClick={() => {
                    const id = (ctxMenu.target as { folderId: string }).folderId;
                    setCtxMenu(null);
                    commitPins(ungroupFolder(pins, id), "Папка расформирована");
                  }}
                />
                <CtxButton
                  label="Удалить папку"
                  danger
                  onClick={() => {
                    const id = (ctxMenu.target as { folderId: string }).folderId;
                    setCtxMenu(null);
                    commitPins(deleteFolder(pins, id), "Папка удалена");
                  }}
                />
              </>
            ) : (
              (() => {
                const t = ctxMenu.target;
                const app = t.app;
                const pinned = isAppPinned(pins, app.id);
                return (
                  <>
                    <CtxButton
                      label="Открыть"
                      onClick={() => runLaunch(app.id, false)}
                    />
                    {app.canRunAsAdmin ? (
                      <CtxButton
                        label="Запуск от имени администратора"
                        onClick={() => runLaunch(app.id, true)}
                      />
                    ) : null}
                    {app.canOpenLocation ? (
                      <CtxButton
                        label="Открыть расположение файла"
                        onClick={() => runOpenLocation(app.id)}
                      />
                    ) : null}
                    <div className="my-0.5 h-px bg-[var(--sm-border-soft)]" />
                    <CtxButton
                      label={pinned ? "Открепить" : "Закрепить в Пуск"}
                      onClick={() => {
                        setCtxMenu(null);
                        commitPins(
                          pinned ? unpinApp(pins, app.id) : pinApp(pins, app.id),
                          pinned ? "Откреплено" : "Закреплено в Пуск",
                        );
                      }}
                    />
                    {t.kind === "pinned-app" ? (
                      <>
                        {t.pinIndex > 0 ? (
                          <CtxButton
                            label="Переместить влево"
                            onClick={() => {
                              setCtxMenu(null);
                              commitPins(movePin(pins, t.pinIndex, t.pinIndex - 1));
                            }}
                          />
                        ) : null}
                        {t.pinIndex < pins.length - 1 ? (
                          <CtxButton
                            label="Переместить вправо"
                            onClick={() => {
                              setCtxMenu(null);
                              commitPins(movePin(pins, t.pinIndex, t.pinIndex + 1));
                            }}
                          />
                        ) : null}
                        <CtxButton
                          label="Создать папку"
                          onClick={() => {
                            setCtxMenu(null);
                            commitPins(createFolderWithApp(pins, app.id), "Папка создана");
                          }}
                        />
                        {folders.map((folder) => (
                          <CtxButton
                            key={folder.id}
                            label={`В папку «${folder.name}»`}
                            onClick={() => {
                              setCtxMenu(null);
                              commitPins(moveAppToFolder(pins, app.id, folder.id));
                            }}
                          />
                        ))}
                      </>
                    ) : null}
                    {t.kind === "folder-app" ? (
                      <CtxButton
                        label="Вынести из папки"
                        onClick={() => {
                          setCtxMenu(null);
                          commitPins(removeAppFromFolder(pins, t.folderId, app.id));
                        }}
                      />
                    ) : null}
                  </>
                );
              })()
            )}
          </div>
        ) : null}

        {dragGhostPos && dragState?.active ? (
          <div
            style={{ left: dragGhostPos.left, top: dragGhostPos.top }}
            className="pointer-events-none absolute z-50 flex max-w-[180px] items-center gap-2 rounded-full border border-[var(--sm-border)] bg-[var(--sm-popover-bg)] px-2.5 py-1 text-[11.5px] text-[var(--sm-ink)] shadow-[0_8px_24px_rgba(0,0,0,0.45)] backdrop-blur-md"
          >
            <span className="flex size-4 shrink-0 items-center justify-center">
              <AppIcon icon={dragState.icon} name={dragState.label} tiny />
            </span>
            <span className="truncate">{dragState.label}</span>
          </div>
        ) : null}

        {toast ? <div className="sm-toast">{toast}</div> : null}
      </div>

      <footer className="sm-footer">
        <div className="sm-footer-anchor" onClick={(event) => event.stopPropagation()}>
          <button
            type="button"
            className={`sm-profile-pill${footerMenu === "account" ? " is-open" : ""}`}
            onClick={() =>
              setFooterMenu((cur) => (cur === "account" ? null : "account"))
            }
          >
            <ProfileAvatar src={avatarSrc} initial={initial} />
            <span className="sm-profile-name">{displayName}</span>
          </button>

          {footerMenu === "account" ? (
            <div className="sm-popover is-left" role="menu">
              <div className="sm-popover-head">
                <ProfileAvatar src={avatarSrc} initial={initial} small />
                <div>
                  <b>{displayName}</b>
                  <small>Учётная запись Windows</small>
                </div>
              </div>
              <button
                type="button"
                className="sm-popover-item"
                onClick={() => runQuickAction("lock")}
              >
                Блокировать
              </button>
              <button
                type="button"
                className={`sm-popover-item${confirmAction === "signout" ? " font-medium text-[var(--sm-accent)]" : ""}`}
                onClick={() => armConfirm("signout")}
              >
                {confirmAction === "signout"
                  ? "Нажмите ещё раз для выхода"
                  : "Выйти"}
              </button>
              <button
                type="button"
                className="sm-popover-item"
                onClick={() => runQuickAction("account-settings")}
              >
                Параметры аккаунта
              </button>
            </div>
          ) : null}
        </div>

        <div className="sm-footer-right" onClick={(event) => event.stopPropagation()}>
          {prefs.quickDownloads ||
          prefs.quickSettings ||
          prefs.quickExplorer ||
          prefs.quickDocuments ||
          prefs.quickPictures ? (
            <div className="sm-actions-pill">
              {prefs.quickExplorer ? (
                <button
                  type="button"
                  className="sm-action-btn"
                  title="Проводник"
                  aria-label="Проводник"
                  onClick={() => runQuickAction("explorer")}
                >
                  <FolderQuickGlyph />
                </button>
              ) : null}
              {prefs.quickDocuments ? (
                <button
                  type="button"
                  className="sm-action-btn"
                  title="Документы"
                  aria-label="Документы"
                  onClick={() => runQuickAction("documents")}
                >
                  <DocQuickGlyph />
                </button>
              ) : null}
              {prefs.quickPictures ? (
                <button
                  type="button"
                  className="sm-action-btn"
                  title="Изображения"
                  aria-label="Изображения"
                  onClick={() => runQuickAction("pictures")}
                >
                  <PicturesQuickGlyph />
                </button>
              ) : null}
              {prefs.quickDownloads ? (
                <button
                  type="button"
                  className="sm-action-btn"
                  title="Загрузки"
                  aria-label="Загрузки"
                  onClick={() => runQuickAction("downloads")}
                >
                  <DownloadQuickGlyph />
                </button>
              ) : null}
              {prefs.quickSettings ? (
                <button
                  type="button"
                  className="sm-action-btn"
                  title="Параметры"
                  aria-label="Параметры"
                  onClick={() => runQuickAction("settings")}
                >
                  <GearQuickGlyph />
                </button>
              ) : null}
            </div>
          ) : null}

          <div className="sm-footer-anchor">
            <div className="sm-power-outer">
              <button
                type="button"
                className={`sm-power-inner${footerMenu === "power" ? " is-open" : ""}`}
                title="Питание"
                aria-label="Питание"
                onClick={() =>
                  setFooterMenu((cur) => (cur === "power" ? null : "power"))
                }
              >
                <PowerQuickGlyph />
              </button>
            </div>

            {footerMenu === "power" ? (
              <div className="sm-popover is-right" role="menu">
                <button
                  type="button"
                  className="sm-popover-item"
                  onClick={() => runQuickAction("sleep")}
                >
                  Спящий режим
                </button>
                <button
                  type="button"
                  className={`sm-popover-item${confirmAction === "shutdown" ? " font-medium text-[var(--sm-accent)]" : ""}`}
                  onClick={() => armConfirm("shutdown")}
                >
                  {confirmAction === "shutdown"
                    ? "Нажмите ещё раз для выключения"
                    : "Завершение работы"}
                </button>
                <button
                  type="button"
                  className={`sm-popover-item${confirmAction === "restart" ? " font-medium text-[var(--sm-accent)]" : ""}`}
                  onClick={() => armConfirm("restart")}
                >
                  {confirmAction === "restart"
                    ? "Нажмите ещё раз для перезагрузки"
                    : "Перезагрузка"}
                </button>
              </div>
            ) : null}
          </div>
        </div>
      </footer>
    </div>
  );
}

function CtxButton({
  label,
  danger = false,
  onClick,
}: {
  label: string;
  danger?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`flex w-full items-center truncate rounded-lg border-0 bg-transparent px-2.5 py-1.5 text-left text-[12px] transition-colors hover:bg-[var(--sm-hover)] ${
        danger ? "text-red-400" : "text-[var(--sm-ink)]"
      }`}
    >
      <span className="truncate">{label}</span>
    </button>
  );
}

function ProfileAvatar({
  src,
  initial,
  small = false,
}: {
  src: string;
  initial: string;
  small?: boolean;
}) {
  return (
    <span className={`sm-avatar${small ? " sm-avatar-sm" : ""}`} aria-hidden="true">
      {src ? (
        <img src={src} alt="" draggable={false} className="h-full w-full object-cover" />
      ) : (
        initial
      )}
    </span>
  );
}

function AppIcon({
  icon,
  name,
  small = false,
  tiny = false,
}: {
  icon: string;
  name: string;
  small?: boolean;
  tiny?: boolean;
}) {
  if (icon) {
    return (
      <img
        src={icon}
        alt=""
        draggable={false}
        className="h-full w-full object-contain"
      />
    );
  }
  const letter = name.trim().slice(0, 1).toUpperCase() || "?";
  const textSize = tiny ? "text-[9px]" : small ? "text-[11px]" : "text-[14px]";
  const radius = tiny ? "rounded-[4px]" : small ? "rounded-[7px]" : "rounded-[10px]";
  return (
    <span
      aria-hidden="true"
      className={`flex h-full w-full items-center justify-center border border-[var(--sm-border)] bg-[var(--sm-pill-bg)] font-semibold text-[var(--sm-ink)] ${radius} ${textSize}`}
    >
      {letter}
    </span>
  );
}

function SearchGlyph() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" strokeWidth="1.45" />
      <path d="M10.4 10.4 13.8 13.8" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" />
    </svg>
  );
}

function ChevronUpDownGlyph({ down }: { down: boolean }) {
  return (
    <svg
      width="11"
      height="11"
      viewBox="0 0 16 16"
      aria-hidden="true"
      style={{ transform: down ? "rotate(180deg)" : "rotate(0deg)", transition: "transform 160ms ease" }}
    >
      <path
        d="M3.5 10 8 5.5 12.5 10"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function ChevronRightGlyph() {
  return (
    <svg width="11" height="11" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M6 3.5 10.5 8 6 12.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function ChevronLeftGlyph() {
  return (
    <svg width="11" height="11" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M10 3.5 5.5 8l4.5 4.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function DownloadQuickGlyph() {
  return (
    <svg width="17" height="17" viewBox="0 0 20 20" aria-hidden="true">
      <path d="M10 3.5v9.5m0 0-3.8-3.8M10 13l3.8-3.8" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M4.5 15.8h11" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" />
    </svg>
  );
}

function GearQuickGlyph() {
  return (
    <svg width="17" height="17" viewBox="0 0 20 20" aria-hidden="true">
      <circle cx="10" cy="10" r="2.7" fill="none" stroke="currentColor" strokeWidth="1.4" />
      <path
        d="M10 3.2v1.6m0 10.4v1.6M4.9 4.9l1.1 1.1m8 8 1.1 1.1M3.2 10h1.6m10.4 0h1.6M4.9 15.1l1.1-1.1m8-8 1.1-1.1"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.45"
        strokeLinecap="round"
      />
      <circle cx="10" cy="10" r="5.3" fill="none" stroke="currentColor" strokeWidth="1.3" strokeDasharray="2.8 2.2" />
    </svg>
  );
}

function PowerQuickGlyph() {
  return (
    <svg width="18" height="18" viewBox="0 0 20 20" aria-hidden="true">
      <path d="M10 3.5v6" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" />
      <path
        d="M6.4 5.6a5.8 5.8 0 1 0 7.2 0"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.45"
        strokeLinecap="round"
      />
    </svg>
  );
}

function FolderQuickGlyph() {
  return (
    <svg width="17" height="17" viewBox="0 0 20 20" aria-hidden="true">
      <path
        d="M3.5 6a1.5 1.5 0 0 1 1.5-1.5h3.5l1.5 1.5h5A1.5 1.5 0 0 1 16.5 7.5v7A1.5 1.5 0 0 1 15 16H5a1.5 1.5 0 0 1-1.5-1.5V6Z"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.35"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function DocQuickGlyph() {
  return (
    <svg width="17" height="17" viewBox="0 0 20 20" aria-hidden="true">
      <path
        d="M5.5 3.5h5.8l3.2 3.2v9.8a1 1 0 0 1-1 1h-8a1 1 0 0 1-1-1v-12a1 1 0 0 1 1-1Z"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.35"
        strokeLinejoin="round"
      />
      <path d="M7.5 10.5h5M7.5 13.5h3.5" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
    </svg>
  );
}

function PicturesQuickGlyph() {
  return (
    <svg width="17" height="17" viewBox="0 0 20 20" aria-hidden="true">
      <rect x="3.5" y="4.5" width="13" height="11" rx="1.8" fill="none" stroke="currentColor" strokeWidth="1.35" />
      <circle cx="7.3" cy="8.2" r="1.1" fill="currentColor" />
      <path d="M4.5 13.8 8.3 10.4l2.8 2.4 2.1-1.8 2.3 2.8" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}
