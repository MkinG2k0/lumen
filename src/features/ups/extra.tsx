import { useEffect, useRef, useState, type ReactNode } from "react";

import type { UpsLink, UpsStatus } from "@shared/model/types";
import { ExpandIcon } from "@shared/ui";

const TEST_COMMANDS = [
  { id: "test.battery.start.quick", label: "Быстрый", arg: undefined },
  { id: "test.battery.start", label: "10 мин", arg: "10" },
  { id: "test.battery.start.deep", label: "Глубокий", arg: undefined },
  { id: "test.battery.stop", label: "Стоп", arg: undefined },
] as const;

const POWER_COMMANDS = [
  { id: "shutdown.return", label: "Выкл. с возвратом" },
  { id: "shutdown.stayoff", label: "Выкл. без возврата" },
  { id: "shutdown.default", label: "Штатное выкл." },
  { id: "shutdown.stop", label: "Отменить выкл." },
  { id: "load.off", label: "Откл. нагрузку" },
  { id: "load.on", label: "Вкл. нагрузку" },
] as const;

const buttonClass =
  "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-glyph-edge bg-gradient-to-b from-soft-btn to-glyph px-2.5 py-[6px] text-[12px] tracking-[0.01em] text-ink shadow-[inset_0_1px_0_var(--color-sheen)] transition-[border-color,background-color,color] duration-150 enabled:hover:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))]";

const inputClass =
  "w-full rounded-xl border border-line bg-panel px-2.5 py-2 text-[12px] text-ink outline-none transition-[border-color] duration-150 placeholder:text-faint focus:border-[color-mix(in_srgb,var(--color-ink)_22%,var(--color-line))] disabled:opacity-55";

