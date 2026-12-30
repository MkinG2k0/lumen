import { useState } from "react";

import { DataSection } from "./data-section";
import { FeaturesSection } from "./features-section";
import { KeysSection } from "./keys-section";
import { NavOrderSection } from "./nav-order-section";
import { NotificationsSection } from "./notifications-section";
import { QuitSection } from "./quit-section";
import { ThemeSection } from "./theme-section";
import { UpdatesSection } from "./updates-section";
import { WindowSection } from "./window-section";

export function SettingsPage() {
  const [error, setError] = useState("");

  const run = (action: () => Promise<void>) => {
    setError("");
    void action().catch((reason: unknown) => {
      setError(reason instanceof Error ? reason.message : "Не сохранилось");
    });
  };

  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      {error ? (
        <section className="rounded-[14px] border border-[color-mix(in_srgb,var(--color-warn)_28%,transparent)] bg-[linear-gradient(180deg,var(--color-sheen),transparent_42%),var(--color-surface)] p-3">
          <p className="m-0 text-[12px] leading-relaxed text-muted">{error}</p>
        </section>
      ) : null}

      <ThemeSection run={run} onError={setError} />
      <WindowSection run={run} />
      <NotificationsSection run={run} />
      <FeaturesSection run={run} />
      <NavOrderSection />
      <KeysSection run={run} />
      <UpdatesSection />
      <DataSection run={run} />
      <QuitSection run={run} />
    </div>
  );
}
