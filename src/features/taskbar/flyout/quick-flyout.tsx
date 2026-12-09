import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

import { api, desktop } from "@shared/api";
import type {
  AudioDevice,
  DockBtDevice,
  DockQuickState,
  DockWifiNetwork,
} from "@shared/model/types";
import {
  getCachedBt,
  getCachedOutputs,
  getCachedQuick,
  getCachedWifi,
  setCachedBt,
  setCachedOutputs,
  setCachedQuick,
  setCachedWifi,
} from "./cache";
import { FlyoutCard, FlyoutFooter, FlyoutFooterLink } from "./shell";

export const QUICK_FLYOUT_WIDTH = 356;
export const QUICK_FLYOUT_DEFAULT_HEIGHT = 264;

type SubView = "main" | "wifi" | "bt" | "audio";
type SubAnim = "none" | "forward" | "back";

const INITIAL_STATE: DockQuickState = {
  wifiAvailable: true,
  wifiEnabled: true,
  wifiSsid: "",
  btAvailable: true,
  btEnabled: false,
  btLabel: "Не подключено",
  nightLight: false,
  volume: 50,
  muted: false,
  outputName: "",
};

function errorMessage(reason: unknown): string {
  return reason instanceof Error ? reason.message : String(reason);
}

function needsSettings(reason: unknown): boolean {
  return errorMessage(reason).includes("NEEDS_SETTINGS");
}

function needsPassword(reason: unknown): boolean {
  return errorMessage(reason).includes("NEEDS_PASSWORD");
}

