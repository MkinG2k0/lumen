import { useCallback, useEffect, useState } from "react";

import { api } from "@shared/api";
import type { ObsidianNote } from "@shared/model/types";
import { ObsidianView } from "./view";

export function ObsidianScreen({
  vaultPath,
  onOpenSettings,
  onSetVaultPath,
}: {
  vaultPath: string;
  onOpenSettings: () => void;
  onSetVaultPath: (path: string) => Promise<void>;
}) {
  const [notes, setNotes] = useState<ObsidianNote[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const refresh = useCallback(() => {
    setBusy(true);
    setError("");
    void api
      .obsidianList()
      .then((list) => {
        setNotes(list);
        setError("");
      })
      .catch((reason: unknown) => {
        setNotes([]);
        setError(reason instanceof Error ? reason.message : "Vault не прочитался");
      })
      .finally(() => setBusy(false));
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh, vaultPath]);

  return (
    <ObsidianView
      notes={notes}
      busy={busy}
      error={error}
      vaultPath={vaultPath}
      onRefresh={refresh}
      onOpenSettings={onOpenSettings}
      onSetVaultPath={onSetVaultPath}
      onRead={(path) => api.obsidianRead(path)}
      onWrite={(path, text) => api.obsidianWrite(path, text)}
      onAsset={(name, fromNote) => api.obsidianAsset(name, fromNote)}
    />
  );
}
