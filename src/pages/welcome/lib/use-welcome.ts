import { useCallback, useState } from "react";

import { api } from "@shared/api";
import type { FeatureId, Features, WindowPrefs } from "@shared/model/types";
import { welcomeFeatures } from "./welcome-features";

type WelcomePhase = "pending" | "open" | "closed";

interface WelcomeState {
  phase: WelcomePhase;
  pick: Features;
  busy: boolean;
  resolve: (welcomed: boolean | undefined) => void;
  toggle: (id: FeatureId) => void;
  finish: () => Promise<WindowPrefs>;
  dismiss: () => void;
}

export function useWelcome(enabled: boolean): WelcomeState {
  const [phase, setPhase] = useState<WelcomePhase>(enabled ? "pending" : "closed");
  const [pick, setPick] = useState<Features>(welcomeFeatures);
  const [busy, setBusy] = useState(false);

  const resolve = useCallback(
    (welcomed: boolean | undefined) => {
      if (!enabled) {
        setPhase("closed");
        return;
      }
      setPhase(welcomed === false ? "open" : "closed");
    },
    [enabled],
  );

  const toggle = useCallback((id: FeatureId) => {
    setPick((current) => ({ ...current, [id]: !current[id] }));
  }, []);

  const dismiss = useCallback(() => {
    setPhase("closed");
  }, []);

  const finish = useCallback(async (): Promise<WindowPrefs> => {
    setBusy(true);
    try {
      return await api.finishWelcome(pick);
    } finally {
      setBusy(false);
    }
  }, [pick]);

  return { phase, pick, busy, resolve, toggle, finish, dismiss };
}
