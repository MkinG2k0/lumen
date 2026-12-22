import { useEffect, useState } from "react";
import { bambuApi, type BambuLink } from "@shared/api/bambu";

const inputClass = "lumen-input w-full rounded-[10px] border border-line bg-surface px-3 py-2 text-[13px] outline-none focus:border-signal";
const buttonClass = "lumen-btn rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-3 py-2 text-[12px] text-ink disabled:opacity-50";

export function BambuLinkForm({ onSaved }: { onSaved?: (link: BambuLink) => void }) {
  const [stored, setStored] = useState<BambuLink | null>(null);
  const [host, setHost] = useState("");
  const [serial, setSerial] = useState("");
  const [code, setCode] = useState("");
  const [note, setNote] = useState("");
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const [retry, setRetry] = useState(0);

  useEffect(() => {
    let alive = true;
    setError("");
    void bambuApi.bambuGet().then((cfg) => {
      if (!alive) return;
      setStored(cfg);
      setHost(cfg.host);
      setSerial(cfg.serial);
      setCode("");
    }).catch(() => { if (alive) setError("Не удалось загрузить настройки подключения"); });
    return () => { alive = false; };
  }, [retry]);

  const keepCode = Boolean(stored?.hasCode && stored.host === host.trim() && stored.serial === serial.trim());
  const canSubmit = stored !== null && host.trim() && serial.trim() && (code.trim() || keepCode);
  return (
    <form className="flex flex-col gap-2.5" onSubmit={(event) => {
      event.preventDefault();
      if (!canSubmit || saving) return;
      setSaving(true); setError(""); setNote("");
      void bambuApi.bambuSave(host, serial, code).then((link) => {
        setStored(link); setHost(link.host); setSerial(link.serial); setCode("");
        setNote("Сохранено. Lumen подключается к принтеру.");
        onSaved?.(link);
      }).catch((e: unknown) => setError(e instanceof Error ? e.message : "Не удалось сохранить соединение"))
        .finally(() => setSaving(false));
    }}>
      <p className="m-0 text-[11px] leading-relaxed text-muted">
        В настройках принтера найди IP, серийный номер и LAN Access Code. Менять сетевой режим не нужно, если локальный мониторинг уже работает.
        Компьютер и принтер должны быть в одной доверенной локальной сети. Lumen использует
        локальный TLS без проверки сертификата, как в виджете панели; облако не нужно.
      </p>
      {stored === null ? (
        <div className="text-[12px] text-muted">{error ? <><span role="alert">{error}</span>{" "}<button className={buttonClass} type="button" onClick={() => setRetry((n) => n + 1)}>Повторить</button></> : "Загрузка…"}</div>
      ) : (
        <>
          <label className="flex flex-col gap-1 text-[11px] text-muted">IP-адрес
            <input className={inputClass} value={host} placeholder="192.168.1.50" maxLength={64} required
              onChange={(e) => setHost(e.target.value)} autoComplete="off" disabled={saving} />
          </label>
          <label className="flex flex-col gap-1 text-[11px] text-muted">Серийный номер
            <input className={inputClass} value={serial} placeholder="Серийный номер принтера" maxLength={64} required
              onChange={(e) => setSerial(e.target.value)} autoComplete="off" disabled={saving} />
          </label>
          <label className="flex flex-col gap-1 text-[11px] text-muted">Access Code (код LAN)
            <input className={inputClass} type="password" value={code}
              placeholder={keepCode ? "Сохранён; пустое поле — оставить" : "Введите код"} maxLength={64}
              required={!keepCode} onChange={(e) => setCode(e.target.value)} autoComplete="new-password" disabled={saving} />
          </label>
          <button type="submit" className={buttonClass} disabled={!canSubmit || saving}>{saving ? "Сохраняем…" : "Сохранить и подключить"}</button>
          {note && <p role="status" className="m-0 text-[11px] text-muted">{note}</p>}
          {error && <p role="alert" className="m-0 text-[11px] text-warn">{error}</p>}
          <p className="m-0 text-[10px] text-faint">Настройки общие с виджетом физической панели. Код хранится через Windows DPAPI и не возвращается в интерфейс.</p>
        </>
      )}
    </form>
  );
}
