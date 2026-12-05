/** Снимок DOM-узла в JPEG через SVG foreignObject + inline computed styles. */

const SKIP = new Set(["", "initial", "unset", "auto", "normal", "none", "rgba(0, 0, 0, 0)", "transparent"]);

function worth(name: string, value: string) {
  if (!value || SKIP.has(value)) return false;
  if (name.startsWith("webkit") || name.startsWith("Moz")) return false;
  if (value.includes("url(") && !value.includes("data:")) return false;
  return true;
}

function inline(node: HTMLElement, source: HTMLElement) {
  const cs = getComputedStyle(source);
  const parts: string[] = [];
  for (let i = 0; i < cs.length; i++) {
    const name = cs.item(i);
    if (!name) continue;
    const value = cs.getPropertyValue(name);
    if (!worth(name, value)) continue;
    parts.push(`${name}:${value}`);
  }
  if (parts.length) node.setAttribute("style", parts.join(";"));
  const srcKids = source.children;
  const dstKids = node.children;
  for (let i = 0; i < srcKids.length && i < dstKids.length; i++) {
    const s = srcKids[i];
    const d = dstKids[i];
    if (s instanceof HTMLElement && d instanceof HTMLElement) inline(d, s);
  }
}

export async function captureJpeg(el: HTMLElement, quality = 0.72): Promise<string> {
  const width = Math.round(el.offsetWidth) || 800;
  const height = Math.round(el.offsetHeight) || 480;
  const clone = el.cloneNode(true) as HTMLElement;
  inline(clone, el);
  clone.style.width = `${width}px`;
  clone.style.height = `${height}px`;
  clone.style.zoom = "1";
  clone.style.transform = "none";
  clone.style.borderRadius = "0";
  clone.setAttribute("xmlns", "http://www.w3.org/1999/xhtml");

  const serialized = new XMLSerializer().serializeToString(clone);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}">
    <foreignObject width="100%" height="100%">${serialized}</foreignObject>
  </svg>`;
  const blob = new Blob([svg], { type: "image/svg+xml;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  try {
    const img = await loadImage(url);
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("canvas");
    ctx.fillStyle = "#09090b";
    ctx.fillRect(0, 0, width, height);
    ctx.drawImage(img, 0, 0, width, height);
    const data = canvas.toDataURL("image/jpeg", quality);
    const comma = data.indexOf(",");
    if (comma < 0) throw new Error("jpeg");
    return data.slice(comma + 1);
  } finally {
    URL.revokeObjectURL(url);
  }
}

function loadImage(url: string) {
  return new Promise<HTMLImageElement>((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error("svg image"));
    img.src = url;
  });
}