export function UpsExtraSection({
  status,
  link,
  showTemperature = false,
  onToggleTemperature,
  onSaveLink,
  onCommand,
  onSetVar,
}: {
  status: UpsStatus | null;
  link?: UpsLink;
  showTemperature?: boolean;
  onToggleTemperature?: (value: boolean) => Promise<void>;
  onSaveLink?: (next: UpsLink) => Promise<void>;
  onCommand?: (command: string, arg?: string) => Promise<string>;
  onSetVar?: (name: string, value: string) => Promise<string>;
}) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [notice, setNotice] = useState<{ kind: "ok" | "err"; text: string } | null>(null);
  const [confirmCmd, setConfirmCmd] = useState<string | null>(null);

  const serverShutdown = status?.delayShutdown != null ? String(status.delayShutdown) : "";
  const serverStart = status?.delayStart != null ? String(status.delayStart) : "";
  const prevShutdownRef = useRef(serverShutdown);
  const prevStartRef = useRef(serverStart);
  const [delayShutdown, setDelayShutdown] = useState(serverShutdown);
  const [delayStart, setDelayStart] = useState(serverStart);

  const [host, setHost] = useState(link?.host ?? "127.0.0.1");
  const [port, setPort] = useState(String(link?.port ?? 3493));
  const [name, setName] = useState(link?.name ?? "exegate");
  const [seconds, setSeconds] = useState(String(Math.round((link?.pollMs ?? 5000) / 1000)));
  const [user, setUser] = useState(link?.user ?? "");
  const [password, setPassword] = useState(link?.password ?? "");

  useEffect(() => {
    if (prevShutdownRef.current !== serverShutdown) {
      if (delayShutdown === prevShutdownRef.current) {
        setDelayShutdown(serverShutdown);
      }
      prevShutdownRef.current = serverShutdown;
    }
  }, [serverShutdown, delayShutdown]);

  useEffect(() => {
    if (prevStartRef.current !== serverStart) {
      if (delayStart === prevStartRef.current) {
        setDelayStart(serverStart);
      }
      prevStartRef.current = serverStart;
    }
  }, [serverStart, delayStart]);

  useEffect(() => {
    if (!link) return;
    setHost(link.host);
    setPort(String(link.port));
    setName(link.name);
    setSeconds(String(Math.round(link.pollMs / 1000)));
    setUser(link.user);
    setPassword(link.password);
  }, [link]);

  useEffect(() => {
    if (!confirmCmd) return;
    const timer = window.setTimeout(() => setConfirmCmd(null), 5_000);
    return () => window.clearTimeout(timer);
  }, [confirmCmd]);

  const commands = status?.commands ?? [];
  const rwVars = status?.rwVars ?? [];
  const canEditShutdown = rwVars.includes("ups.delay.shutdown");
  const canEditStart = rwVars.includes("ups.delay.start");

  const runTask = (key: string, task: () => Promise<string>) => {
    setBusy(key);
    setNotice(null);
    void task()
      .then((text) => setNotice({ kind: "ok", text }))
      .catch((reason: unknown) =>
        setNotice({
          kind: "err",
          text: reason instanceof Error ? reason.message : "Не удалось выполнить",
        }),
      )
      .finally(() => setBusy(null));
  };

  const beeperCommand = commands.includes("beeper.toggle")
    ? "beeper.toggle"
    : status?.beeperStatus === "disabled" && commands.includes("beeper.enable")
      ? "beeper.enable"
      : status?.beeperStatus === "enabled" && commands.includes("beeper.disable")
        ? "beeper.disable"
        : null;
  const availableTests = TEST_COMMANDS.filter((item) => commands.includes(item.id));
  const availablePower = POWER_COMMANDS.filter((item) => commands.includes(item.id));
  const hasControls =
    Boolean(onCommand) &&
    status != null &&
    (beeperCommand != null ||
      status.beeperStatus != null ||
      availableTests.length > 0 ||
      availablePower.length > 0);

  const hasDelays =
    status != null &&
    (status.delayShutdown != null || status.delayStart != null || canEditShutdown || canEditStart);
  const delaysChanged =
    (canEditShutdown && delayShutdown.trim() !== serverShutdown) ||
    (canEditStart && delayStart.trim() !== serverStart);

  const applyDelays = () => {
    if (!onSetVar || !delaysChanged) return;
    runTask("delays", async () => {
      const updates: Array<[string, string]> = [];
      if (canEditShutdown && delayShutdown.trim() !== serverShutdown) {
        updates.push(["ups.delay.shutdown", delayShutdown.trim()]);
      }
      if (canEditStart && delayStart.trim() !== serverStart) {
        updates.push(["ups.delay.start", delayStart.trim()]);
      }
      for (const [, raw] of updates) {
        const num = Number(raw);
        if (!Number.isInteger(num) || num < 0 || num > 3600) {
          throw new Error("Задержка: целое число от 0 до 3600 секунд");
        }
      }
      let message = "Задержки сохранены";
      for (const [varName, raw] of updates) {
        message = await onSetVar(varName, raw);
      }
      return message;
    });
  };

  const toggleTemperature = () => {
    if (!onToggleTemperature || busy != null) return;
    setBusy("temperature");
    setNotice(null);
    void onToggleTemperature(!showTemperature)
      .catch((reason: unknown) =>
        setNotice({
          kind: "err",
          text: reason instanceof Error ? reason.message : "Не удалось сохранить",
        }),
      )
      .finally(() => setBusy(null));
  };

  const saveLink = () => {
    if (!onSaveLink) return;
    runTask("link", async () => {
      const portNumber = Number(port);
      const pollSeconds = Number(seconds);
      if (!Number.isInteger(portNumber) || portNumber < 1 || portNumber > 65535) {
        throw new Error("Порт от 1 до 65535");
      }
      if (!Number.isFinite(pollSeconds) || pollSeconds < 1 || pollSeconds > 60) {
        throw new Error("Интервал от 1 до 60 секунд");
      }
      await onSaveLink({
        host: host.trim(),
        port: portNumber,
        name: name.trim(),
        pollMs: Math.round(pollSeconds * 1000),
        user: user.trim(),
        password,
      });
      return "Подключение к NUT сохранено";
    });
  };

  const badges: Array<{ text: string; tone: "neutral" | "signal" | "warn" }> = [];
  if (status?.boost || status?.trim) badges.push({ text: "AVR", tone: "signal" });
  if (status?.calibrating) badges.push({ text: "тест", tone: "signal" });
  if (status?.replaceBattery || status?.forcedShutdown) badges.push({ text: "внимание", tone: "warn" });
  if (status?.beeperStatus === "disabled") badges.push({ text: "звук выкл", tone: "neutral" });

  const nominalRows = status ? buildNominalRows(status) : [];
  const driverRows = status ? buildDriverRows(status) : [];

  return (
    <section className="rounded-[14px] border border-line bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-1.5">
      <button
        type="button"
        className="flex w-full items-center justify-between gap-2 rounded-xl border-0 bg-transparent px-2 py-1.5 text-left transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)]"
        aria-expanded={open}
        onClick={() => {
          setOpen((prev) => {
            if (prev) setConfirmCmd(null);
            return !prev;
          });
        }}
      >
        <span className="text-[13px] tracking-tight text-ink">Дополнительные настройки</span>
        <span className="flex shrink-0 items-center gap-1.5">
          {badges.map((badge) => (
            <span
              key={badge.text}
              className={[
                "inline-flex items-center rounded-full px-[7px] py-px text-[10px] tracking-[0.01em]",
                badge.tone === "signal"
                  ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal"
                  : badge.tone === "warn"
                    ? "bg-[color-mix(in_srgb,var(--color-warn)_18%,transparent)] text-warn"
                    : "bg-[var(--color-hover)] text-muted",
              ].join(" ")}
            >
              {badge.text}
            </span>
          ))}
          <ExpandIcon open={open} />
        </span>
      </button>

      {open ? (
        <div className="mt-1 flex flex-col gap-3 px-2 pt-1 pb-2">
          {notice ? (
            <p
              className={[
                "m-0 rounded-lg border px-2.5 py-1.5 text-[11px] leading-relaxed",
                notice.kind === "err"
                  ? "border-[color-mix(in_srgb,var(--color-warn)_35%,transparent)] bg-[color-mix(in_srgb,var(--color-warn)_10%,transparent)] text-warn-soft"
                  : "border-line bg-panel text-muted",
              ].join(" ")}
            >
              {notice.text}
            </p>
          ) : null}

          {hasControls && status && onCommand ? (
            <SectionBlock title="Управление">
              {beeperCommand != null || status.beeperStatus != null ? (
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <span className="text-[12px] text-ink">Зуммер (пищалка)</span>
                    <span
                      className={[
                        "inline-flex items-center rounded-full px-[7px] py-px text-[10px]",
                        status.beeperStatus === "enabled"
                          ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal"
                          : "bg-[var(--color-hover)] text-muted",
                      ].join(" ")}
                    >
                      {status.beeperStatus === "enabled"
                        ? "вкл"
                        : status.beeperStatus === "disabled"
                          ? "выкл"
                          : status.beeperStatus ?? "—"}
                    </span>
                  </div>
                  {beeperCommand ? (
                    <button
                      type="button"
                      className={buttonClass}
                      disabled={busy != null}
                      onClick={() => runTask("beeper", () => onCommand(beeperCommand))}
                    >
                      {busy === "beeper"
                        ? "…"
                        : status.beeperStatus === "disabled"
                          ? "Включить"
                          : "Переключить"}
                    </button>
                  ) : null}
                </div>
              ) : null}

              {availableTests.length > 0 ? (
                <div className="flex flex-col gap-1.5">
                  <span className="text-[11px] text-faint">Тест батареи</span>
                  <div className="flex flex-wrap gap-1.5">
                    {availableTests.map((cmd) => (
                      <button
                        key={cmd.id}
                        type="button"
                        className={buttonClass}
                        disabled={busy != null}
                        onClick={() => runTask(cmd.id, () => onCommand(cmd.id, cmd.arg))}
                      >
                        {busy === cmd.id ? "…" : cmd.label}
                      </button>
                    ))}
                  </div>
                </div>
              ) : null}

              {availablePower.length > 0 ? (
                <div className="flex flex-col gap-1.5">
                  <span className="text-[11px] text-faint">
                    Питание и выключение · повторный клик подтверждает действие
                  </span>
                  <div className="flex flex-wrap gap-1.5">
                    {availablePower.map((cmd) => {
                      const armed = confirmCmd === cmd.id;
                      return (
                        <button
                          key={cmd.id}
                          type="button"
                          className={
                            armed
                              ? "inline-flex items-center justify-center gap-1.5 rounded-[10px] border border-[color-mix(in_srgb,var(--color-warn)_55%,var(--color-line))] bg-[color-mix(in_srgb,var(--color-warn)_14%,transparent)] px-2.5 py-[6px] text-[12px] tracking-[0.01em] text-warn transition-[border-color,background-color,color] duration-150"
                              : buttonClass
                          }
                          disabled={busy != null}
                          onClick={() => {
                            if (!armed) {
                              setConfirmCmd(cmd.id);
                              return;
                            }
                            setConfirmCmd(null);
                            runTask(cmd.id, () => onCommand(cmd.id));
                          }}
                        >
                          {busy === cmd.id ? "…" : armed ? `Точно: ${cmd.label}?` : cmd.label}
                        </button>
                      );
                    })}
                  </div>
                </div>
              ) : null}
            </SectionBlock>
          ) : null}

          {hasDelays ? (
            <SectionBlock title="Задержки NUT">
              <div className="grid grid-cols-2 gap-2">
                <FieldInput
                  label="Выключение, с"
                  value={delayShutdown}
                  onChange={setDelayShutdown}
                  placeholder="30"
                  disabled={!canEditShutdown || !onSetVar || busy != null}
                  inputMode="numeric"
                />
                <FieldInput
                  label="Запуск, с"
                  value={delayStart}
                  onChange={setDelayStart}
                  placeholder="180"
                  disabled={!canEditStart || !onSetVar || busy != null}
                  inputMode="numeric"
                />
              </div>
              {onSetVar && (canEditShutdown || canEditStart) ? (
                <button
                  type="button"
                  className={`${buttonClass} self-start`}
                  disabled={!delaysChanged || busy != null}
                  onClick={applyDelays}
                >
                  {busy === "delays" ? "Сохраняю…" : "Применить"}
                </button>
              ) : null}
            </SectionBlock>
          ) : null}

          {status ? (
            <SectionBlock title="Дополнительные статусы">
              <div className="flex flex-col gap-1">
                <IndicatorRow label="AVR повышение (BOOST)" on={Boolean(status.boost)} tone="mid" />
                <IndicatorRow label="AVR понижение (TRIM)" on={Boolean(status.trim)} tone="mid" />
                <IndicatorRow
                  label="Тест / калибровка (CAL)"
                  on={Boolean(status.calibrating)}
                  tone="ok"
                />
                <IndicatorRow label="Обход (BYPASS)" on={Boolean(status.bypass)} tone="mid" />
                <IndicatorRow
                  label="Замена батареи (RB)"
                  on={Boolean(status.replaceBattery)}
                  tone="warn"
                />
                <IndicatorRow
                  label="Принуд. выкл. (FSD)"
                  on={Boolean(status.forcedShutdown)}
                  tone="warn"
                />
                {status.inputVoltageFault != null ? (
                  <InfoRow
                    label="Сбой входа (последний)"
                    value={`${round1(status.inputVoltageFault)} В`}
                  />
                ) : null}
              </div>
            </SectionBlock>
          ) : null}

          {nominalRows.length > 0 ? (
            <SectionBlock title="Номиналы и пороги">
              <div className="flex flex-col gap-1">
                {nominalRows.map((row) => (
                  <InfoRow key={row.label} label={row.label} value={row.value} />
                ))}
              </div>
            </SectionBlock>
          ) : null}

          {driverRows.length > 0 ? (
            <SectionBlock title="Драйвер и USB">
              <div className="flex flex-col gap-1">
                {driverRows.map((row) => (
                  <InfoRow key={row.label} label={row.label} value={row.value} />
                ))}
              </div>
            </SectionBlock>
          ) : null}

          {onToggleTemperature ? (
            <SectionBlock title="Отображение">
              <button
                type="button"
                className="flex w-full items-center justify-between gap-3 rounded-xl border-0 bg-transparent px-1 py-1.5 text-left transition-[background-color] duration-150 enabled:hover:bg-[var(--color-hover)] disabled:opacity-55"
                aria-pressed={Boolean(showTemperature)}
                disabled={busy != null}
                onClick={toggleTemperature}
              >
                <span className="min-w-0">
                  <span className="block text-[12px] text-ink">Показывать температуру</span>
                  <span className="mt-0.5 block text-[11px] leading-relaxed text-faint">
                    Карточка на экране и строка в трее. По умолчанию выкл — многие модели отдают
                    постоянную заглушку.
                  </span>
                </span>
                <span
                  className={[
                    "inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-[11px] leading-none",
                    showTemperature
                      ? "bg-[color-mix(in_srgb,var(--color-signal)_14%,transparent)] text-signal"
                      : "bg-[var(--color-hover)] text-muted",
                  ].join(" ")}
                >
                  {showTemperature ? "вкл" : "выкл"}
                </span>
              </button>
            </SectionBlock>
          ) : null}

          {link && onSaveLink ? (
            <SectionBlock title="Подключение к службе NUT">
              <div className="grid grid-cols-2 gap-2">
                <FieldInput
                  label="Сервер"
                  value={host}
                  onChange={setHost}
                  placeholder="127.0.0.1"
                  disabled={busy != null}
                />
                <FieldInput
                  label="Порт"
                  value={port}
                  onChange={setPort}
                  placeholder="3493"
                  disabled={busy != null}
                  inputMode="numeric"
                />
                <FieldInput
                  label="Имя ИБП"
                  value={name}
                  onChange={setName}
                  placeholder="exegate"
                  disabled={busy != null}
                />
                <FieldInput
                  label="Интервал, с"
                  value={seconds}
                  onChange={setSeconds}
                  placeholder="5"
                  disabled={busy != null}
                  inputMode="numeric"
                />
                <FieldInput
                  label="Логин"
                  value={user}
                  onChange={setUser}
                  placeholder="не обязателен"
                  disabled={busy != null}
                />
                <FieldInput
                  label="Пароль"
                  value={password}
                  onChange={setPassword}
                  placeholder=""
                  type="password"
                  disabled={busy != null}
                />
              </div>
              <button
                type="button"
                className={`${buttonClass} self-start`}
                disabled={busy != null}
                onClick={saveLink}
              >
                {busy === "link" ? "Сохраняю…" : "Сохранить"}
              </button>
            </SectionBlock>
          ) : null}
        </div>
      ) : null}
    </section>
  );
}

