import { useCallback, useEffect, useState } from "react";

import { ExpandIcon } from "@shared/ui";
import {
  COMPANION_TRANSPORTS,
  MOCK_MEDIA,
  MOCK_SCENARIOS,
  formatDuration,
  type MediaFilter,
  type MediaScene,
  type PhoneMediaItem,
  type PhoneScenario,
  type PhoneScenarioId,
  type RingerMode,
  type TransportId,
} from "./mocks";

const RINGER_LABELS: Record<RingerMode, string> = {
  sound: "Звук",
  vibrate: "Вибро",
  silent: "Без звука",
};

const MEDIA_FILTERS: ReadonlyArray<{ id: MediaFilter; label: string }> = [
  { id: "all", label: "Все" },
  { id: "photo", label: "Фото" },
  { id: "video", label: "Видео" },
  { id: "screenshot", label: "Скрины" },
];

function nextRinger(current: RingerMode): RingerMode {
  if (current === "sound") return "vibrate";
  if (current === "vibrate") return "silent";
  return "sound";
}

function batteryFill(percent: number, charging: boolean, connected: boolean): string {
  if (!connected) {
    return "color-mix(in srgb, var(--color-faint) 55%, var(--color-meter))";
  }
  if (charging) return "#3c9a62";
  if (percent <= 15) return "var(--color-warn)";
  if (percent <= 30) return "var(--color-mid)";
  return "linear-gradient(90deg, color-mix(in srgb, var(--color-meter-fill) 72%, var(--color-muted)), var(--color-meter-fill))";
}

function signalQuality(bars: 0 | 1 | 2 | 3 | 4, enabled: boolean): string {
  if (!enabled || bars === 0) return "нет сигнала";
  if (bars >= 4) return "отличный сигнал";
  if (bars === 3) return "хороший сигнал";
  if (bars === 2) return "средний сигнал";
  return "слабый сигнал";
}

function mediaKindBadge(kind: PhoneMediaItem["kind"]): string {
  if (kind === "video") return "Видео";
  if (kind === "screenshot") return "Скрин";
  return "Фото";
}

