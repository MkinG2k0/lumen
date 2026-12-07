import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { api } from "@shared/api";
import { isString } from "@shared/lib/guards";

type Payload = { title?: string; text?: string; ok?: boolean };

export function CopyToast() {
  const [title, setTitle] = useState("");
  const [text, setText] = useState("");
  const [ok, setOk] = useState(true);

  useEffect(() => {
    const sub = listen<Payload>("copied-show", (event) => {
      const payload = event.payload;
      setOk(payload?.ok !== false);
      setTitle(isString(payload?.title) ? payload.title.trim() : "");
      setText(isString(payload?.text) ? payload.text : "");
    });
    return () => {
      void sub.then((stop) => stop());
    };
  }, []);

  const heading = title || (ok ? "Скопировано" : "Не скопировалось");

  return (
    <button
      type="button"
      className={
        ok
          ? "flex h-full w-full appearance-none flex-col gap-1.5 rounded-[18px] border border-line bg-panel px-3.5 py-3 text-left text-ink shadow-[0_16px_40px_rgba(0,0,0,0.38)]"
          : "flex h-full w-full appearance-none flex-col gap-1.5 rounded-[18px] border border-[color-mix(in_srgb,var(--color-warn)_45%,var(--color-line))] bg-panel px-3.5 py-3 text-left text-ink shadow-[0_16px_40px_rgba(0,0,0,0.38)]"
      }
      onClick={() => void api.hide()}
    >
      <span className="text-[11px] tracking-[0.04em] text-faint uppercase">{heading}</span>
      <span className="line-clamp-4 text-[13px] leading-[1.35] whitespace-pre-wrap">{text}</span>
    </button>
  );
}
