import { useHwMon } from "./use-hwmon";
import { SensorsView } from "./view";

export function SensorsScreen() {
  const { snapshot, getHistory, resetStats, elevate, pollNow } = useHwMon();
  return (
    <SensorsView
      snapshot={snapshot}
      getHistory={getHistory}
      onResetStats={resetStats}
      onElevate={elevate}
      onPollNow={pollNow}
    />
  );
}
