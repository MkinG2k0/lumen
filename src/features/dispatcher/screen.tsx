import { api } from "@shared/api";
import { useStatsSnapshot } from "@shared/ui";
import { DispatcherView } from "./view";

export function DispatcherScreen({ onToast }: { onToast: (text: string) => void }) {
  const stats = useStatsSnapshot();
  return (
    <DispatcherView
      stats={stats}
      onKillNode={() => api.killNode()}
      onKillPort={(port) => api.killPort(port)}
      onKillProgram={(name) => api.killProgram(name)}
      onToast={onToast}
    />
  );
}
