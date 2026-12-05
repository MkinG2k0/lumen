import { api, desktop } from "@shared/api";
import { ReloadIcon } from "./icons";

/** Сбрасывает страницу окна. В приложении это делает Rust, без участия зависшего JS. */
export function reloadWindow() {
  if (!desktop()) {
    window.location.reload();
    return;
  }
  void api.reloadWindow().catch(() => {
    window.location.reload();
  });
}

export function ReloadButton({ className = "" }: { className?: string }) {
  return (
    <button
      type="button"
      className={`inline-flex size-[26px] items-center justify-center rounded-[7px] border-0 bg-transparent p-0 text-muted hover:bg-[var(--color-hover)] hover:text-ink ${className}`}
      title="Перезагрузить окно. Если не нажимается — Ctrl+Alt+R"
      aria-label="Перезагрузить"
      onClick={() => reloadWindow()}
    >
      <ReloadIcon />
    </button>
  );
}
