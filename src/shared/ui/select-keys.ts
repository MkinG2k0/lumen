export type SelectKeyAction =
  | { type: "open" }
  | { type: "close" }
  | { type: "choose" }
  | { type: "move"; delta: number }
  | { type: "home" }
  | { type: "end" }
  | { type: "none" };

export function selectKeyAction(key: string, open: boolean): SelectKeyAction {
  if (key === "Tab") return open ? { type: "close" } : { type: "none" };
  if (key === "Enter" || key === " ") return open ? { type: "choose" } : { type: "open" };
  if (key === "ArrowDown") return open ? { type: "move", delta: 1 } : { type: "open" };
  if (key === "ArrowUp") return open ? { type: "move", delta: -1 } : { type: "open" };
  if (!open) return { type: "none" };
  if (key === "Home") return { type: "home" };
  if (key === "End") return { type: "end" };
  return { type: "none" };
}

export function wrapIndex(current: number, delta: number, length: number) {
  if (length <= 0) return 0;
  return (current + delta + length) % length;
}
