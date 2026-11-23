import type { PanelWidget, WidgetKind, WidgetSpan } from "../panel";

export type Lane = "left" | "right" | "full";

type Item = PanelWidget & { id: number };

function group(items: Item[]) {
  const rows: Item[][] = [];
  let index = 0;
  while (index < items.length && rows.length < 6) {
    const pair = items[index].span === "half" && items[index + 1]?.span === "half";
    rows.push(pair ? [items[index], items[index + 1]] : [items[index]]);
    index += pair ? 2 : 1;
  }
  return rows;
}

function finish(rows: Item[][], movingId: number) {
  const flat = rows.flat();
  if (flat.length === 0 || flat.length > 6) return null;
  const focus = flat.findIndex((item) => item.id === movingId);
  return {
    widgets: flat.map((item) => ({ kind: item.kind, span: item.span, label: item.label })),
    focus: focus < 0 ? 0 : focus,
  };
}

export function place(
  widgets: PanelWidget[],
  source: { from: number } | { kind: WidgetKind },
  rowIndex: number,
  lane: Lane,
  columns: 1 | 2,
) {
  const rows = group(widgets.map((widget, id) => ({ ...widget, id })));
  const dropRow = rowIndex;
  let moving: Item | null = null;
  let removedOnly = false;
  let removedRow = -1;

  if ("from" in source) {
    for (let row = 0; row < rows.length; row += 1) {
      const at = rows[row].findIndex((item) => item.id === source.from);
      if (at < 0) continue;
      moving = rows[row][at];
      rows[row].splice(at, 1);
      if (rows[row].length === 0) {
        rows.splice(row, 1);
        removedOnly = true;
        removedRow = row;
        if (row < rowIndex) rowIndex -= 1;
      }
      break;
    }
    if (!moving) return null;
  } else {
    if (widgets.length >= 6) return null;
    moving = { kind: source.kind, span: "half", label: "", id: -1 };
  }

  const asFull = columns === 1 || lane === "full";
  const ownRow = removedOnly && removedRow === dropRow;
  if (asFull || ownRow || rowIndex >= rows.length) {
    const span: WidgetSpan = asFull ? "full" : "half";
    const at = Math.max(0, Math.min(rowIndex, rows.length));
    rows.splice(at, 0, [{ ...moving, span }]);
    return finish(rows, moving.id);
  }

  const target = rows[rowIndex];
  const placed: Item = { ...moving, span: "half" };
  if (target.length <= 1) {
    const other = target[0] ? { ...target[0], span: "half" as const } : null;
    rows[rowIndex] = other ? (lane === "right" ? [other, placed] : [placed, other]) : [placed];
  } else {
    const slot = lane === "right" ? 1 : 0;
    const stay = slot === 0 ? 1 : 0;
    const displaced: Item = { ...target[slot], span: "full" };
    target[slot] = placed;
    target[stay] = { ...target[stay], span: "half" };
    rows.splice(rowIndex + 1, 0, [displaced]);
  }
  return finish(rows, moving.id);
}
