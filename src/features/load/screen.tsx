import { api } from "../../api";
import { useMachineStats } from "../../shared/stats";
import { LoadView } from "./view";

export function LoadScreen({
  colorApps,
  onToast,
}: {
  colorApps: boolean;
  onToast: (text: string) => void;
}) {
  const stats = useMachineStats();
  return (
    <LoadView
      stats={stats}
      colorApps={colorApps}
      onKillProgram={(name) => api.killProgram(name)}
      onToast={onToast}
    />
  );
}