export function PhoneView() {
  const [scenarioId, setScenarioId] = useState<PhoneScenarioId>("online");
  const initial = MOCK_SCENARIOS[0];

  const [ringer, setRinger] = useState<RingerMode>(initial.ringer);
  const [dnd, setDnd] = useState(initial.dnd);
  const [finding, setFinding] = useState(false);

  const [mediaFilter, setMediaFilter] = useState<MediaFilter>("all");
  const [removedIds, setRemovedIds] = useState<Record<string, boolean>>({});
  const [savedIds, setSavedIds] = useState<Record<string, boolean>>({});
  const [syncNote, setSyncNote] = useState("");
  const [previewId, setPreviewId] = useState<string | null>(null);
  const [previewPlaying, setPreviewPlaying] = useState(false);
  const [previewSec, setPreviewSec] = useState(0);
  const [previewFeedback, setPreviewFeedback] = useState("");

  const [connOpen, setConnOpen] = useState(false);
  const [transport, setTransport] = useState<TransportId>("lan");

  const scenario: PhoneScenario =
    MOCK_SCENARIOS.find((item) => item.id === scenarioId) ?? initial;
  const activeTransport =
    COMPANION_TRANSPORTS.find((item) => item.id === transport) ?? COMPANION_TRANSPORTS[0];

  const availableMedia = MOCK_MEDIA.filter((item) => !removedIds[item.id]);
  const filteredMedia =
    mediaFilter === "all"
      ? availableMedia
      : availableMedia.filter((item) => item.kind === mediaFilter);
  const hasRemoved = Object.values(removedIds).some(Boolean);

  const previewIndex = previewId
    ? filteredMedia.findIndex((item) => item.id === previewId)
    : -1;
  const previewItem = previewIndex >= 0 ? filteredMedia[previewIndex] : null;

  const selectScenario = (nextId: PhoneScenarioId) => {
    const preset = MOCK_SCENARIOS.find((item) => item.id === nextId);
    if (!preset) return;
    setScenarioId(nextId);
    setRinger(preset.ringer);
    setDnd(preset.dnd);
    setFinding(false);
    setSyncNote("");
    setPreviewPlaying(false);
    setPreviewFeedback("");
  };

  const openPreview = (item: PhoneMediaItem) => {
    setPreviewId(item.id);
    setPreviewPlaying(false);
    setPreviewSec(0);
    setPreviewFeedback("");
  };

  const closePreview = useCallback(() => {
    setPreviewId(null);
    setPreviewPlaying(false);
    setPreviewSec(0);
    setPreviewFeedback("");
  }, []);

  const stepPreview = useCallback(
    (delta: -1 | 1) => {
      if (filteredMedia.length === 0 || previewIndex < 0) return;
      const nextIdx =
        (previewIndex + delta + filteredMedia.length) % filteredMedia.length;
      const next = filteredMedia[nextIdx];
      if (!next) return;
      setPreviewId(next.id);
      setPreviewPlaying(false);
      setPreviewSec(0);
      setPreviewFeedback("");
    },
    [filteredMedia, previewIndex],
  );

  useEffect(() => {
    if (!previewItem) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        closePreview();
      } else if (event.key === "ArrowLeft") {
        event.preventDefault();
        stepPreview(-1);
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        stepPreview(1);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [closePreview, previewItem, stepPreview]);

  useEffect(() => {
    if (!previewItem || previewItem.kind !== "video" || !previewPlaying) return;
    const total = previewItem.durationSec ?? 0;
    if (total <= 0) return;
    const id = window.setInterval(() => {
      setPreviewSec((prev) => {
        if (prev + 1 >= total) {
          setPreviewPlaying(false);
          return 0;
        }
        return prev + 1;
      });
    }, 1000);
    return () => window.clearInterval(id);
  }, [previewItem, previewPlaying]);

  useEffect(() => {
    if (!syncNote) return;
    const id = window.setTimeout(() => setSyncNote(""), 2200);
    return () => window.clearTimeout(id);
  }, [syncNote]);

  const lowBattery = scenario.connected && !scenario.charging && scenario.batteryPercent <= 15;
  const midBattery = scenario.connected && !scenario.charging && scenario.batteryPercent <= 30;
  const batteryToneClass = !scenario.connected
    ? "text-muted"
    : lowBattery
      ? "text-warn"
      : midBattery
        ? "text-mid"
        : "text-ink";

  const phoneCardClass = [
    "rounded-[14px] border p-3 transition-[border-color,background-color] duration-150",
    !scenario.connected
      ? "border-line bg-[color-mix(in_srgb,var(--color-void)_70%,var(--color-surface))]"
      : lowBattery
        ? "border-[color-mix(in_srgb,var(--color-warn)_32%,var(--color-line))] bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)]"
        : "border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)]",
  ].join(" ");

  const cardSurface =
    "rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3";

  const filterCount = (filterId: MediaFilter) =>
    filterId === "all"
      ? availableMedia.length
      : availableMedia.filter((item) => item.kind === filterId).length;

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      {/* Плашка «В разработке» и пресеты состояний */}
      <section className="rounded-[14px] border border-[color-mix(in_srgb,var(--color-mid)_35%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-mid)_10%,var(--color-surface))] px-3 py-2.5">
        <div className="flex items-center justify-between gap-2">
          <span className="inline-flex items-center rounded-full bg-[color-mix(in_srgb,var(--color-mid)_18%,transparent)] px-2 py-0.5 text-[11px] leading-none font-[500] text-mid">
            В разработке
          </span>
          <span className="font-mono text-[10px] text-muted">Моки · UX-макет</span>
        </div>
        <p className="m-0 mt-1.5 text-[12px] leading-relaxed text-muted">
          Связь с телефоном как в Windows: последние фото и видео, заряд, Wi-Fi и статус сети на
          одном экране. Для живого обмена понадобится приложение-компаньон на телефоне — это на
          потом.
        </p>

        <div className="mt-2.5 flex items-center justify-between gap-2 border-t border-[color-mix(in_srgb,var(--color-mid)_22%,var(--color-line))] pt-2">
          <span className="shrink-0 text-[11px] text-faint">Демо-состояние</span>
          <div className="grid grid-cols-4 gap-1">
            {MOCK_SCENARIOS.map((item) => {
              const active = item.id === scenarioId;
              return (
                <button
                  key={item.id}
                  type="button"
                  aria-pressed={active}
                  onClick={() => selectScenario(item.id)}
                  className={
                    active
                      ? "rounded-lg border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-panel))] px-2 py-1 text-[11px] font-[500] text-signal transition-[border-color,background-color,color] duration-150"
                      : "rounded-lg border border-line bg-panel px-2 py-1 text-[11px] text-muted transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] enabled:hover:text-ink"
                  }
                >
                  {item.label}
                </button>
              );
            })}
          </div>
        </div>
      </section>

      {/* Карточка устройства, заряда и быстрых действий */}
      <section className={phoneCardClass}>
        <div className="flex items-start justify-between gap-2.5">
          <div className="flex min-w-0 items-center gap-2.5">
            <div
              className={[
                "inline-flex size-9 shrink-0 items-center justify-center rounded-[10px] border bg-gradient-to-b from-soft-btn to-glyph shadow-[inset_0_1px_0_var(--color-sheen)]",
                lowBattery
                  ? "border-[color-mix(in_srgb,var(--color-warn)_35%,transparent)] text-warn-soft"
                  : !scenario.connected
                    ? "border-glyph-edge text-faint opacity-[0.85]"
                    : "border-glyph-edge text-ink",
              ].join(" ")}
              aria-hidden="true"
            >
              <PhoneGlyph />
            </div>
            <div className="min-w-0">
              <p className="m-0 truncate text-[14.5px] leading-[1.2] font-[560] tracking-[-0.02em] text-ink">
                Pixel 9 Pro
              </p>
              <p className="m-0 mt-1 truncate text-[11.5px] text-muted">{scenario.linkLabel}</p>
            </div>
          </div>

          <span
            className={
              scenario.connected
                ? "inline-flex shrink-0 items-center gap-1.5 rounded-full border border-line bg-panel px-2.5 py-1 text-[11px] font-[500] text-ink"
                : "inline-flex shrink-0 items-center gap-1.5 rounded-full border border-line bg-panel px-2.5 py-1 text-[11px] text-muted"
            }
          >
            <span
              className={
                scenario.connected
                  ? "size-2 shrink-0 rounded-full bg-[#3c9a62]"
                  : "size-2 shrink-0 rounded-full bg-faint"
              }
              aria-hidden="true"
            />
            {scenario.connected ? "Подключён" : "Не в сети"}
          </span>
        </div>

        <div className="mt-3">
          <div className="flex flex-wrap items-baseline justify-between gap-2">
            <div className="flex flex-wrap items-baseline gap-2">
              <span
                className={[
                  "font-mono text-[24px] leading-none font-[460] tracking-[-0.04em] tabular-nums",
                  batteryToneClass,
                ].join(" ")}
              >
                {scenario.batteryPercent}
                <span className="ml-[0.35em] text-[12px] font-[450] tracking-normal text-faint">
                  %
                </span>
              </span>
              {scenario.charging ? (
                <span className="inline-flex items-center gap-1 rounded-full bg-[color-mix(in_srgb,#3c9a62_16%,transparent)] px-2 py-0.5 text-[10px] font-[500] text-[#52b87b]">
                  <BoltGlyph />
                  {scenario.fastCharging ? "Быстрая зарядка" : "Зарядка"}
                </span>
              ) : null}
              {scenario.powerSave ? (
                <span className="inline-flex items-center rounded-full bg-[color-mix(in_srgb,var(--color-mid)_16%,transparent)] px-2 py-0.5 text-[10px] font-[500] text-mid">
                  Энергосбережение
                </span>
              ) : null}
              {lowBattery ? (
                <span className="inline-flex items-center rounded-full bg-[color-mix(in_srgb,var(--color-warn)_14%,transparent)] px-2 py-0.5 text-[10px] font-[500] text-warn-soft">
                  Низкий заряд
                </span>
              ) : null}
            </div>
            <span className="font-mono text-[11px] text-faint tabular-nums">
              {scenario.batteryEstimate}
            </span>
          </div>

          <div className="meter mt-2">
            <i
              style={{
                width: `max(6px, ${scenario.batteryPercent}%)`,
                background: batteryFill(
                  scenario.batteryPercent,
                  scenario.charging,
                  scenario.connected,
                ),
              }}
            />
          </div>
        </div>

        <div className="mt-3 grid grid-cols-3 gap-1.5">
          <button
            type="button"
            disabled={!scenario.connected}
            onClick={() => setRinger((prev) => nextRinger(prev))}
            className="flex items-center justify-center gap-1.5 rounded-[10px] border border-line bg-panel px-2 py-1.5 text-[12px] text-ink transition-[border-color,background-color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] enabled:hover:bg-[var(--color-hover)]"
          >
            <RingerGlyph mode={ringer} />
            <span className="truncate">{RINGER_LABELS[ringer]}</span>
          </button>

          <button
            type="button"
            aria-pressed={dnd}
            disabled={!scenario.connected}
            onClick={() => setDnd((v) => !v)}
            className={
              dnd && scenario.connected
                ? "flex items-center justify-center gap-1.5 rounded-[10px] border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-panel))] px-2 py-1.5 text-[12px] font-[500] text-signal transition-[border-color,background-color] duration-150"
                : "flex items-center justify-center gap-1.5 rounded-[10px] border border-line bg-panel px-2 py-1.5 text-[12px] text-muted transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] enabled:hover:text-ink"
            }
          >
            <MoonGlyph />
            <span className="truncate">Не беспокоить</span>
          </button>

          <button
            type="button"
            aria-pressed={finding}
            disabled={!scenario.connected}
            onClick={() => setFinding((v) => !v)}
            className={
              finding && scenario.connected
                ? "flex items-center justify-center gap-1.5 rounded-[10px] border border-[color-mix(in_srgb,var(--color-mid)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-mid)_16%,var(--color-panel))] px-2 py-1.5 text-[12px] font-[500] text-mid transition-[border-color,background-color] duration-150"
                : "flex items-center justify-center gap-1.5 rounded-[10px] border border-line bg-panel px-2 py-1.5 text-[12px] text-muted transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] enabled:hover:text-ink"
            }
          >
            <RingSearchGlyph />
            <span className="truncate">{finding ? "Звонит…" : "Найти"}</span>
          </button>
        </div>

        {finding && scenario.connected ? (
          <div className="mt-2 flex items-center justify-between gap-2 rounded-[10px] border border-[color-mix(in_srgb,var(--color-mid)_35%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-mid)_12%,var(--color-panel))] px-2.5 py-1.5">
            <span className="text-[11.5px] text-ink">
              Телефон подаёт звуковой сигнал на макс. громкости
            </span>
            <button
              type="button"
              onClick={() => setFinding(false)}
              className="shrink-0 rounded-md border border-line bg-panel px-2 py-0.5 text-[11px] text-ink hover:bg-[var(--color-hover)]"
            >
              Остановить
            </button>
          </div>
        ) : null}
      </section>

      {/* Последние фото и видео с телефона */}
      <section className={cardSurface}>
        <div className="flex items-center justify-between gap-2">
          <div className="flex min-w-0 items-center gap-2">
            <span className="text-[11px] text-faint">Последние фото и видео</span>
            <span className="inline-flex items-center rounded-full bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] px-[7px] py-px font-mono text-[10px] text-signal tabular-nums">
              {availableMedia.length}
            </span>
            {syncNote ? (
              <span className="truncate text-[10.5px] text-muted">{syncNote}</span>
            ) : null}
          </div>

          <div className="flex shrink-0 items-center gap-1">
            {hasRemoved ? (
              <button
                type="button"
                onClick={() => setRemovedIds({})}
                className="inline-flex items-center rounded-full border border-line bg-panel px-2 py-0.5 text-[10.5px] text-muted transition-[border-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] enabled:hover:text-ink"
              >
                Вернуть все
              </button>
            ) : null}
            <button
              type="button"
              disabled={!scenario.connected}
              onClick={() => setSyncNote("Обновлено · только что")}
              className="inline-flex items-center gap-1 rounded-full border border-line bg-panel px-2 py-0.5 text-[10.5px] text-muted transition-[border-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] enabled:hover:text-ink"
            >
              <RefreshGlyph />
              <span>Обновить</span>
            </button>
          </div>
        </div>

        {/* Фильтры галереи */}
        <div className="mt-2 grid grid-cols-4 gap-1">
          {MEDIA_FILTERS.map((tab) => {
            const active = mediaFilter === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                aria-pressed={active}
                onClick={() => setMediaFilter(tab.id)}
                className={
                  active
                    ? "flex items-center justify-center gap-1.5 rounded-lg border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-panel))] px-2 py-1 text-[11px] font-[500] text-signal transition-[border-color,background-color,color] duration-150"
                    : "flex items-center justify-center gap-1.5 rounded-lg border border-line bg-panel px-2 py-1 text-[11px] text-muted transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] enabled:hover:text-ink"
                }
              >
                <span>{tab.label}</span>
                <span className="font-mono text-[10px] opacity-75 tabular-nums">
                  {filterCount(tab.id)}
                </span>
              </button>
            );
          })}
        </div>

        {/* Сетка миниатюр */}
        {filteredMedia.length === 0 ? (
          <div className="mt-2.5 flex items-center justify-between gap-3 rounded-xl border border-line bg-panel px-3 py-3">
            <div className="min-w-0">
              <p className="m-0 text-[13px] text-ink">Нет фото и видео</p>
              <p className="m-0 mt-0.5 text-[11.5px] text-faint">
                В этом фильтре пока пусто или всё убрано из ленты предпросмотра.
              </p>
            </div>
            {hasRemoved ? (
              <button
                type="button"
                onClick={() => {
                  setRemovedIds({});
                  setMediaFilter("all");
                }}
                className="shrink-0 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-1.5 text-[11.5px] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
              >
                Вернуть демо
              </button>
            ) : null}
          </div>
        ) : (
          <div className="mt-2.5 grid grid-cols-3 gap-1.5">
            {filteredMedia.map((item) => {
              const saved = Boolean(savedIds[item.id]);
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => openPreview(item)}
                  aria-label={`${mediaKindBadge(item.kind)}: ${item.caption}`}
                  className="group relative aspect-[4/3] overflow-hidden rounded-[10px] border border-line bg-panel p-0 text-left transition-[border-color,transform] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_28%,var(--color-line))]"
                >
                  <MediaSceneArt scene={item.scene} />
                  <div
                    className="pointer-events-none absolute inset-0 bg-gradient-to-t from-black/75 via-transparent to-black/20"
                    aria-hidden="true"
                  />

                  <div className="pointer-events-none absolute top-1.5 right-1.5 left-1.5 flex items-center justify-between gap-1">
                    {item.kind === "video" && item.durationSec != null ? (
                      <span className="inline-flex items-center gap-1 rounded-md bg-black/65 px-1.5 py-0.5 font-mono text-[10px] leading-none text-white tabular-nums">
                        <SmallPlayGlyph />
                        {formatDuration(item.durationSec)}
                      </span>
                    ) : item.kind === "screenshot" ? (
                      <span className="inline-flex items-center rounded-md bg-black/65 px-1.5 py-0.5 text-[9.5px] leading-none text-white/90">
                        Скрин
                      </span>
                    ) : (
                      <span />
                    )}

                    {saved ? (
                      <span className="inline-flex items-center rounded-md bg-[#3c9a62]/90 px-1.5 py-0.5 text-[9.5px] leading-none font-[500] text-white">
                        На ПК
                      </span>
                    ) : null}
                  </div>

                  <div className="pointer-events-none absolute right-1.5 bottom-1 left-1.5 flex items-baseline justify-between gap-1">
                    <span className="truncate text-[10px] leading-tight font-[500] text-white/95">
                      {item.caption}
                    </span>
                  </div>
                </button>
              );
            })}
          </div>
        )}

        <p className="m-0 mt-2 text-[11px] text-faint">
          {scenario.connected
            ? "Нажми на любое фото или видео, чтобы открыть предпросмотр, скопировать или сохранить на ПК."
            : "Офлайн — показаны кэшированные миниатюры. Скачивание оригиналов станет доступно после подключения."}
        </p>
      </section>

      {/* Сетка состояния телефона 2x2 */}
      <div className="grid grid-cols-2 gap-2">
        <section className={cardSurface}>
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] text-faint">Wi-Fi</span>
            <span className={scenario.connected && scenario.wifiEnabled ? "text-signal" : "text-faint"}>
              <WifiGlyph bars={scenario.connected && scenario.wifiEnabled ? scenario.wifiBars : 0} />
            </span>
          </div>
          <p className="m-0 mt-1.5 truncate text-[14px] leading-[1.2] font-[520] tracking-[-0.01em] text-ink">
            {scenario.connected && scenario.wifiEnabled ? scenario.wifiSsid : "Не подключён"}
          </p>
          <p className="m-0 mt-1 truncate font-mono text-[11px] text-muted tabular-nums">
            {scenario.connected && scenario.wifiEnabled
              ? `${scenario.wifiBand} · ${scenario.wifiSpeedMbps ?? "—"} Мбит/с`
              : signalQuality(scenario.wifiBars, scenario.connected && scenario.wifiEnabled)}
          </p>
        </section>

        <section className={cardSurface}>
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] text-faint">Сотовая сеть</span>
            <span className={scenario.connected && scenario.cellularBars > 0 ? "text-signal" : "text-faint"}>
              <CellGlyph bars={scenario.connected ? scenario.cellularBars : 0} />
            </span>
          </div>
          <p className="m-0 mt-1.5 truncate text-[14px] leading-[1.2] font-[520] tracking-[-0.01em] text-ink">
            {scenario.connected
              ? `${scenario.cellularCarrier} · ${scenario.cellularType}`
              : `${scenario.cellularCarrier} · офлайн`}
          </p>
          <p className="m-0 mt-1 truncate font-mono text-[11px] text-muted">
            {scenario.connected
              ? `${signalQuality(scenario.cellularBars, true)} · SIM 1`
              : `был ${scenario.lastSeenLabel}`}
          </p>
        </section>

        <section className={cardSurface}>
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] text-faint">Bluetooth</span>
            <span className={scenario.connected && scenario.bluetoothEnabled ? "text-signal" : "text-faint"}>
              <BluetoothGlyph />
            </span>
          </div>
          <p className="m-0 mt-1.5 truncate text-[14px] leading-[1.2] font-[520] tracking-[-0.01em] text-ink">
            {!scenario.connected
              ? "Недоступно"
              : !scenario.bluetoothEnabled
                ? "Выключен"
                : scenario.bluetoothDevice ?? "Вкл · нет устр."}
          </p>
          <p className="m-0 mt-1 truncate font-mono text-[11px] text-muted tabular-nums">
            {scenario.connected && scenario.bluetoothEnabled && scenario.bluetoothDevice
              ? `${scenario.bluetoothBattery != null ? `${scenario.bluetoothBattery}% · ` : ""}кодек AAC`
              : scenario.connected && scenario.bluetoothEnabled
                ? "готов к подключению"
                : "радиомодуль неактивен"}
          </p>
        </section>

        <section className={cardSurface}>
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] text-faint">Система</span>
            <span className={scenario.connected && scenario.hotspotOn ? "text-mid" : "text-muted"}>
              <DeviceStateGlyph screenOn={scenario.connected && scenario.screenOn} />
            </span>
          </div>
          <p className="m-0 mt-1.5 truncate text-[14px] leading-[1.2] font-[520] tracking-[-0.01em] text-ink">
            {!scenario.connected
              ? "Нет синхронизации"
              : scenario.screenOn
                ? "Экран активен"
                : "Экран заблокирован"}
          </p>
          <p className="m-0 mt-1 truncate font-mono text-[11px] text-muted tabular-nums">
            {scenario.connected
              ? `АКБ ${scenario.batteryTempC ?? "—"}°C · Хотспот ${scenario.hotspotOn ? "вкл" : "выкл"}`
              : "последний снимок сохранён"}
          </p>
        </section>
      </div>

      {/* Сворачиваемая секция: Приложение-компаньон и связка (на потом) */}
      <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-1.5">
        <button
          type="button"
          className="flex w-full items-center justify-between gap-2 rounded-xl border-0 bg-transparent px-2 py-1.5 text-left transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
          aria-expanded={connOpen}
          onClick={() => setConnOpen((prev) => !prev)}
        >
          <span className="text-[13px] tracking-tight text-ink">
            Приложение-компаньон и связка
          </span>
          <span className="flex shrink-0 items-center gap-1.5">
            <span className="inline-flex items-center rounded-full bg-[color-mix(in_srgb,var(--color-mid)_16%,transparent)] px-[7px] py-px text-[10px] tracking-[0.01em] text-mid">
              на потом
            </span>
            <ExpandIcon open={connOpen} />
          </span>
        </button>

        {connOpen ? (
          <div className="mt-1 flex flex-col gap-3 px-2 pt-1 pb-2">
            <div className="flex flex-col gap-1.5">
              <span className="text-[11px] text-faint">Канал связи (план)</span>
              <div className="grid grid-cols-3 gap-1.5">
                {COMPANION_TRANSPORTS.map((item) => {
                  const active = transport === item.id;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      aria-pressed={active}
                      onClick={() => setTransport(item.id)}
                      className={
                        active
                          ? "rounded-lg border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-signal)_16%,var(--color-panel))] px-2 py-1.5 text-[11px] font-[500] text-signal transition-[border-color,background-color,color] duration-150"
                          : "rounded-lg border border-line bg-panel px-2 py-1.5 text-[11px] text-muted transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_18%,var(--color-line))] enabled:hover:text-ink"
                      }
                    >
                      {item.label}
                    </button>
                  );
                })}
              </div>
              <p className="m-0 text-[11px] leading-relaxed text-muted">{activeTransport.hint}</p>
            </div>

            <div className="rounded-xl border border-line bg-panel p-2.5">
              <p className="m-0 text-[11px] text-faint">Что будет отдавать приложение на Android</p>
              <p className="m-0 mt-1 text-[11.5px] leading-relaxed text-muted">
                • <span className="text-ink">MediaStore (READ_MEDIA_IMAGES / VIDEO)</span> — последние
                фото, видео и скриншоты, сжатые миниатюры и передача оригиналов по запросу.
              </p>
              <p className="m-0 mt-0.5 text-[11.5px] leading-relaxed text-muted">
                • <span className="text-ink">BatteryManager / ConnectivityManager</span> — заряд,
                быстрая зарядка, Wi-Fi SSID, сотовая сеть, Bluetooth и режим звонка.
              </p>
            </div>

            <div className="flex items-center gap-3 rounded-xl border border-line bg-panel p-2.5">
              <MockQrGlyph />
              <div className="min-w-0 flex-1">
                <span className="block text-[11px] text-faint">Код сопряжения (макет)</span>
                <p className="m-0 mt-0.5 font-mono text-[18px] leading-tight font-[520] tracking-[0.14em] text-ink tabular-nums">
                  482 917
                </p>
                <p className="m-0 mt-1 text-[11px] text-faint">
                  Отсканируй QR в Lumen Companion или введи код вручную.
                </p>
              </div>
            </div>

            <div className="flex items-center justify-between gap-2">
              <button
                type="button"
                disabled
                className="inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-[6px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)]"
              >
                Привязать телефон
              </button>
              <span className="text-[11px] text-faint">
                Компаньон и протокол будут добавлены позже
              </span>
            </div>
          </div>
        ) : null}
      </section>

      {/* Модальное окно предпросмотра фото/видео */}
      {previewItem ? (
        <div
          className="fixed inset-0 z-40 flex items-center justify-center p-[18px]"
          role="presentation"
        >
          <button
            type="button"
            className="absolute inset-0 cursor-default border-0 bg-void/70"
            aria-label="Закрыть предпросмотр"
            onClick={closePreview}
          />
          <div
            className="relative z-[1] flex max-h-[min(84vh,660px)] w-full max-w-[440px] flex-col overflow-hidden rounded-2xl border-2 border-line bg-panel shadow-[0_18px_48px_rgba(0,0,0,0.45)]"
            role="dialog"
            aria-modal="true"
            aria-label={previewItem.caption}
          >
            <div className="flex items-center justify-between gap-2 border-b border-line px-3 py-2.5">
              <div className="flex min-w-0 items-center gap-2">
                <span className="inline-flex shrink-0 items-center rounded-full bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] px-2 py-0.5 text-[10.5px] font-[500] text-signal">
                  {mediaKindBadge(previewItem.kind)}
                </span>
                <span className="truncate font-mono text-[11.5px] text-ink">
                  {previewItem.filename}
                </span>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  title="Предыдущий"
                  aria-label="Предыдущий"
                  disabled={filteredMedia.length <= 1}
                  onClick={() => stepPreview(-1)}
                  className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                >
                  ‹
                </button>
                <button
                  type="button"
                  title="Следующий"
                  aria-label="Следующий"
                  disabled={filteredMedia.length <= 1}
                  onClick={() => stepPreview(1)}
                  className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted enabled:hover:bg-[var(--color-hover)] enabled:hover:text-ink"
                >
                  ›
                </button>
                <button
                  type="button"
                  title="Закрыть"
                  aria-label="Закрыть"
                  onClick={closePreview}
                  className="inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink"
                >
                  ×
                </button>
              </div>
            </div>

            <div className="flex flex-col gap-3 overflow-auto p-3">
              <div className="relative aspect-[4/3] w-full overflow-hidden rounded-xl border border-line bg-surface">
                <MediaSceneArt scene={previewItem.scene} />
                {previewItem.kind === "video" && previewItem.durationSec != null ? (
                  <div className="absolute right-2 bottom-2 left-2 flex items-center gap-2 rounded-[10px] border border-white/15 bg-black/70 px-2.5 py-1.5 text-white">
                    <button
                      type="button"
                      onClick={() => setPreviewPlaying((v) => !v)}
                      aria-label={previewPlaying ? "Пауза" : "Воспроизвести видео"}
                      className="inline-flex size-7 shrink-0 items-center justify-center rounded-lg border border-white/20 bg-white/10 text-white hover:bg-white/20"
                    >
                      {previewPlaying ? <SmallPauseGlyph /> : <SmallPlayGlyph />}
                    </button>
                    <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-white/20">
                      <div
                        className="h-full rounded-full bg-white transition-[width] duration-200"
                        style={{
                          width: `${
                            previewItem.durationSec > 0
                              ? Math.min(100, (previewSec / previewItem.durationSec) * 100)
                              : 0
                          }%`,
                        }}
                      />
                    </div>
                    <span className="font-mono text-[10.5px] text-white/90 tabular-nums">
                      {formatDuration(previewSec)} / {formatDuration(previewItem.durationSec)}
                    </span>
                  </div>
                ) : null}
              </div>

              <div>
                <p className="m-0 text-[13.5px] font-[520] text-ink">{previewItem.caption}</p>
                <p className="m-0 mt-1 font-mono text-[11px] text-muted tabular-nums">
                  {previewItem.resolution} · {previewItem.sizeLabel} · {previewItem.takenAt}
                </p>
              </div>

              <div className="grid grid-cols-3 gap-1.5">
                <button
                  type="button"
                  disabled={!scenario.connected}
                  onClick={() => setPreviewFeedback("Скопировано в буфер (макет)")}
                  className="rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2 py-1.5 text-[12px] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
                >
                  Копировать
                </button>
                <button
                  type="button"
                  disabled={!scenario.connected}
                  onClick={() => {
                    setSavedIds((prev) => ({ ...prev, [previewItem.id]: true }));
                    setPreviewFeedback("Сохранено в Загрузки (макет)");
                  }}
                  className="rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2 py-1.5 text-[12px] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]"
                >
                  {savedIds[previewItem.id] ? "Сохранено" : "На ПК"}
                </button>
                <button
                  type="button"
                  onClick={() => {
                    const targetId = previewItem.id;
                    const remaining = filteredMedia.filter((item) => item.id !== targetId);
                    setRemovedIds((prev) => ({ ...prev, [targetId]: true }));
                    setPreviewPlaying(false);
                    setPreviewSec(0);
                    setPreviewFeedback("");
                    if (remaining.length > 0) {
                      const next =
                        remaining[Math.min(previewIndex, remaining.length - 1)] ?? remaining[0];
                      setPreviewId(next.id);
                    } else {
                      setPreviewId(null);
                    }
                  }}
                  className="rounded-[10px] border border-line bg-surface px-2 py-1.5 text-[12px] text-muted transition-[border-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-warn)_40%,var(--color-line))] enabled:hover:text-warn-soft"
                >
                  Убрать
                </button>
              </div>

              {previewFeedback ? (
                <p className="m-0 text-center text-[11.5px] text-signal">{previewFeedback}</p>
              ) : !scenario.connected ? (
                <p className="m-0 text-center text-[11px] text-faint">
                  Телефон не в сети — загрузка оригинала сейчас недоступна
                </p>
              ) : null}
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}

function MediaSceneArt({ scene }: { scene: MediaScene }) {
  switch (scene) {
    case "desk":
      return (
        <svg viewBox="0 0 160 120" className="size-full object-cover" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
          <defs>
            <linearGradient id="desk-bg" x1="0" y1="0" x2="1" y2="1">
              <stop offset="0%" stopColor="#1e2238" />
              <stop offset="100%" stopColor="#0f111a" />
            </linearGradient>
          </defs>
          <rect width="160" height="120" fill="url(#desk-bg)" />
          <rect x="28" y="20" width="104" height="58" rx="6" fill="#2a3254" stroke="#6c7ae0" strokeWidth="1.5" />
          <rect x="35" y="27" width="90" height="44" rx="3" fill="#171d33" />
          <path d="M44 40h40M44 48h62M44 56h28" stroke="#8ea2ff" strokeWidth="2.5" strokeLinecap="round" opacity="0.7" />
          <rect x="70" y="78" width="20" height="10" fill="#3a4262" />
          <rect x="52" y="88" width="56" height="4" rx="2" fill="#4f587a" />
          <rect x="32" y="98" width="96" height="8" rx="3" fill="#252a40" />
        </svg>
      );
    case "rain":
      return (
        <svg viewBox="0 0 160 120" className="size-full object-cover" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
          <defs>
            <linearGradient id="rain-bg" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="#16213e" />
              <stop offset="100%" stopColor="#1a1a2e" />
            </linearGradient>
          </defs>
          <rect width="160" height="120" fill="url(#rain-bg)" />
          <circle cx="42" cy="40" r="14" fill="#f59e0b" opacity="0.28" />
          <circle cx="42" cy="40" r="6" fill="#fbbf24" opacity="0.8" />
          <circle cx="114" cy="46" r="16" fill="#ef4444" opacity="0.22" />
          <circle cx="114" cy="46" r="5" fill="#f87171" opacity="0.85" />
          <path d="M0 78h160v42H0z" fill="#0f1526" />
          <path d="M38 82 26 120M114 82l16 38" stroke="#fbbf24" strokeWidth="2" opacity="0.35" />
          <path d="M24 14l-4 14M66 18l-4 14M98 12l-4 14M136 22l-4 14" stroke="#93c5fd" strokeWidth="1.2" strokeLinecap="round" opacity="0.4" />
        </svg>
      );
    case "chat":
      return (
        <svg viewBox="0 0 160 120" className="size-full object-cover" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
          <rect width="160" height="120" fill="#18181f" />
          <rect x="44" y="8" width="72" height="104" rx="10" fill="#23242e" stroke="#3c3f52" strokeWidth="1.5" />
          <rect x="52" y="20" width="42" height="14" rx="6" fill="#323544" />
          <rect x="66" y="40" width="42" height="18" rx="6" fill="#3b5bdb" />
          <rect x="52" y="64" width="48" height="22" rx="6" fill="#323544" />
          <rect x="58" y="71" width="32" height="6" rx="3" fill="#a5b4fc" opacity="0.85" />
        </svg>
      );
    case "sunset":
      return (
        <svg viewBox="0 0 160 120" className="size-full object-cover" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
          <defs>
            <linearGradient id="sunset-bg" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="#4c1d95" />
              <stop offset="55%" stopColor="#db2777" />
              <stop offset="100%" stopColor="#f59e0b" />
            </linearGradient>
          </defs>
          <rect width="160" height="120" fill="url(#sunset-bg)" />
          <circle cx="84" cy="68" r="20" fill="#fde68a" opacity="0.9" />
          <path d="M0 84q40-14 82-4t78 6v34H0Z" fill="#1f1635" />
          <path d="M0 96q50-8 94 2t66-4v26H0Z" fill="#120c21" />
        </svg>
      );
    case "board":
      return (
        <svg viewBox="0 0 160 120" className="size-full object-cover" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
          <rect width="160" height="120" fill="#121816" />
          <rect x="26" y="22" width="108" height="72" rx="8" fill="#1b3a2f" stroke="#34d399" strokeWidth="1.5" />
          <rect x="40" y="34" width="80" height="48" rx="4" fill="#0d1714" />
          <path d="M50 56h18l6-12 8 22 6-10h22" fill="none" stroke="#34d399" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" />
          <circle cx="122" cy="84" r="3" fill="#34d399" />
        </svg>
      );
    case "coffee":
      return (
        <svg viewBox="0 0 160 120" className="size-full object-cover" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
          <rect width="160" height="120" fill="#2c211b" />
          <circle cx="72" cy="64" r="30" fill="#443228" />
          <circle cx="72" cy="64" r="22" fill="#d6c7b8" />
          <circle cx="72" cy="64" r="17" fill="#5c3a21" />
          <path d="M98 58h8a6 6 0 0 1 0 12h-8" fill="none" stroke="#d6c7b8" strokeWidth="4" />
          <rect x="108" y="26" width="34" height="58" rx="4" fill="#d6c7b8" opacity="0.2" />
        </svg>
      );
    case "code":
      return (
        <svg viewBox="0 0 160 120" className="size-full object-cover" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
          <rect width="160" height="120" fill="#141820" />
          <rect x="38" y="10" width="84" height="100" rx="8" fill="#1d2430" stroke="#475569" strokeWidth="1.5" />
          <path d="M50 28h30M50 40h54M58 52h40M58 64h48M50 76h26M50 88h44" stroke="#38bdf8" strokeWidth="3" strokeLinecap="round" opacity="0.75" />
          <path d="M86 28h18M50 52h4M50 64h4" stroke="#f472b6" strokeWidth="3" strokeLinecap="round" opacity="0.85" />
        </svg>
      );
    case "street":
      return (
        <svg viewBox="0 0 160 120" className="size-full object-cover" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
          <defs>
            <linearGradient id="street-bg" x1="0" y1="0" x2="1" y2="1">
              <stop offset="0%" stopColor="#1e293b" />
              <stop offset="100%" stopColor="#0f172a" />
            </linearGradient>
          </defs>
          <rect width="160" height="120" fill="url(#street-bg)" />
          <rect x="24" y="24" width="44" height="96" fill="#0f172a" />
          <rect x="94" y="16" width="48" height="104" fill="#111827" />
          <rect x="52" y="34" width="56" height="22" rx="4" fill="#0ea5e9" opacity="0.25" stroke="#38bdf8" strokeWidth="1.5" />
          <path d="M62 45h36" stroke="#7dd3fc" strokeWidth="3" strokeLinecap="round" />
        </svg>
      );
  }
}

function PhoneGlyph() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round">
      <rect x="6" y="2" width="12" height="20" rx="2.5" />
      <path d="M10.5 18h3" />
    </svg>
  );
}