function SectionBlock({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2 border-t border-line pt-2.5 first:border-t-0 first:pt-0">
      <span className="text-[11px] text-faint">{title}</span>
      {children}
    </div>
  );
}

function IndicatorRow({
  label,
  on,
  tone,
}: {
  label: string;
  on: boolean;
  tone: "ok" | "mid" | "warn";
}) {
  const onClass =
    tone === "warn"
      ? "border-transparent bg-warn"
      : tone === "mid"
        ? "border-transparent bg-mid"
        : "border-transparent bg-[#3c9a62]";
  return (
    <div className="flex items-center justify-between gap-3 py-0.5">
      <span className="text-[12px] text-ink">{label}</span>
      <span
        className={["size-3.5 shrink-0 rounded-[3px] border", on ? onClass : "border-line bg-transparent"].join(
          " ",
        )}
        aria-label={on ? `${label}: да` : `${label}: нет`}
      />
    </div>
  );
}

function InfoRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-3 py-0.5">
      <span className="text-[12px] text-muted">{label}</span>
      <span className="text-right font-mono text-[12px] text-ink tabular-nums">{value}</span>
    </div>
  );
}

function FieldInput({
  label,
  value,
  onChange,
  placeholder,
  disabled,
  type = "text",
  inputMode,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  placeholder: string;
  disabled?: boolean;
  type?: "text" | "password";
  inputMode?: "numeric";
}) {
  return (
    <label className="flex flex-col gap-1">
      <span className="text-[11px] text-faint">{label}</span>
      <input
        className={inputClass}
        type={type}
        inputMode={inputMode}
        autoComplete="off"
        spellCheck={false}
        placeholder={placeholder}
        disabled={disabled}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    </label>
  );
}

