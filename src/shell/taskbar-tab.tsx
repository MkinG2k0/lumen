import { api, desktop } from "../api";
import { clampDock } from "../features/taskbar/model";
import { TaskbarView } from "../features/taskbar/view";
import { useMainState } from "./main-state";

export function TaskbarTab() {
  const state = useMainState();

  return (
    <TaskbarView
      shown={state.taskbarShown}
      busy={state.taskbarBusy}
      menu={state.winMenu}
      menuBusy={state.winMenuBusy}
      dock={state.dock}
      onShown={(value) => {
        if (!desktop()) {
          state.setTaskbarShown(value);
          return;
        }
        state.setTaskbarBusy(true);
        void api
          .setTaskbarShown(value)
          .then((next) => {
            state.setTaskbarShown(next.taskbarShown !== false);
          })
          .catch((reason: unknown) => {
            state.say(reason instanceof Error ? reason.message : "Панель задач не переключилась");
          })
          .finally(() => state.setTaskbarBusy(false));
      }}
      onMenu={(value) => {
        if (!desktop()) {
          state.setWinMenu(value);
          return;
        }
        state.setWinMenuBusy(true);
        void api
          .setWinMenu(value)
          .then((next) => {
            state.setWinMenu(next.winMenu !== false);
          })
          .catch((reason: unknown) => {
            state.say(reason instanceof Error ? reason.message : "Меню Win не переключилось");
          })
          .finally(() => state.setWinMenuBusy(false));
      }}
      onDock={(value) => {
        const next = clampDock(value);
        state.setDock(next);
        if (!desktop()) return;
        void api.setDock(next).catch((reason: unknown) => {
          state.say(reason instanceof Error ? reason.message : "Тулбар не сохранился");
        });
      }}
    />
  );
}
