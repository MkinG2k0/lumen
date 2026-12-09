import { useCallback, useEffect, useState } from "react";

import { api } from "@shared/api";
import type { DispatcherSnapshot } from "@shared/model/types";
import { useStatsSnapshot } from "@shared/ui";
import { DispatcherView } from "./view";

export function DispatcherScreen() {
  const stats = useStatsSnapshot();
  const [snap, setSnap] = useState<DispatcherSnapshot>({ ports: [], stacks: [] });
  const [loading, setLoading] = useState(true);

  const refresh = useCallback(async () => {
    try {
      const next = await api.dispatcherSnapshot();
      setSnap(next);
    } catch {
      /* ignore transient refresh errors */
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
    const id = window.setInterval(() => void refresh(), 4000);
    return () => window.clearInterval(id);
  }, [refresh]);

  return (
    <DispatcherView
      stats={stats}
      ports={snap.ports}
      stacks={snap.stacks}
      loadingPorts={loading}
      onRefresh={() => void refresh()}
      onKillNode={async () => {
        const res = await api.killNode();
        void refresh();
        return res;
      }}
      onKillPort={async (port) => {
        const res = await api.killPort(port);
        void refresh();
        return res;
      }}
      onKillProgram={async (name) => {
        const res = await api.killProgram(name);
        void refresh();
        return res;
      }}
      onKillPid={async (pid) => {
        const res = await api.killPid(pid);
        void refresh();
        return res;
      }}
      onKillDevGroup={async (group) => {
        const res = await api.killDevGroup(group);
        void refresh();
        return res;
      }}
    />
  );
}
