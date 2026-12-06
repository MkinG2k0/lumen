import { useEffect, useState } from "react";

import { applyUpsLink, applyUpsShowTemperature, useMainState } from "@entities/app";
import { api } from "@shared/api";
import {
  readUpsLive,
  readUpsSamples,
  refreshUpsNow,
  subscribeUps,
  type UpsSample,
} from "@shared/lib/ups-history";
import type { UpsStatus } from "@shared/model/types";
import { UpsView } from "./view";

export function UpsScreen() {
  const state = useMainState();
  const [status, setStatus] = useState<UpsStatus | null>(null);
  const [samples, setSamples] = useState<UpsSample[]>([]);

  useEffect(() => {
    const pull = () => {
      setStatus(readUpsLive());
      setSamples(readUpsSamples());
    };
    pull();
    return subscribeUps(pull);
  }, []);

  return (
    <UpsView
      status={status}
      samples={samples}
      link={state.ups}
      showTemperature={state.upsShowTemperature}
      onToggleTemperature={(value) => applyUpsShowTemperature(state, value)}
      onSaveLink={async (next) => {
        await applyUpsLink(state, next);
        await refreshUpsNow();
      }}
      onCommand={async (command, arg) => api.upsCommand(command, arg)}
      onSetVar={async (name, value) => {
        const message = await api.upsSetVar(name, value);
        await refreshUpsNow();
        return message;
      }}
    />
  );
}
