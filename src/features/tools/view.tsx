import type { TimerState } from "@shared/model/types";
import { DevToolsCard } from "@shared/ui";
import { TimerCard } from "./timer-card";
import { UnitsCard } from "./units-card";

type Props = {
  timer: TimerState;
  showTimer: boolean;
  showUnits: boolean;
  onTimer: (next: TimerState) => void;
};

export function ToolsView({ timer, showTimer, showUnits, onTimer }: Props) {
  return (
    <div className="flex flex-col gap-2.5 px-0.5 pt-0.5 pb-1">
      {showTimer && <TimerCard timer={timer} onTimer={onTimer} />}
      {showUnits && <UnitsCard />}
      <DevToolsCard />
    </div>
  );
}