export function QuickFlyout({ seq }: { seq: number }) {
  const cardRef = useRef<HTMLDivElement>(null);
  const volTimer = useRef<number | null>(null);
  const draggingVol = useRef(false);
  const scanTimers = useRef<number[]>([]);
  const scanGen = useRef(0);
  const passwordInputRef = useRef<HTMLInputElement>(null);

  const [sub, setSub] = useState<SubView>("main");
  const [subAnim, setSubAnim] = useState<SubAnim>("none");
  const [state, setState] = useState<DockQuickState>(() => getCachedQuick() ?? INITIAL_STATE);
  const [busy, setBusy] = useState(false);

  const [wifiList, setWifiList] = useState<DockWifiNetwork[]>(() => getCachedWifi() ?? []);
  const [selectedSsid, setSelectedSsid] = useState<string | null>(null);
  const [passwordSsid, setPasswordSsid] = useState<string | null>(null);
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [autoConnect, setAutoConnect] = useState(true);
  const [wifiError, setWifiError] = useState<string | null>(null);
  const [btList, setBtList] = useState<DockBtDevice[]>(() => getCachedBt() ?? []);
  const [outputs, setOutputs] = useState<AudioDevice[]>(() => getCachedOutputs() ?? []);
  const [loadingSub, setLoadingSub] = useState(false);

  const applyState = useCallback((next: DockQuickState) => {
    setCachedQuick(next);
    setState(next);
  }, []);

  const applyWifiList = useCallback((list: DockWifiNetwork[]) => {
    setCachedWifi(list);
    setWifiList(list);
  }, []);

  const applyBtList = useCallback((list: DockBtDevice[]) => {
    setCachedBt(list);
    setBtList(list);
  }, []);

  const applyOutputs = useCallback((list: AudioDevice[]) => {
    setCachedOutputs(list);
    setOutputs(list);
  }, []);

  const goSub = useCallback((next: SubView) => {
    setSubAnim(next === "main" ? "back" : "forward");
    setSub(next);
  }, []);

  const clearScanTimers = useCallback(() => {
    for (const id of scanTimers.current) window.clearTimeout(id);
    scanTimers.current = [];
  }, []);

  const refreshMain = useCallback(() => {
    void api
      .dockQuickState()
      .then((next) => {
        setState((cur) => {
          const resolved = draggingVol.current
            ? { ...next, volume: cur.volume, muted: cur.muted }
            : next;
          setCachedQuick(resolved);
          return resolved;
        });
      })
      .catch(() => undefined);
  }, []);

  const loadWifi = useCallback(() => {
    clearScanTimers();
    const gen = ++scanGen.current;
    setLoadingSub(true);
    void api
      .dockWifiList(true)
      .then((list) => {
        if (scanGen.current === gen) applyWifiList(list);
      })
      .catch(() => {
        if (scanGen.current === gen) setWifiList([]);
      });

    if (!desktop()) {
      const doneId = window.setTimeout(() => {
        if (scanGen.current === gen) setLoadingSub(false);
      }, 900);
      scanTimers.current.push(doneId);
      return;
    }

    const midId = window.setTimeout(() => {
      void api
        .dockWifiList(false)
        .then((list) => {
          if (scanGen.current === gen) applyWifiList(list);
        })
        .catch(() => undefined);
    }, 1400);

    const endId = window.setTimeout(() => {
      void api
        .dockWifiList(false)
        .then((list) => {
          if (scanGen.current === gen) applyWifiList(list);
        })
        .catch(() => undefined)
        .finally(() => {
          if (scanGen.current === gen) setLoadingSub(false);
        });
    }, 2800);

    scanTimers.current.push(midId, endId);
  }, [clearScanTimers, applyWifiList]);

  const loadBt = useCallback(() => {
    clearScanTimers();
    const gen = ++scanGen.current;
    const startedAt = Date.now();
    setLoadingSub(true);
    void api
      .dockBtList()
      .then((list) => {
        if (scanGen.current === gen) applyBtList(list);
      })
      .catch(() => {
        if (scanGen.current === gen) setBtList([]);
      })
      .finally(() => {
        if (scanGen.current !== gen) return;
        const remaining = Math.max(0, 900 - (Date.now() - startedAt));
        if (remaining === 0) {
          setLoadingSub(false);
          return;
        }
        const id = window.setTimeout(() => {
          if (scanGen.current === gen) setLoadingSub(false);
        }, remaining);
        scanTimers.current.push(id);
      });
  }, [clearScanTimers, applyBtList]);

  const loadAudio = useCallback(() => {
    clearScanTimers();
    scanGen.current++;
    setLoadingSub(true);
    void api
      .dockAudioOutputs()
      .then(applyOutputs)
      .catch(() => setOutputs([]))
      .finally(() => setLoadingSub(false));
  }, [clearScanTimers, applyOutputs]);

  useEffect(() => clearScanTimers, [clearScanTimers]);

  useEffect(() => {
    clearScanTimers();
    scanGen.current++;
    setLoadingSub(false);
    setSubAnim("none");
    setSub("main");
    setSelectedSsid(null);
    setPasswordSsid(null);
    setPassword("");
    setShowPassword(false);
    setWifiError(null);
    refreshMain();
  }, [seq, refreshMain, clearScanTimers]);

  useEffect(() => {
    if (!desktop()) return;
    const id = window.setInterval(refreshMain, 2500);
    return () => window.clearInterval(id);
  }, [refreshMain]);

  useEffect(() => {
    setPasswordSsid(null);
    setPassword("");
    setShowPassword(false);
    setWifiError(null);
    if (sub === "wifi") loadWifi();
    else if (sub === "bt") loadBt();
    else if (sub === "audio") loadAudio();
    else {
      clearScanTimers();
      scanGen.current++;
      setLoadingSub(false);
    }
    return () => {
      clearScanTimers();
      scanGen.current++;
    };
  }, [sub, loadWifi, loadBt, loadAudio, clearScanTimers]);

  useEffect(() => {
    const active = sub === "wifi" && passwordSsid !== null;
    if (!desktop()) {
      if (active) window.requestAnimationFrame(() => passwordInputRef.current?.focus());
      return;
    }
    void api.dockFlyoutFocusable(active);
    if (active) {
      const id = window.requestAnimationFrame(() => passwordInputRef.current?.focus());
      return () => {
        window.cancelAnimationFrame(id);
        void api.dockFlyoutFocusable(false);
      };
    }
    return () => {
      void api.dockFlyoutFocusable(false);
    };
  }, [sub, passwordSsid]);

  useLayoutEffect(() => {
    const el = cardRef.current;
    if (!el || !desktop()) return;
    const h = Math.min(540, Math.max(180, el.offsetHeight));
    void api.dockFlyoutResize(QUICK_FLYOUT_WIDTH, h);
  }, [
    sub,
    wifiList.length,
    btList.length,
    outputs.length,
    selectedSsid,
    passwordSsid,
    wifiError,
    loadingSub,
    seq,
  ]);

  const setVolume = (nextVol: number) => {
    draggingVol.current = true;
    setState((cur) => {
      const next = { ...cur, volume: nextVol, muted: nextVol === 0 ? cur.muted : false };
      setCachedQuick(next);
      return next;
    });
    if (volTimer.current) window.clearTimeout(volTimer.current);
    volTimer.current = window.setTimeout(() => {
      void api.dockVolumeSet(nextVol).finally(() => {
        draggingVol.current = false;
      });
    }, 35);
  };

  const toggleMute = () => {
    const nextMuted = !state.muted;
    setState((cur) => {
      const next = { ...cur, muted: nextMuted };
      setCachedQuick(next);
      return next;
    });
    void api.dockVolumeMute(nextMuted);
  };

  const wifiCaption = !state.wifiAvailable
    ? "Нет Wi-Fi"
    : !state.wifiEnabled
      ? "Выкл."
      : state.wifiSsid || "Wi-Fi";

  const mainAnimClass =
    subAnim === "back" ? "flyout-sub-anim is-back" : subAnim === "forward" ? "flyout-sub-anim" : "";

  return (
    <div ref={cardRef} style={{ width: QUICK_FLYOUT_WIDTH }}>
      <FlyoutCard style={{ width: QUICK_FLYOUT_WIDTH }}>
        {sub === "main" ? (
          <div key="main" className={mainAnimClass || undefined}>
            <div className="flyout-quick-grid">
              <div className="flyout-tile-col">
                <div className={`flyout-split-tile${state.wifiEnabled ? " is-on" : ""}`}>
                  <button
                    type="button"
                    className="flyout-split-main"
                    disabled={busy || !state.wifiAvailable}
                    aria-pressed={state.wifiEnabled}
                    title={state.wifiEnabled ? "Выключить Wi-Fi" : "Включить Wi-Fi"}
                    onClick={() => {
                      const next = !state.wifiEnabled;
                      setBusy(true);
                      setState((c) => {
                        const updated = { ...c, wifiEnabled: next };
                        setCachedQuick(updated);
                        return updated;
                      });
                      void api
                        .dockWifiToggle(next)
                        .then(applyState)
                        .catch(() => refreshMain())
                        .finally(() => setBusy(false));
                    }}
                  >
                    <WifiIcon on={state.wifiEnabled} />
                  </button>
                  <span className="flyout-split-sep" aria-hidden="true" />
                  <button
                    type="button"
                    className="flyout-split-more"
                    title="Сети Wi-Fi"
                    aria-label="Сети Wi-Fi"
                    onClick={() => goSub("wifi")}
                  >
                    <RightArrow />
                  </button>
                </div>
                <span className="flyout-tile-label" title={wifiCaption}>
                  {wifiCaption}
                </span>
              </div>

              <div className="flyout-tile-col">
                <div className={`flyout-split-tile${state.btEnabled ? " is-on" : ""}`}>
                  <button
                    type="button"
                    className="flyout-split-main"
                    disabled={busy || !state.btAvailable}
                    aria-pressed={state.btEnabled}
                    title={state.btEnabled ? "Выключить Bluetooth" : "Включить Bluetooth"}
                    onClick={() => {
                      const next = !state.btEnabled;
                      setBusy(true);
                      setState((c) => {
                        const updated = {
                          ...c,
                          btEnabled: next,
                          btLabel: next ? "Не подключено" : "Выкл.",
                        };
                        setCachedQuick(updated);
                        return updated;
                      });
                      void api
                        .dockBtToggle(next)
                        .then(applyState)
                        .catch(() => refreshMain())
                        .finally(() => setBusy(false));
                    }}
                  >
                    <BluetoothIcon />
                  </button>
                  <span className="flyout-split-sep" aria-hidden="true" />
                  <button
                    type="button"
                    className="flyout-split-more"
                    title="Устройства Bluetooth"
                    aria-label="Устройства Bluetooth"
                    onClick={() => goSub("bt")}
                  >
                    <RightArrow />
                  </button>
                </div>
                <span className="flyout-tile-label" title={state.btLabel}>
                  {state.btLabel}
                </span>
              </div>

              <div className="flyout-tile-col">
                <button
                  type="button"
                  className={`flyout-single-tile${state.nightLight ? " is-on" : ""}`}
                  disabled={busy}
                  aria-pressed={state.nightLight}
                  title="Ночной свет"
                  onClick={() => {
                    const next = !state.nightLight;
                    setBusy(true);
                    setState((c) => {
                      const updated = { ...c, nightLight: next };
                      setCachedQuick(updated);
                      return updated;
                    });
                    void api
                      .dockNightLightToggle(next)
                      .then(applyState)
                      .catch((err) => {
                        if (needsSettings(err)) {
                          void api.dockOpenSettings("ms-settings:nightlight");
                        } else {
                          refreshMain();
                        }
                      })
                      .finally(() => setBusy(false));
                  }}
                >
                  <NightLightIcon />
                </button>
                <span className="flyout-tile-label">Ночной свет</span>
              </div>
            </div>

            <div className="flyout-quick-divider" />

            <div className="flyout-vol-row">
              <button
                type="button"
                className="flyout-vol-btn"
                title={state.muted ? "Включить звук" : "Отключить звук"}
                aria-label={state.muted ? "Включить звук" : "Отключить звук"}
                onClick={toggleMute}
              >
                <SpeakerIcon level={state.volume} muted={state.muted} />
              </button>
              <input
                type="range"
                min={0}
                max={100}
                value={state.muted ? 0 : state.volume}
                aria-label="Громкость"
                className="flyout-vol-slider"
                style={{ ["--vol-fill" as string]: `${state.muted ? 0 : state.volume}%` }}
                onChange={(event) => setVolume(Number(event.target.value))}
              />
              <button
                type="button"
                className="flyout-vol-out-btn"
                title={state.outputName || "Выбрать устройство вывода"}
                aria-label="Выбрать устройство вывода"
                onClick={() => goSub("audio")}
              >
                <AudioOutputIcon />
                <RightArrow />
              </button>
            </div>

            <FlyoutFooter className="flyout-quick-footer">
              {state.micAvailable ? (
                <button
                  type="button"
                  className={`flyout-mic-btn${state.micMuted ? " is-muted" : ""}`}
                  aria-pressed={state.micMuted}
                  title={state.micMuted ? "Включить микрофон" : "Выключить микрофон"}
                  onClick={() => {
                    const nextMuted = !state.micMuted;
                    setState((cur) => {
                      const updated = { ...cur, micMuted: nextMuted };
                      setCachedQuick(updated);
                      return updated;
                    });
                    void api.dockMicMute().then(applyState).catch(() => refreshMain());
                  }}
                >
                  <QuickMicIcon muted={Boolean(state.micMuted)} />
                  <span>{state.micMuted ? "Мик выкл" : "Мик вкл"}</span>
                </button>
              ) : (
                <span />
              )}
              <button
                type="button"
                className="flyout-gear-btn"
                title="Все параметры"
                aria-label="Все параметры"
                onClick={() => void api.dockOpenSettings("ms-settings:")}
              >
                <GearIcon />
              </button>
            </FlyoutFooter>
          </div>
        ) : null}

        {sub === "wifi" ? (
          <div key="wifi" className="flyout-sub-anim">
            <div className="flyout-sub-head relative">
              <button
                type="button"
                className="flyout-back-btn"
                title="Назад"
                aria-label="Назад"
                onClick={() => goSub("main")}
              >
                <BackArrow />
              </button>
              <span className="flyout-sub-title">Wi-Fi</span>
              <button
                type="button"
                className="flyout-sub-refresh"
                title="Обновить список"
                aria-label="Обновить список"
                onClick={loadWifi}
              >
                <RefreshIcon spinning={loadingSub} />
              </button>
              <button
                type="button"
                role="switch"
                aria-checked={state.wifiEnabled}
                className={`flyout-switch${state.wifiEnabled ? " is-on" : ""}`}
                onClick={() => {
                  const next = !state.wifiEnabled;
                  setState((c) => ({ ...c, wifiEnabled: next }));
                  if (!next) {
                    clearScanTimers();
                    scanGen.current++;
                    setLoadingSub(false);
                  } else {
                    setLoadingSub(true);
                  }
                  void api
                    .dockWifiToggle(next)
                    .then((res) => {
                      applyState(res);
                      if (next) loadWifi();
                      else setLoadingSub(false);
                    })
                    .catch(() => {
                      setLoadingSub(false);
                      refreshMain();
                    });
                }}
              >
                <span className="flyout-switch-thumb" />
              </button>
              <SubProgressBar active={state.wifiEnabled && loadingSub} />
            </div>

            <div className="flyout-sub-list">
              {!state.wifiEnabled ? (
                <div className="flyout-sub-empty">Wi-Fi выключен</div>
              ) : wifiList.length === 0 ? (
                <div className="flyout-sub-empty">
                  {loadingSub ? "Поиск сетей…" : "Доступные сети не найдены"}
                </div>
              ) : (
                wifiList.map((net) => {
                  const expanded = selectedSsid === net.ssid;
                  return (
                    <div
                      key={net.ssid}
                      className={`flyout-sub-item-wrap${expanded || net.connected ? " is-highlighted" : ""}`}
                    >
                      <button
                        type="button"
                        className="flyout-sub-item"
                        onClick={() => {
                          setSelectedSsid(expanded ? null : net.ssid);
                          if (passwordSsid !== net.ssid || expanded) {
                            setPasswordSsid(null);
                            setPassword("");
                            setShowPassword(false);
                            setWifiError(null);
                          }
                        }}
                      >
                        <WifiSignalIcon signal={net.signal} secured={net.secured} />
                        <span className="flyout-sub-item-text">
                          <span className="flyout-sub-item-name">{net.ssid}</span>
                          <span className="flyout-sub-item-meta">
                            {net.connected
                              ? net.secured
                                ? "Подключено, защищено"
                                : "Подключено"
                              : net.secured
                                ? "Защищено"
                                : "Открытая"}
                          </span>
                        </span>
                      </button>
                      {expanded ? (
                        net.connected ? (
                          <div className="flyout-sub-actions">
                            <button
                              type="button"
                              className="flyout-sub-btn"
                              onClick={() => {
                                setLoadingSub(true);
                                void api
                                  .dockWifiDisconnect()
                                  .then((res) => {
                                    applyState(res);
                                    loadWifi();
                                  })
                                  .catch(() => setLoadingSub(false));
                              }}
                            >
                              Отключиться
                            </button>
                          </div>
                        ) : passwordSsid === net.ssid ? (
                          <form
                            className="flex flex-col gap-2 px-2.5 pb-2.5"
                            onSubmit={(event) => {
                              event.preventDefault();
                              if (!password || loadingSub) return;
                              setWifiError(null);
                              setLoadingSub(true);
                              void api
                                .dockWifiConnect(net.ssid, password, autoConnect)
                                .then((res) => {
                                  setPasswordSsid(null);
                                  setPassword("");
                                  setShowPassword(false);
                                  setWifiError(null);
                                  applyState(res);
                                  loadWifi();
                                })
                                .catch((err) => {
                                  setLoadingSub(false);
                                  if (needsSettings(err)) {
                                    void api.dockOpenSettings("ms-settings:network-wifi");
                                  } else {
                                    setWifiError(errorMessage(err));
                                    window.requestAnimationFrame(() =>
                                      passwordInputRef.current?.focus(),
                                    );
                                  }
                                });
                            }}
                          >
                            <span className="text-[11.5px] text-[var(--dock-muted,rgba(255,255,255,0.68))]">
                              Введите ключ безопасности сети
                            </span>
                            <div className="relative flex items-center">
                              <input
                                ref={passwordInputRef}
                                type={showPassword ? "text" : "password"}
                                value={password}
                                disabled={loadingSub}
                                placeholder="Ключ безопасности"
                                onChange={(event) => {
                                  setPassword(event.target.value);
                                  if (wifiError) setWifiError(null);
                                }}
                                className="w-full rounded-[5px] border border-[var(--dock-tile-border,rgba(255,255,255,0.12))] bg-[var(--dock-tile,#323232)] py-1.5 pl-2.5 pr-8 text-[12.5px] text-[var(--dock-ink,#f3f3f3)] placeholder:text-[var(--dock-muted,rgba(255,255,255,0.45))] focus:border-[var(--dock-accent,#c6c6c6)] focus:outline-none"
                              />
                              <button
                                type="button"
                                className="absolute right-1.5 flex h-6 w-6 items-center justify-center rounded text-[var(--dock-muted,rgba(255,255,255,0.68))] hover:text-[var(--dock-ink,#f3f3f3)]"
                                title={showPassword ? "Скрыть пароль" : "Показать пароль"}
                                aria-label={showPassword ? "Скрыть пароль" : "Показать пароль"}
                                onClick={() => setShowPassword((v) => !v)}
                              >
                                <EyeIcon shown={showPassword} />
                              </button>
                            </div>
                            {wifiError ? (
                              <span className="text-[11px] text-rose-400">{wifiError}</span>
                            ) : null}
                            <div className="flex justify-end gap-2 pt-0.5">
                              <button
                                type="button"
                                className="flyout-sub-btn"
                                disabled={loadingSub}
                                onClick={() => {
                                  setPasswordSsid(null);
                                  setPassword("");
                                  setShowPassword(false);
                                  setWifiError(null);
                                }}
                              >
                                Отмена
                              </button>
                              <button
                                type="submit"
                                className="flyout-sub-btn is-primary"
                                disabled={loadingSub || password.length === 0}
                              >
                                Далее
                              </button>
                            </div>
                          </form>
                        ) : (
                          <div className="flex flex-col gap-2.5 px-2.5 pb-2.5">
                            <label className="flex cursor-pointer select-none items-center gap-2 text-[12px] text-[var(--dock-ink,#f3f3f3)]">
                              <input
                                type="checkbox"
                                checked={autoConnect}
                                onChange={(event) => setAutoConnect(event.target.checked)}
                                className="h-3.5 w-3.5 accent-[var(--dock-accent,#c6c6c6)]"
                              />
                              <span>Подключаться автоматически</span>
                            </label>
                            {wifiError ? (
                              <span className="text-[11px] text-rose-400">{wifiError}</span>
                            ) : null}
                            <div className="flex justify-end">
                              <button
                                type="button"
                                className="flyout-sub-btn is-primary"
                                disabled={loadingSub}
                                onClick={() => {
                                  setWifiError(null);
                                  if (net.secured && !net.hasProfile) {
                                    setPasswordSsid(net.ssid);
                                    setPassword("");
                                    setShowPassword(false);
                                    return;
                                  }
                                  setLoadingSub(true);
                                  void api
                                    .dockWifiConnect(net.ssid, undefined, autoConnect)
                                    .then((res) => {
                                      applyState(res);
                                      loadWifi();
                                    })
                                    .catch((err) => {
                                      setLoadingSub(false);
                                      if (needsPassword(err)) {
                                        setPasswordSsid(net.ssid);
                                        setPassword("");
                                        setShowPassword(false);
                                        setWifiError(null);
                                      } else if (needsSettings(err)) {
                                        void api.dockOpenSettings("ms-settings:network-wifi");
                                      } else {
                                        setWifiError(errorMessage(err));
                                      }
                                    });
                                }}
                              >
                                Подключиться
                              </button>
                            </div>
                          </div>
                        )
                      ) : null}
                    </div>
                  );
                })
              )}
            </div>

            <FlyoutFooter>
              <FlyoutFooterLink
                label="Дополнительные параметры Wi-Fi"
                onClick={() => void api.dockOpenSettings("ms-settings:network-wifi")}
              />
            </FlyoutFooter>
          </div>
        ) : null}

        {sub === "bt" ? (
          <div key="bt" className="flyout-sub-anim">
            <div className="flyout-sub-head relative">
              <button
                type="button"
                className="flyout-back-btn"
                title="Назад"
                aria-label="Назад"
                onClick={() => goSub("main")}
              >
                <BackArrow />
              </button>
              <span className="flyout-sub-title">Bluetooth</span>
              <button
                type="button"
                className="flyout-sub-refresh"
                title="Обновить список"
                aria-label="Обновить список"
                onClick={loadBt}
              >
                <RefreshIcon spinning={loadingSub} />
              </button>
              <button
                type="button"
                role="switch"
                aria-checked={state.btEnabled}
                className={`flyout-switch${state.btEnabled ? " is-on" : ""}`}
                onClick={() => {
                  const next = !state.btEnabled;
                  setState((c) => ({ ...c, btEnabled: next }));
                  if (!next) {
                    clearScanTimers();
                    scanGen.current++;
                    setLoadingSub(false);
                  } else {
                    setLoadingSub(true);
                  }
                  void api
                    .dockBtToggle(next)
                    .then((res) => {
                      applyState(res);
                      if (next) loadBt();
                      else setLoadingSub(false);
                    })
                    .catch(() => {
                      setLoadingSub(false);
                      refreshMain();
                    });
                }}
              >
                <span className="flyout-switch-thumb" />
              </button>
              <SubProgressBar active={state.btEnabled && loadingSub} />
            </div>

            <div className="flyout-sub-list">
              {!state.btEnabled ? (
                <div className="flyout-sub-empty">Bluetooth выключен</div>
              ) : btList.length === 0 ? (
                <div className="flyout-sub-empty">
                  {loadingSub ? "Загрузка…" : "Нет сопряжённых устройств"}
                </div>
              ) : (
                btList.map((dev) => (
                  <div
                    key={dev.id}
                    className={`flyout-sub-item-wrap${dev.connected ? " is-highlighted" : ""}`}
                  >
                    <button
                      type="button"
                      className="flyout-sub-item"
                      onClick={() => {
                        setLoadingSub(true);
                        void api
                          .dockBtToggleDevice(dev.address, !dev.connected)
                          .then((res) => {
                            applyState(res);
                            loadBt();
                          })
                          .catch((err) => {
                            setLoadingSub(false);
                            if (needsSettings(err)) {
                              void api.dockOpenSettings("ms-settings:bluetooth");
                            }
                          });
                      }}
                    >
                      <BtKindIcon kind={dev.kind} />
                      <span className="flyout-sub-item-text">
                        <span className="flyout-sub-item-name">{dev.name}</span>
                        <span className="flyout-sub-item-meta">
                          {dev.connected
                            ? dev.battery != null
                              ? `Подключено · ${dev.battery}%`
                              : "Подключено"
                            : "Сопряжено"}
                        </span>
                      </span>
                      <span className="flyout-sub-pill">
                        {dev.connected ? "Откл." : "Подкл."}
                      </span>
                    </button>
                  </div>
                ))
              )}
            </div>

            <FlyoutFooter>
              <FlyoutFooterLink
                label="Дополнительные параметры Bluetooth"
                onClick={() => void api.dockOpenSettings("ms-settings:bluetooth")}
              />
            </FlyoutFooter>
          </div>
        ) : null}

        {sub === "audio" ? (
          <div key="audio" className="flyout-sub-anim">
            <div className="flyout-sub-head">
              <button
                type="button"
                className="flyout-back-btn"
                title="Назад"
                aria-label="Назад"
                onClick={() => goSub("main")}
              >
                <BackArrow />
              </button>
              <span className="flyout-sub-title">Выбор устройства вывода</span>
            </div>

            <div className="flyout-sub-list">
              {outputs.length === 0 ? (
                <div className="flyout-sub-empty">
                  {loadingSub ? "Загрузка…" : "Устройства вывода не найдены"}
                </div>
              ) : (
                outputs.map((dev) => (
                  <button
                    key={dev.id}
                    type="button"
                    className={`flyout-audio-row${dev.selected ? " is-active" : ""}`}
                    aria-pressed={dev.selected}
                    onClick={() => {
                      setOutputs((list) => {
                        const updated = list.map((d) => ({ ...d, selected: d.id === dev.id }));
                        setCachedOutputs(updated);
                        return updated;
                      });
                      void api.dockAudioSelect(dev.id).then(applyState);
                    }}
                  >
                    {dev.selected ? <span className="flyout-row-pill" aria-hidden="true" /> : null}
                    <AudioFormIcon form={dev.form} />
                    <span className="flyout-sub-item-name">{dev.name}</span>
                  </button>
                ))
              )}
            </div>

            <FlyoutFooter>
              <FlyoutFooterLink
                label="Дополнительные параметры звука"
                onClick={() => void api.dockOpenSettings("ms-settings:sound")}
              />
            </FlyoutFooter>
          </div>
        ) : null}
      </FlyoutCard>
    </div>
  );
}