function BoltGlyph() {
  return (
    <svg width="11" height="11" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M13 2 4 14h7l-1 8 9-12h-7l1-8z" />
    </svg>
  );
}

function RingerGlyph({ mode }: { mode: RingerMode }) {
  if (mode === "silent") {
    return (
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <path d="M10.3 5A6 6 0 0 1 18 10.7v3.8l1.6 2a.5.5 0 0 1-.4.8H8" />
        <path d="M6 10.7V14l-1.6 2.5a.5.5 0 0 0 .4.8h5" />
        <path d="M10 20a2 2 0 0 0 4 0" />
        <path d="m3 3 18 18" />
      </svg>
    );
  }
  if (mode === "vibrate") {
    return (
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <rect x="8" y="4" width="8" height="16" rx="1.5" />
        <path d="M4 8v8" />
        <path d="M20 8v8" />
      </svg>
    );
  }
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9" />
      <path d="M10.3 21a1.94 1.94 0 0 0 3.4 0" />
    </svg>
  );
}

function MoonGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z" />
    </svg>
  );
}

function RingSearchGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M6.5 8.5a7.5 7.5 0 0 1 11 0" />
      <path d="M9 11a4 4 0 0 1 6 0" />
      <circle cx="12" cy="14" r="1.5" fill="currentColor" />
      <path d="M12 18v2" />
    </svg>
  );
}

