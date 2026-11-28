const MIRROR_PROPS = [
  "boxSizing",
  "width",
  "fontFamily",
  "fontSize",
  "fontWeight",
  "fontStyle",
  "letterSpacing",
  "textTransform",
  "textIndent",
  "wordSpacing",
  "lineHeight",
  "paddingTop",
  "paddingRight",
  "paddingBottom",
  "paddingLeft",
  "borderTopWidth",
  "borderRightWidth",
  "borderBottomWidth",
  "borderLeftWidth",
] as const;

export function bindCaret() {
  const caret = document.createElement("div");
  caret.className = "lumen-caret";
  caret.hidden = true;
  document.documentElement.classList.add("caret-owned");

  const mount = () => {
    const host = document.querySelector(".visor") ?? document.body;
    if (caret.parentElement !== host) host.append(caret);
  };
  mount();
  const observer = new MutationObserver(mount);
  observer.observe(document.body, { childList: true, subtree: true });

  let placing = false;
  const place = () => {
    if (placing) return;
    placing = true;
    try {
      placeNow();
    } finally {
      placing = false;
    }
  };
  const placeNow = () => {
    mount();
    const field = activeField();
    if (!field || field.selectionStart == null || field.selectionStart !== field.selectionEnd || field.getAttribute("aria-busy") === "true") {
      caret.hidden = true;
      return;
    }
    const point = measure(field, field.selectionStart);
    const box = field.getBoundingClientRect();
    const frame = document.querySelector(".visor")?.getBoundingClientRect() ?? box;
    const height = Math.min(Math.max(point.height, 12), box.height);
    const visible =
      point.x >= box.left - 1 &&
      point.x <= box.right - 1 &&
      point.y >= box.top - 1 &&
      point.y + height <= box.bottom + 1 &&
      point.x >= frame.left &&
      point.x <= frame.right - 1 &&
      point.y >= frame.top &&
      point.y + height <= frame.bottom;
    if (!visible) {
      caret.hidden = true;
      return;
    }
    caret.hidden = false;
    caret.style.transform = `translate(${Math.round(point.x)}px, ${Math.round(point.y)}px)`;
    caret.style.height = `${Math.round(height)}px`;
  };

  document.addEventListener("selectionchange", place);
  document.addEventListener("input", place);
  document.addEventListener("scroll", place, true);
  document.addEventListener("focusout", () => {
    caret.hidden = true;
  });
  window.addEventListener("resize", place);
}

function activeField() {
  const node = document.activeElement;
  if (node instanceof HTMLTextAreaElement) return node.disabled ? null : node;
  if (!(node instanceof HTMLInputElement) || node.disabled) return null;
  const kind = node.type;
  if (
    kind === "text" ||
    kind === "search" ||
    kind === "password" ||
    kind === "email" ||
    kind === "url" ||
    kind === ""
  ) {
    return node;
  }
  return null;
}

function measure(field: HTMLInputElement | HTMLTextAreaElement, index: number) {
  const style = getComputedStyle(field);
  const mirror = document.createElement("div");
  mirror.setAttribute("aria-hidden", "true");
  const mirrorStyle = mirror.style;
  mirrorStyle.position = "absolute";
  mirrorStyle.visibility = "hidden";
  mirrorStyle.left = "0";
  mirrorStyle.top = "0";
  mirrorStyle.overflow = "hidden";
  mirrorStyle.whiteSpace = field instanceof HTMLTextAreaElement ? "pre-wrap" : "pre";
  mirrorStyle.wordWrap = field instanceof HTMLTextAreaElement ? "break-word" : "normal";
  for (const prop of MIRROR_PROPS) mirrorStyle[prop] = style[prop];
  mirror.textContent = field.value.slice(0, index);
  const mark = document.createElement("span");
  mark.textContent = field.value.slice(index, index + 1) || " ";
  mirror.append(mark);
  document.body.append(mirror);
  const markBox = mark.getBoundingClientRect();
  const mirrorBox = mirror.getBoundingClientRect();
  const fieldBox = field.getBoundingClientRect();
  const x = fieldBox.left + (markBox.left - mirrorBox.left) - field.scrollLeft;
  const y = fieldBox.top + (markBox.top - mirrorBox.top) - field.scrollTop;
  const height =
    markBox.height || Number.parseFloat(style.lineHeight) || Number.parseFloat(style.fontSize) || 16;
  mirror.remove();
  return { x, y, height };
}
