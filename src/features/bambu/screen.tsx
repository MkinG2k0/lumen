import { useEffect, useState } from "react";
import { bambuApi, type BambuSnapshot, type BambuTray } from "@shared/api/bambu";
import { BambuLinkForm } from "@shared/ui/bambu-link-form";
import { printEstimate, duration, freshPrint, speedLabel, stateLabel, trayActive } from "./model";

const card = "rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3";
const CONNECTION: Record<BambuSnapshot["connection"], string> = {
  unconfigured: "Не настроено", connecting: "Подключение…", waiting: "Ожидание данных…",
  online: "В сети", offline: "Нет связи", error: "Ошибка настройки", disabled: "Выключено",
};

function degrees(value: number | null) {
  return value === null ? "—" : `${Math.round(value)}°`;
}
function Metric({ label, value, target }: { label: string; value: string; target?: string }) {
  return (
    <div className="min-w-0 rounded-[10px] border border-line bg-panel p-2.5">
      <div className="text-[11px] text-muted">{label}</div>
      <div className="mt-1 flex flex-wrap items-baseline gap-1 font-mono text-[19px] tracking-tight text-ink">
        {value}{target && <span className="text-[11px] text-muted">/ {target}</span>}
      </div>
    </div>
  );
}

function Spool({ tray, active, label }: { tray: BambuTray; active: boolean; label: string }) {
  const safeColor = tray.color && /^#[0-9a-f]{6}$/i.test(tray.color) ? tray.color : null;
  return (
    <div className={`min-w-0 rounded-[10px] border p-2.5 ${active ? "border-signal bg-panel" : "border-line bg-panel"}`}>
      <div className="flex items-center justify-between gap-1 text-[10px] text-muted">
        {label}{active && <span className="text-signal">Активен</span>}
      </div>
      <div className="mt-2 flex items-center gap-2">
        <span aria-label={safeColor ? `Цвет ${safeColor}` : "Цвет неизвестен"} className="size-7 shrink-0 rounded-full border border-line"
          style={{ backgroundColor: tray.empty ? "transparent" : safeColor ?? "var(--color-surface)" }} />
        <div className="min-w-0">
          <div className="truncate text-[12px] font-medium text-ink">{tray.empty ? "Пусто" : tray.material || "Неизвестно"}</div>
          <div className="text-[10px] text-muted">{tray.empty ? "—" : tray.remaining === null ? "Остаток неизвестен" : `${tray.remaining}% осталось`}</div>
        </div>
      </div>
      {tray.remaining !== null && !tray.empty && <div className="mt-2 h-1 overflow-hidden rounded-full bg-line"><div className="h-full rounded-full bg-signal" style={{ width: `${tray.remaining}%` }} /></div>}
    </div>
  );
}

