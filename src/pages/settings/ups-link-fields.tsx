import { useEffect, useState } from "react";

import { applyUpsLink, useMainState } from "@entities/app";
import { primaryButtonClass, settingsInputClass } from "./controls";

export function UpsLinkFields({
  run,
}: {
  run: (action: Promise<void>) => void;
}) {
  const state = useMainState();
  const [host, setHost] = useState(state.ups.host);
  const [port, setPort] = useState(String(state.ups.port));
  const [name, setName] = useState(state.ups.name);
  const [seconds, setSeconds] = useState(String(Math.round(state.ups.pollMs / 1000)));
  const [user, setUser] = useState(state.ups.user);
  const [password, setPassword] = useState(state.ups.password);

  useEffect(() => {
    setHost(state.ups.host);
    setPort(String(state.ups.port));
    setName(state.ups.name);
    setSeconds(String(Math.round(state.ups.pollMs / 1000)));
    setUser(state.ups.user);
    setPassword(state.ups.password);
  }, [state.ups]);

  const save = () => {
    const portNumber = Number(port);
    const pollSeconds = Number(seconds);
    if (!Number.isInteger(portNumber) || portNumber < 1 || portNumber > 65535) {
      run(Promise.reject(new Error("Порт от 1 до 65535")));
      return;
    }
    if (!Number.isFinite(pollSeconds) || pollSeconds < 1 || pollSeconds > 60) {
      run(Promise.reject(new Error("Интервал от 1 до 60 секунд")));
      return;
    }
    run(
      applyUpsLink(state, {
        host: host.trim(),
        port: portNumber,
        name: name.trim(),
        pollMs: Math.round(pollSeconds * 1000),
        user: user.trim(),
        password,
      }),
    );
  };

  return (
    <div className="flex flex-col gap-2 border-t border-line pt-3">
      <span className="block text-[13px] text-ink">Служба NUT</span>
      <span className="block text-[12px] leading-relaxed text-faint">
        Порта мало: нужен адрес службы, её TCP-порт и имя ИБП из ups.conf. Логин оставьте пустым,
        если этот компьютер пускает без пароля.
      </span>
      <Field label="Сервер" value={host} onChange={setHost} placeholder="127.0.0.1" />
      <Field label="Порт" value={port} onChange={setPort} placeholder="3493" />
      <Field label="Имя ИБП" value={name} onChange={setName} placeholder="exegate" />
      <Field label="Интервал, с" value={seconds} onChange={setSeconds} placeholder="5" />
      <Field label="Логин" value={user} onChange={setUser} placeholder="не обязателен" />
      <label className="flex flex-col gap-1">
        <span className="text-[12px] text-faint">Пароль</span>
        <input
          className={settingsInputClass}
          type="password"
          autoComplete="off"
          spellCheck={false}
          value={password}
          onChange={(event) => setPassword(event.target.value)}
        />
      </label>
      <button type="button" className={`${primaryButtonClass} self-start`} onClick={save}>
        Сохранить
      </button>
    </div>
  );
}

function Field({
  label,
  value,
  onChange,
  placeholder,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  placeholder: string;
}) {
  return (
    <label className="flex flex-col gap-1">
      <span className="text-[12px] text-faint">{label}</span>
      <input
        className={settingsInputClass}
        spellCheck={false}
        placeholder={placeholder}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    </label>
  );
}