function RefreshGlyph() {
  return (
    <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M21 12a9 9 0 0 1-15.4 6.4" />
      <path d="M3 12a9 9 0 0 1 15.4-6.4" />
      <path d="M18 2.5V8h-5.5" />
      <path d="M6 21.5V16h5.5" />
    </svg>
  );
}

function SmallPlayGlyph() {
  return (
    <svg width="9" height="9" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M7 5.2v13.6a.8.8 0 0 0 1.22.68l10.6-6.8a.8.8 0 0 0 0-1.36L8.22 4.52A.8.8 0 0 0 7 5.2Z" />
    </svg>
  );
}

function SmallPauseGlyph() {
  return (
    <svg width="10" height="10" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <rect x="6.5" y="5" width="4" height="14" rx="1" />
      <rect x="13.5" y="5" width="4" height="14" rx="1" />
    </svg>
  );
}

function WifiGlyph({ bars }: { bars: 0 | 1 | 2 | 3 | 4 }) {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M3 8.5a15 15 0 0 1 18 0" opacity={bars >= 4 ? 1 : 0.25} />
      <path d="M6.5 12a10 10 0 0 1 11 0" opacity={bars >= 3 ? 1 : 0.25} />
      <path d="M10 15.5a5 5 0 0 1 4 0" opacity={bars >= 2 ? 1 : 0.25} />
      <circle cx="12" cy="19" r="1" fill="currentColor" opacity={bars >= 1 ? 1 : 0.25} />
    </svg>
  );
}

