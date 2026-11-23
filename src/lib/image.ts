export async function toJpeg(file: Blob): Promise<string> {
  const bitmap = await createImageBitmap(file);
  try {
    const maxEdge = 1280;
    const scale = Math.min(1, maxEdge / Math.max(bitmap.width, bitmap.height));
    const width = Math.max(1, Math.round(bitmap.width * scale));
    const height = Math.max(1, Math.round(bitmap.height * scale));
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Фото не прочиталось");
    ctx.drawImage(bitmap, 0, 0, width, height);
    const url = canvas.toDataURL("image/jpeg", 0.82);
    const split = url.indexOf(",");
    const data = split >= 0 ? url.slice(split + 1) : "";
    if (!data) throw new Error("Фото не прочиталось");
    return data;
  } finally {
    bitmap.close();
  }
}