function EyeIcon({ shown }: { shown: boolean }) {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M1.6 8c1.5-2.7 3.8-4 6.4-4s4.9 1.3 6.4 4c-1.5 2.7-3.8 4-6.4 4s-4.9-1.3-6.4-4Z"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.25"
        strokeLinejoin="round"
      />
      <circle cx="8" cy="8" r="1.7" fill="none" stroke="currentColor" strokeWidth="1.25" />
      {shown ? (
        <path d="M2.8 13.2 13.2 2.8" stroke="currentColor" strokeWidth="1.25" strokeLinecap="round" />
      ) : null}
    </svg>
  );
}

function SubProgressBar({ active }: { active: boolean }) {
  if (!active) return null;
  return (
    <div
      role="progressbar"
      aria-label="Загрузка"
      className="pointer-events-none absolute inset-x-0 -bottom-px h-[2.5px] overflow-hidden"
    >
      <span className="absolute inset-y-0 rounded-full bg-[var(--dock-ink,#f3f3f3)]/80 animate-[flyout-progress-a_1.8s_cubic-bezier(0.4,0,0.2,1)_infinite]" />
      <span className="absolute inset-y-0 rounded-full bg-[var(--dock-ink,#f3f3f3)]/80 animate-[flyout-progress-b_1.8s_cubic-bezier(0.4,0,0.2,1)_infinite]" />
    </div>
  );
}