function CellGlyph({ bars }: { bars: 0 | 1 | 2 | 3 | 4 }) {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <rect x="4" y="15" width="3" height="5" rx="0.8" opacity={bars >= 1 ? 1 : 0.25} />
      <rect x="9" y="12" width="3" height="8" rx="0.8" opacity={bars >= 2 ? 1 : 0.25} />
      <rect x="14" y="8" width="3" height="12" rx="0.8" opacity={bars >= 3 ? 1 : 0.25} />
      <rect x="19" y="4" width="3" height="16" rx="0.8" opacity={bars >= 4 ? 1 : 0.25} />
    </svg>
  );
}

function BluetoothGlyph() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="m7 7 10 10-5 5V2l5 5L7 17" />
    </svg>
  );
}

function DeviceStateGlyph({ screenOn }: { screenOn: boolean }) {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="6" y="2" width="12" height="20" rx="2.5" />
      {screenOn ? (
        <path d="M10 9h4M10 13h2" />
      ) : (
        <path d="M10 11h4v3h-4z" />
      )}
    </svg>
  );
}

function MockQrGlyph() {
  return (
    <svg
      width="56"
      height="56"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      className="shrink-0 rounded-lg border border-line bg-surface p-1.5 text-ink"
      aria-hidden="true"
    >
      <rect x="3" y="3" width="6" height="6" rx="1" />
      <rect x="15" y="3" width="6" height="6" rx="1" />
      <rect x="3" y="15" width="6" height="6" rx="1" />
      <rect x="5" y="5" width="2" height="2" fill="currentColor" stroke="none" />
      <rect x="17" y="5" width="2" height="2" fill="currentColor" stroke="none" />
      <rect x="5" y="17" width="2" height="2" fill="currentColor" stroke="none" />
      <path d="M12 4v3M12 10v4M12 17v4M4 12h4M11 12h2M16 12h5M15 15h2v2h4M15 20h3M19 19h2" />
    </svg>
  );
}