function buildNominalRows(status: UpsStatus): Array<{ label: string; value: string }> {
  const rows: Array<{ label: string; value: string }> = [];
  if (status.upsType) rows.push({ label: "Тип", value: status.upsType });
  if (status.realpowerNominal != null) {
    rows.push({ label: "Мощность", value: `${status.realpowerNominal} Вт` });
  }
  const inputParts: string[] = [];
  if (status.inputVoltageNominal != null) inputParts.push(`${round1(status.inputVoltageNominal)} В`);
  if (status.inputFrequencyNominal != null) {
    inputParts.push(`${round1(status.inputFrequencyNominal)} Гц`);
  }
  if (status.inputCurrentNominal != null) inputParts.push(`${round1(status.inputCurrentNominal)} А`);
  if (inputParts.length > 0) {
    rows.push({ label: "Вход номинал", value: inputParts.join(" · ") });
  }
  if (status.batteryVoltageNominal != null) {
    rows.push({ label: "Батарея номинал", value: `${round1(status.batteryVoltageNominal)} В` });
  }
  if (status.batteryVoltageLow != null || status.batteryVoltageHigh != null) {
    const low = status.batteryVoltageLow != null ? `${round1(status.batteryVoltageLow)} В` : "—";
    const high = status.batteryVoltageHigh != null ? `${round1(status.batteryVoltageHigh)} В` : "—";
    rows.push({ label: "Пороги батареи", value: `${low} — ${high}` });
  }
  return rows;
}

