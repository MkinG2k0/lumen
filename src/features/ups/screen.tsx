import { useEffect, useState } from "react";

import { readUpsLive, readUpsSamples, subscribeUps, type UpsSample } from "@shared/lib/ups-history";
import type { UpsStatus } from "@shared/model/types";
import { UpsView } from "./view";

export function UpsScreen() {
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

  return <UpsView status={status} samples={samples} />;
}
