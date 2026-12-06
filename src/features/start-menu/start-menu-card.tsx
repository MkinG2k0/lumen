import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";

import type { DockPrefs, StartMenuAllView, StartMenuPrefs } from "@shared/model/types";
import {
  APP_CATEGORIES,
  PINNED_ITEMS,
  RECOMMENDED_ITEMS,
  ALL_APPS_FLAT,
  type StartAppItem,
  type StartCategory,
} from "./mock-data";
import { searchStartApps } from "./search";
import { deriveStartMenuThemeVars } from "./themes";

type Props = {
  prefs: StartMenuPrefs;
  dockPrefs?: DockPrefs | null;
  userName?: string;
  interactive?: boolean;
  previewSection?: "pinned" | "all";
  onClose?: () => void;
};

export function StartMenuCard({
  prefs,
  dockPrefs = null,
  userName = "Камал Муталимов",
  interactive = true,
  previewSection,
  onClose,
}: Props) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const toastTimerRef = useRef<number | null>(null);

  const [expanded, setExpanded] = useState(true);
  const [viewMode, setViewMode] = useState<StartMenuAllView>(prefs.allView);
  const [subView, setSubView] = useState<"main" | "recommended">("main");
  const [viewMenuOpen, setViewMenuOpen] = useState(false);
  const [openFolder, setOpenFolder] = useState<StartAppItem | null>(null);
  const [openCategory, setOpenCategory] = useState<StartCategory | null>(null);
  const [footerMenu, setFooterMenu] = useState<"account" | "power" | null>(null);
  const [search, setSearch] = useState("");
  const [searchMode, setSearchMode] = useState(false);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [toast, setToast] = useState("");

  useEffect(() => {
    setViewMode(prefs.allView);
  }, [prefs.allView]);

  useEffect(() => {
    if (!previewSection || !scrollRef.current) return;
    if (previewSection === "all") {
      scrollRef.current.scrollTop = 360;
    } else {
      scrollRef.current.scrollTop = 0;
    }
  }, [previewSection]);

  useEffect(() => {
    return () => {
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
    };
  }, []);

  const showToast = (message: string) => {
    if (!interactive) return;
    setToast(message);
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      toastTimerRef.current = null;
      setToast("");
    }, 1800);
  };

  const displayName = prefs.profileName.trim() || userName || "Пользователь";
  const initial = displayName.slice(0, 1).toUpperCase();

  const visiblePinned = useMemo(() => {
    if (expanded) return PINNED_ITEMS;
    return PINNED_ITEMS.slice(0, prefs.pinnedCols * prefs.collapsedRows);
  }, [expanded, prefs.pinnedCols, prefs.collapsedRows]);

  const filteredApps = useMemo(() => searchStartApps(search), [search]);
  const searchOpen = prefs.showSearch || searchMode || search.length > 0;
  const searchActive = search.trim().length > 0;
  const clampedIdx =
    filteredApps.length > 0 ? Math.min(selectedIdx, filteredApps.length - 1) : 0;
  const selectedApp = filteredApps[clampedIdx] ?? null;

  useEffect(() => {
    setSelectedIdx(0);
  }, [search]);

  useEffect(() => {
    if (!interactive) return;
    const focusInput = () => {
      window.requestAnimationFrame(() => {
        const el = inputRef.current;
        if (!el) return;
        el.focus();
        const len = el.value.length;
        el.setSelectionRange(len, len);
      });
    };

    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && (event.key === "f" || event.key === "F" || event.key === "k" || event.key === "K" || event.key.toLowerCase() === "а" || event.key.toLowerCase() === "л")) {
        event.preventDefault();
        setOpenFolder(null);
        setOpenCategory(null);
        setFooterMenu(null);
        setViewMenuOpen(false);
        setSubView("main");
        setSearchMode(true);
        focusInput();
        return;
      }

      if (event.key === "Escape") {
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
          setOpenFolder(null);
          return;
        }
        if (openCategory) {
          event.preventDefault();
          event.stopPropagation();
          setOpenCategory(null);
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
          showToast(`Запуск «${selectedApp.name}» — функционал подключим позже`);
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
        setOpenFolder(null);
        setOpenCategory(null);
        setFooterMenu(null);
        setViewMenuOpen(false);
        setSubView("main");
        setSearchMode(true);
        setSearch((prev) => prev + event.key);
        focusInput();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [
    interactive,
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
    onClose,
  ]);

  const themeVars = deriveStartMenuThemeVars(prefs, dockPrefs);
  const style = {
    ...themeVars,
    "--sm-w": `${prefs.width}px`,
    "--sm-h": `${prefs.height}px`,
  } as CSSProperties;

  const handlePinnedClick = (item: StartAppItem) => {
    if (!interactive) return;
    setViewMenuOpen(false);
    setFooterMenu(null);
    if (item.folderChildren && item.folderChildren.length > 0) {
      setOpenCategory(null);
      setOpenFolder(item);
      return;
    }
    showToast(`Запуск «${item.name}» — функционал подключим позже`);
  };

  const handleLaunchMock = (label: string) => {
    if (!interactive) return;
    setViewMenuOpen(false);
    setFooterMenu(null);
    showToast(`Запуск «${label}» — функционал подключим позже`);
  };

  return (
    <div
      className={`sm-shell${prefs.blur ? " is-blur" : ""}${interactive ? "" : " is-preview"}`}
      style={style}
      onClick={() => {
        if (viewMenuOpen) setViewMenuOpen(false);
        if (footerMenu) setFooterMenu(null);
      }}
    >
      <div className="sm-upper-clip">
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
                      type="button"
                      className={`sm-search-row is-best${clampedIdx === 0 ? " is-selected" : ""}`}
                      onMouseEnter={() => setSelectedIdx(0)}
                      onClick={() => handleLaunchMock(filteredApps[0].name)}
                    >
                      <span className="sm-search-indicator" aria-hidden="true" />
                      <img src={filteredApps[0].icon} alt="" draggable={false} />
                      <span className="sm-search-row-text">
                        <b>{filteredApps[0].name}</b>
                        <small>{filteredApps[0].category ?? "Приложение"}</small>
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
                                type="button"
                                className={`sm-search-row${clampedIdx === idx ? " is-selected" : ""}`}
                                onMouseEnter={() => setSelectedIdx(idx)}
                                onClick={() => handleLaunchMock(item.name)}
                              >
                                <span className="sm-search-indicator" aria-hidden="true" />
                                <img src={item.icon} alt="" draggable={false} />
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
                        <img src={selectedApp.icon} alt="" draggable={false} />
                        <div className="sm-search-detail-title">{selectedApp.name}</div>
                        <div className="sm-search-detail-sub">
                          {selectedApp.category ?? "Приложение"}
                        </div>
                        <button
                          type="button"
                          className="sm-search-open-btn"
                          onClick={() => handleLaunchMock(selectedApp.name)}
                        >
                          <span>Открыть</span>
                          <kbd>Enter</kbd>
                        </button>
                      </div>
                      <div className="sm-search-detail-actions">
                        <button
                          type="button"
                          className="sm-search-action-row"
                          onClick={() =>
                            handleLaunchMock(`${selectedApp.name} (от администратора)`)
                          }
                        >
                          Запуск от имени администратора
                        </button>
                        <button
                          type="button"
                          className="sm-search-action-row"
                          onClick={() =>
                            handleLaunchMock(`Расположение «${selectedApp.name}»`)
                          }
                        >
                          Открыть расположение файла
                        </button>
                        <button
                          type="button"
                          className="sm-search-action-row"
                          onClick={() =>
                            handleLaunchMock(`Закрепить «${selectedApp.name}»`)
                          }
                        >
                          Закрепить на начальном экране
                        </button>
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
              <div className="sm-rec-list">
                {RECOMMENDED_ITEMS.map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    className="sm-rec-row"
                    onClick={() => handleLaunchMock(item.name)}
                  >
                    <img src={item.icon} alt="" draggable={false} />
                    <span className="sm-rec-meta">
                      <b>{item.name}</b>
                      <small>{item.detail}</small>
                    </span>
                  </button>
                ))}
              </div>
            </section>
          ) : (
            <>
              <section className="sm-section">
                <div className="sm-section-head">
                  <div className="sm-head-left">
                    <h2 className="sm-title">Закреплено</h2>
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
                              }}
                            >
                              <span className="sm-dropdown-dot" aria-hidden="true" />
                              <span>{opt.label}</span>
                            </button>
                          ))}
                        </div>
                      ) : null}
                    </div>
                  ) : null}
                </div>

                <div className="sm-pinned-grid">
                  {visiblePinned.map((item) => (
                    <button
                      key={item.id}
                      type="button"
                      className="sm-app-tile"
                      onClick={() => handlePinnedClick(item)}
                    >
                      {item.folderChildren ? (
                        <span className="sm-folder-icon">
                          {item.folderChildren.slice(0, 4).map((child) => (
                            <img key={child.id} src={child.icon} alt="" draggable={false} />
                          ))}
                        </span>
                      ) : (
                        <span className="sm-app-icon-wrap">
                          <img src={item.icon} alt="" draggable={false} />
                        </span>
                      )}
                      <span className="sm-app-label">{item.name}</span>
                    </button>
                  ))}
                </div>
              </section>

              {prefs.showAllSection ? (
                <section className="sm-all-section">
                  <div className="sm-section-head sm-all-head">
                    <h2 className="sm-title">Все</h2>
                  </div>

                  {viewMode === "categories" ? (
                    <div className="sm-cat-grid">
                      {APP_CATEGORIES.map((category) => {
                        const primary = category.items.slice(0, 3);
                        const fourth = category.items.length <= 4 ? category.items[3] : null;
                        const cluster =
                          category.items.length > 4 ? category.items.slice(3, 7) : [];
                        return (
                          <div key={category.id} className="sm-cat-wrap">
                            <div
                              className="sm-cat-card"
                              onClick={() => {
                                if (interactive) {
                                  setOpenFolder(null);
                                  setOpenCategory(category);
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
                                    handleLaunchMock(app.name);
                                  }}
                                >
                                  <img src={app.icon} alt="" draggable={false} />
                                </button>
                              ))}
                              {fourth ? (
                                <button
                                  type="button"
                                  className="sm-cat-slot"
                                  title={fourth.name}
                                  onClick={(event) => {
                                    event.stopPropagation();
                                    handleLaunchMock(fourth.name);
                                  }}
                                >
                                  <img src={fourth.icon} alt="" draggable={false} />
                                </button>
                              ) : cluster.length > 0 ? (
                                <button
                                  type="button"
                                  className="sm-cat-mini"
                                  title={`Открыть «${category.name}»`}
                                  onClick={(event) => {
                                    event.stopPropagation();
                                    if (interactive) {
                                      setOpenFolder(null);
                                      setOpenCategory(category);
                                    }
                                  }}
                                >
                                  {cluster.map((mini) => (
                                    <img key={mini.id} src={mini.icon} alt="" draggable={false} />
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
                      {ALL_APPS_FLAT.map((item) => (
                        <button
                          key={item.id}
                          type="button"
                          className="sm-app-tile"
                          onClick={() => handleLaunchMock(item.name)}
                        >
                          <span className="sm-app-icon-wrap">
                            <img src={item.icon} alt="" draggable={false} />
                          </span>
                          <span className="sm-app-label">{item.name}</span>
                        </button>
                      ))}
                    </div>
                  ) : (
                    <div className="sm-list-grid">
                      {ALL_APPS_FLAT.map((item) => (
                        <button
                          key={item.id}
                          type="button"
                          className="sm-list-row"
                          onClick={() => handleLaunchMock(item.name)}
                        >
                          <img src={item.icon} alt="" draggable={false} />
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
              setOpenFolder(null);
              setOpenCategory(null);
            }}
          >
            <div className="sm-overlay-card" onClick={(event) => event.stopPropagation()}>
              <div className="sm-overlay-head">
                <h3>{openFolder?.name ?? openCategory?.name}</h3>
                <button
                  type="button"
                  className="sm-overlay-close"
                  aria-label="Закрыть"
                  onClick={() => {
                    setOpenFolder(null);
                    setOpenCategory(null);
                  }}
                >
                  ×
                </button>
              </div>
              <div className="sm-overlay-grid">
                {(openFolder?.folderChildren ?? openCategory?.items ?? []).map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    className="sm-app-tile"
                    onClick={() => {
                      setOpenFolder(null);
                      setOpenCategory(null);
                      handleLaunchMock(item.name);
                    }}
                  >
                    <span className="sm-app-icon-wrap">
                      <img src={item.icon} alt="" draggable={false} />
                    </span>
                    <span className="sm-app-label">{item.name}</span>
                  </button>
                ))}
              </div>
            </div>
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
            <span className="sm-avatar" aria-hidden="true">
              {initial}
            </span>
            <span className="sm-profile-name">{displayName}</span>
          </button>

          {footerMenu === "account" ? (
            <div className="sm-popover is-left" role="menu">
              <div className="sm-popover-head">
                <span className="sm-avatar sm-avatar-sm" aria-hidden="true">
                  {initial}
                </span>
                <div>
                  <b>{displayName}</b>
                  <small>Локальная учётная запись</small>
                </div>
              </div>
              <button
                type="button"
                className="sm-popover-item"
                onClick={() => handleLaunchMock("Блокировать")}
              >
                Блокировать
              </button>
              <button
                type="button"
                className="sm-popover-item"
                onClick={() => handleLaunchMock("Выйти")}
              >
                Выйти
              </button>
              <button
                type="button"
                className="sm-popover-item"
                onClick={() => handleLaunchMock("Параметры аккаунта")}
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
                  onClick={() => handleLaunchMock("Проводник")}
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
                  onClick={() => handleLaunchMock("Документы")}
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
                  onClick={() => handleLaunchMock("Изображения")}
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
                  onClick={() => handleLaunchMock("Загрузки")}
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
                  onClick={() => handleLaunchMock("Параметры")}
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
                  onClick={() => handleLaunchMock("Спящий режим")}
                >
                  Спящий режим
                </button>
                <button
                  type="button"
                  className="sm-popover-item"
                  onClick={() => handleLaunchMock("Завершение работы")}
                >
                  Завершение работы
                </button>
                <button
                  type="button"
                  className="sm-popover-item"
                  onClick={() => handleLaunchMock("Перезагрузка")}
                >
                  Перезагрузка
                </button>
              </div>
            ) : null}
          </div>
        </div>
      </footer>
    </div>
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
