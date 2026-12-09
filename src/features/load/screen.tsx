import { api } from "@shared/api";
import { useMachineStats } from "@shared/ui";
import { LoadView } from "./view";

export function LoadScreen({ colorApps }: { colorApps: boolean }) {
  const stats = useMachineStats();
  return (
    <LoadView
      stats={stats}
      colorApps={colorApps}
      onKillProgram={(name) => api.killProgram(name)}
    />
  );
}
