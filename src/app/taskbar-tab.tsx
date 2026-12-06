import { useMainState } from "@entities/app";
import { clampStartMenu } from "@features/start-menu";
import { clampDock, TaskbarView } from "@features/taskbar";
import { api, desktop } from "@shared/api";

export function TaskbarTab() {
  const state = useMainState();

  return (
    <TaskbarView
      shown={state.taskbarShown}
      busy={state.taskbarBusy}
      menu={state.winMenu}
      menuBusy={state.winMenuBusy}
      dock={state.dock}
      startMenu={state.startMenu}
      onShown={(value) => {
        const ensureEnabled = !value && !state.dock.enabled;
        if (!desktop()) {
          state.setTaskbarShown(value);
          if (ensureEnabled) state.setDock(clampDock({ ...state.dock, enabled: true }));
          return;
        }
        state.setTaskbarBusy(true);
        void api
          .setTaskbarShown(value)
          .then((next) => {
            state.setTaskbarShown(next.taskbarShown !== false);
            if (ensureEnabled) {
              const patched = clampDock({ ...state.dock, enabled: true });
              state.setDock(patched);
              return api.setDock(patched).then(() => undefined);
            }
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
      onStartMenu={(value) => {
        const next = clampStartMenu(value);
        state.setStartMenu(next);
        if (!desktop()) return;
        void api.setStartMenu(next).catch((reason: unknown) => {
          state.say(reason instanceof Error ? reason.message : "Меню Пуск не сохранилось");
        });
      }}
      onToggleStartMenu={() => {
        if (!desktop()) return;
        void api.startMenuToggle().catch((reason: unknown) => {
          state.say(reason instanceof Error ? reason.message : "Меню Пуск не открылось");
        });
      }}
    />
  );
}
