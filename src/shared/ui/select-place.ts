export type SelectTriggerRect = {
  left: number;
  top: number;
  width: number;
  height: number;
};

export type SelectViewport = {
  width: number;
  height: number;
};

export type SelectMenuBox = {
  left: number;
  top: number;
  width: number;
  maxHeight: number;
};

const GAP = 4;
const PAD = 8;
const MIN_HEIGHT = 80;

export function placeSelectMenu(
  trigger: SelectTriggerRect,
  viewport: SelectViewport,
  menuHeight: number,
): SelectMenuBox {
  const width = Math.min(trigger.width, Math.max(0, viewport.width - PAD * 2));
  const left = Math.min(Math.max(PAD, trigger.left), Math.max(PAD, viewport.width - width - PAD));
  const spaceBelow = viewport.height - (trigger.top + trigger.height) - GAP - PAD;
  const spaceAbove = trigger.top - GAP - PAD;
  const openUp = spaceBelow < Math.min(menuHeight, 160) && spaceAbove > spaceBelow;
  const maxHeight = Math.max(MIN_HEIGHT, openUp ? spaceAbove : spaceBelow);
  const used = Math.min(Math.max(menuHeight, MIN_HEIGHT), maxHeight);
  const top = openUp ? trigger.top - GAP - used : trigger.top + trigger.height + GAP;
  return { left, top, width, maxHeight };
}