function buildDriverRows(status: UpsStatus): Array<{ label: string; value: string }> {
  const rows: Array<{ label: string; value: string }> = [];
  if (status.driverName) {
    const ver = status.driverVersion ? ` ${status.driverVersion}` : "";
    const sub = status.driverSubdriver ? ` (${status.driverSubdriver})` : "";
    rows.push({ label: "Драйвер", value: `${status.driverName}${ver}${sub}` });
  }
  if (status.driverProtocol) rows.push({ label: "Протокол", value: status.driverProtocol });
  if (status.driverState) rows.push({ label: "Состояние", value: status.driverState });
  if (status.driverPollInterval != null || status.driverPollFreq != null) {
    const poll =
      status.driverPollInterval != null ? `${status.driverPollInterval} с` : "—";
    const freq =
      status.driverPollFreq != null ? ` / ${status.driverPollFreq} с` : "";
    rows.push({ label: "Опрос NUT", value: `${poll}${freq}` });
  }
  if (status.vendorId || status.productId) {
    rows.push({
      label: "USB ID",
      value: `${status.vendorId ?? "????"}:${status.productId ?? "????"}`,
    });
  }
  return rows;
}

function round1(value: number): string {
  const rounded = Math.round(value * 10) / 10;
  return Number.isInteger(rounded) ? String(rounded) : rounded.toFixed(1);
}