export function BambuScreen() {
  const [status, setStatus] = useState<BambuSnapshot | null>(null);
  const [now, setNow] = useState(Date.now);
  const [showSettings, setShowSettings] = useState(false);
  const [refresh, setRefresh] = useState(0);
  useEffect(() => {
    let alive = true;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      if (document.visibilityState !== "hidden") {
        try {
          const value = await bambuApi.bambuStatus();
          if (alive) { setStatus(value); setNow(Date.now()); }
        } catch {
          if (alive) setStatus({ connection: "offline", message: "Не удалось получить состояние Lumen", updatedAt: null, print: null });
        }
      }
      if (alive) timer = setTimeout(poll, 2000);
    };
    void poll();
    return () => { alive = false; clearTimeout(timer); };
  }, [refresh]);

  const print = status && freshPrint(status, now);
  const connection = status?.connection === "online" && !print ? "offline" : status?.connection;
  const formRequired = connection === "unconfigured" || connection === "error";
  const formOpen = showSettings || formRequired;
  const estimate = status ? printEstimate(status, now) : null;

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      <section className={card}>
        <div className="flex items-center justify-between gap-2">
          <div>
            <div className="text-[10px] uppercase tracking-[.13em] text-faint">Bambu Lab · LAN</div>
            <h2 className="m-0 mt-1 text-[16px] font-semibold text-ink">3D-принтер</h2>
          </div>
          <span role="status" className="flex shrink-0 items-center gap-1.5 rounded-full border border-line px-2 py-1 text-[11px] text-muted">
            <span className={`size-1.5 rounded-full ${connection === "online" ? "bg-signal" : connection === "offline" || connection === "error" ? "bg-warn" : "bg-faint"}`} />
            {connection ? CONNECTION[connection] : "Загрузка…"}
          </span>
        </div>
        {status?.message && <p className="mb-0 mt-2 text-[11px] text-muted">{status.message}</p>}
        {connection === "offline" && !status?.message && <p className="mb-0 mt-2 text-[11px] text-muted">Нет свежих данных от принтера.</p>}
        {!formRequired && <button type="button" aria-expanded={formOpen} onClick={() => setShowSettings(!showSettings)}
          className="lumen-btn mt-2 rounded-[10px] border border-line bg-panel px-2.5 py-1.5 text-[11px] text-muted">
          {formOpen ? "Скрыть подключение" : "Настройки подключения"}
        </button>}
        {formOpen && <div className="mt-3 border-t border-line pt-3"><BambuLinkForm onSaved={() => {
          setStatus({ connection: "connecting", message: null, updatedAt: null, print: null });
          setShowSettings(false);
          setRefresh((n) => n + 1);
        }} /></div>}
      </section>
      {print ? (
        <>
          <section className={card}>
            <div className="flex items-center justify-between gap-2">
              <span className="text-[12px] font-medium text-signal">{stateLabel(print.state)}</span>
              <span className="font-mono text-[10px] text-faint">Слой {print.layer ?? "—"} / {print.layers ?? "—"}</span>
            </div>
            <div className="mt-2 break-words text-[13px] text-ink">{print.name || (print.state === "idle" ? "Нет активного задания" : "Название не получено")}</div>
            <div className="mt-3 flex items-end justify-between gap-2">
              <span className="font-mono text-[30px] leading-none tracking-tight text-ink">{print.pct === null ? "—" : `${print.pct}%`}</span>
              <span className="pb-0.5 text-[11px] text-muted">Осталось {estimate ? `≈ ${duration(estimate.remainingMinutes)}` : "—"}</span>
            </div>
            <div className="mt-2 h-2 overflow-hidden rounded-full bg-line" role="progressbar" aria-label="Прогресс печати" aria-valuenow={print.pct ?? undefined}>
              {print.pct !== null && <div className="h-full rounded-full bg-signal transition-[width]" style={{ width: `${print.pct}%` }} />}
            </div>
            <div className="mt-2 flex justify-between gap-2 text-[10px] text-muted"><span>Скорость: {speedLabel(print.speedLevel)}</span><span>{estimate ? `Примерно до ${estimate.clock}` : ""}</span></div>
          </section>
          <section className={card}>
            <h3 className="m-0 mb-2 text-[12px] font-medium text-ink">Температуры</h3>
            <div className="grid grid-cols-2 gap-2">
              <Metric label="Сопло" value={degrees(print.nozzle)} target={print.nozzleTarget === null ? undefined : degrees(print.nozzleTarget)} />
              <Metric label="Стол" value={degrees(print.bed)} target={print.bedTarget === null ? undefined : degrees(print.bedTarget)} />
              {print.chamber !== null && <Metric label="Камера" value={degrees(print.chamber)} />}
            </div>
          </section>
          {(print.printError || print.hms.length > 0) && <section className={card} role="alert">
            <div className="text-[12px] font-medium text-warn">Предупреждения принтера</div>
            {print.printError && <p className="mb-0 text-[11px] font-mono text-muted">Ошибка печати: {print.printError}</p>}
            {print.hms.map((code, index) => <p key={`${code}-${index}`} className="mb-0 text-[11px] font-mono text-muted">HMS: {code}</p>)}
          </section>}
          <section className={card}>
            <h3 className="m-0 mb-2 text-[12px] font-medium text-ink">Филамент</h3>
            {!print.ams.length && !print.external && <p className="m-0 text-[11px] text-muted">Принтер пока не передал данные о катушках.</p>}
            {print.ams.map((unit) => <div key={unit.id} className="mb-3 last:mb-0">
              <div className="mb-1.5 flex flex-wrap items-center justify-between gap-1 text-[11px] text-muted">
                <span>AMS {unit.id + 1}</span><span>{unit.humidity !== null ? `Влажность: уровень ${unit.humidity}` : ""}{unit.temperature !== null ? ` · ${degrees(unit.temperature)}` : ""}</span>
              </div>
              <div className="grid grid-cols-2 gap-2">{unit.trays.map((tray) => <Spool key={tray.id} tray={tray}
                label={`Слот ${tray.id + 1}`} active={trayActive(print.activeTray, unit.id, tray.id, tray.empty)} />)}</div>
            </div>)}
            {print.external && <Spool tray={print.external} label="Внешняя катушка" active={trayActive(print.activeTray, null, 254, print.external.empty)} />}
            <p className="m-0 mt-2 text-[10px] text-faint">Остаток отображается только если принтер сообщает его.</p>
          </section>
          <p className="m-0 px-1 text-[10px] text-faint">Обновлено: {status?.updatedAt ? new Date(status.updatedAt).toLocaleTimeString("ru-RU") : "—"} · Только мониторинг</p>
        </>
      ) : <section className={card}><p className="m-0 text-[12px] text-muted">Прогресс, температуры и филамент появятся после получения свежего отчёта. Команды управления печатью не отправляются.</p></section>}
    </div>
  );
}