function WifiIcon({ on }: { on: boolean }) {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" opacity={on ? 1 : 0.72}>
      <path d="M1.15 6.15a10.2 10.2 0 0 1 13.7 0" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" />
      <path d="M3.15 8.45a7 7 0 0 1 9.7 0" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" />
      <path d="M5.15 10.7a3.9 3.9 0 0 1 5.7 0" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" />
      <circle cx="8" cy="13.15" r="1.05" fill="currentColor" />
    </svg>
  );
}

function WifiSignalIcon({ signal, secured }: { signal: number; secured: boolean }) {
  const bars = signal >= 75 ? 3 : signal >= 40 ? 2 : 1;
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" className="shrink-0">
      <path d="M1.5 6.1a9.8 9.8 0 0 1 13 0" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" opacity={bars >= 3 ? 1 : 0.25} />
      <path d="M3.5 8.4a6.5 6.5 0 0 1 9 0" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" opacity={bars >= 2 ? 1 : 0.25} />
      <path d="M5.5 10.7a3.4 3.4 0 0 1 5 0" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
      <circle cx="8" cy="13" r="1" fill="currentColor" />
      {secured ? (
        <rect x="11.5" y="10.2" width="3.5" height="3.2" rx="0.6" fill="currentColor" opacity="0.85" />
      ) : null}
    </svg>
  );
}

function BluetoothIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M4.6 4.7 11.4 11.1 8 14.3V1.7L11.4 4.9 4.6 11.3"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.35"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function NightLightIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="8" cy="8" r="2.7" fill="none" stroke="currentColor" strokeWidth="1.3" />
      <path
        d="M8 1.8v1.4M8 12.8v1.4M1.8 8h1.4M12.8 8h1.4M3.6 3.6l1 1M11.4 11.4l1 1M12.4 3.6l-1 1M4.6 11.4l-1 1"
        stroke="currentColor"
        strokeWidth="1.3"
        strokeLinecap="round"
      />
    </svg>
  );
}

function SpeakerIcon({ level, muted }: { level: number; muted: boolean }) {
  const waves = muted || level <= 0 ? 0 : level < 34 ? 1 : level < 67 ? 2 : 3;
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M2.1 6.15h2.15L7.7 3.35v9.3L4.25 9.85H2.1Z" fill="currentColor" />
      {waves > 0 ? <path d="M9.35 6.35a2.7 2.7 0 0 1 0 3.3" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" /> : null}
      {waves > 1 ? <path d="M10.85 4.85a5 5 0 0 1 0 6.3" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" /> : null}
      {waves > 2 ? <path d="M12.35 3.4a7.2 7.2 0 0 1 0 9.2" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" /> : null}
      {muted ? <path d="M9.4 5.3 14 10.7M14 5.3 9.4 10.7" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" /> : null}
    </svg>
  );
}

function AudioOutputIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M2 4.5h11M2 8h6M2 11.5h5" stroke="currentColor" strokeWidth="1.25" strokeLinecap="round" />
      <circle cx="9.5" cy="4.5" r="1.3" fill="currentColor" />
      <path d="M9.5 10.3h1.4l2.2-1.8v5l-2.2-1.8H9.5Z" fill="currentColor" />
    </svg>
  );
}

function RightArrow() {
  return (
    <svg width="11" height="11" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M5.8 3.2 10.6 8l-4.8 4.8" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function BackArrow() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M10 3.2 5.2 8 10 12.8" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function RefreshIcon({ spinning }: { spinning: boolean }) {
  return (
    <svg
      width="13"
      height="13"
      viewBox="0 0 16 16"
      aria-hidden="true"
      className={spinning ? "flyout-spin" : ""}
    >
      <path d="M13 8a5 5 0 1 1-1.35-3.42" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
      <path d="M12.8 2.4v2.6h-2.6" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function GearIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="8" cy="8" r="2.2" fill="none" stroke="currentColor" strokeWidth="1.3" />
      <path
        d="M8 1.6v1.3M8 13.1v1.3M1.6 8h1.3M13.1 8h1.3M3.5 3.5l.9.9M11.6 11.6l.9.9M12.5 3.5l-.9.9M4.4 11.6l-.9.9"
        stroke="currentColor"
        strokeWidth="1.3"
        strokeLinecap="round"
      />
    </svg>
  );
}

function BtKindIcon({ kind }: { kind: string }) {
  if (kind === "headphones") {
    return (
      <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true" className="shrink-0">
        <path d="M3 9V7.5a5 5 0 0 1 10 0V9" fill="none" stroke="currentColor" strokeWidth="1.3" />
        <rect x="2" y="8.5" width="2.6" height="4.5" rx="1" fill="currentColor" />
        <rect x="11.4" y="8.5" width="2.6" height="4.5" rx="1" fill="currentColor" />
      </svg>
    );
  }
  if (kind === "mouse") {
    return (
      <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true" className="shrink-0">
        <rect x="4" y="2" width="8" height="12" rx="4" fill="none" stroke="currentColor" strokeWidth="1.3" />
        <path d="M8 4.4v2.3" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
      </svg>
    );
  }
  if (kind === "keyboard") {
    return (
      <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true" className="shrink-0">
        <rect x="1.5" y="4" width="13" height="8" rx="1.4" fill="none" stroke="currentColor" strokeWidth="1.3" />
        <path
          d="M4 6.5h1M6.5 6.5h1M9 6.5h1M11.5 6.5h.5M4 9.5h8"
          stroke="currentColor"
          strokeWidth="1.2"
          strokeLinecap="round"
        />
      </svg>
    );
  }
  if (kind === "phone") {
    return (
      <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true" className="shrink-0">
        <rect x="4.2" y="1.8" width="7.6" height="12.4" rx="1.5" fill="none" stroke="currentColor" strokeWidth="1.3" />
        <path d="M7 11.8h2" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
      </svg>
    );
  }
  if (kind === "gamepad") {
    return (
      <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true" className="shrink-0">
        <path
          d="M3.5 5.2h9a2 2 0 0 1 1.9 2.5l-.6 2.8a1.5 1.5 0 0 1-2.6.6L9.8 9.6H6.2l-1.4 1.5a1.5 1.5 0 0 1-2.6-.6l-.6-2.8a2 2 0 0 1 1.9-2.5Z"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.3"
          strokeLinejoin="round"
        />
        <path d="M4.6 7.5h2M5.6 6.5v2" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
        <circle cx="10.8" cy="7.5" r="0.8" fill="currentColor" />
      </svg>
    );
  }
  return <BluetoothIcon />;
}

function AudioFormIcon({ form }: { form: string }) {
  if (form === "headphones") return <BtKindIcon kind="headphones" />;
  if (form === "display") {
    return (
      <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true" className="shrink-0">
        <rect x="1.8" y="2.8" width="12.4" height="8.4" rx="1.2" fill="none" stroke="currentColor" strokeWidth="1.3" />
        <path d="M5.5 13.5h5" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
      </svg>
    );
  }
  return <SpeakerIcon level={80} muted={false} />;
}

function QuickMicIcon({ muted }: { muted: boolean }) {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="5.75" y="2" width="4.5" height="7.2" rx="2.25" />
      <path d="M3.3 7.5a4.7 4.7 0 0 0 9.4 0" />
      <path d="M8 12.2v2" />
      <path d="M5.75 14.2h4.5" />
      {muted ? <path d="M2.5 2.5 13.5 13.5" strokeWidth="1.45" /> : null}
    </svg>
  );
}
