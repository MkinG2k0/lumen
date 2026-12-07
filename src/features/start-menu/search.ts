import { ALL_APPS_FLAT, type StartAppItem } from "./mock-data";

export type SearchableStartApp = {
  id: string;
  name: string;
  category?: string;
};

const EN_CHARS = "qwertyuiop[]asdfghjkl;'zxcvbnm,.`";
const RU_CHARS = "йцукенгшщзхъфывапролджэячсмитьбюё";

const LAYOUT_MAP = (() => {
  const map = new Map<string, string>();
  for (let i = 0; i < EN_CHARS.length; i += 1) {
    const en = EN_CHARS[i];
    const ru = RU_CHARS[i];
    map.set(en, ru);
    map.set(ru, en);
  }
  return map;
})();

export function flipKeyboardLayout(text: string): string {
  let out = "";
  for (const ch of text.toLowerCase()) {
    out += LAYOUT_MAP.get(ch) ?? ch;
  }
  return out;
}

function scoreMatch(item: SearchableStartApp, query: string): number {
  if (!query) return 0;
  const name = item.name.toLowerCase();
  if (name.startsWith(query)) return 3;
  const words = name.split(/[\s\-_.()]+/).filter(Boolean);
  if (words.some((word) => word.startsWith(query))) return 2;
  if (name.includes(query)) return 1;
  if (item.category && item.category.toLowerCase().includes(query)) return 1;
  return 0;
}

export function searchStartApps(rawQuery: string): StartAppItem[];
export function searchStartApps<T extends SearchableStartApp>(
  rawQuery: string,
  apps: readonly T[],
): T[];
export function searchStartApps<T extends SearchableStartApp>(
  rawQuery: string,
  apps: readonly T[] = ALL_APPS_FLAT as unknown as readonly T[],
): T[] {
  const query = rawQuery.trim().toLowerCase();
  if (!query) return [];
  const flipped = flipKeyboardLayout(query);
  const scored: { item: T; score: number; direct: boolean }[] = [];

  for (const item of apps) {
    const directScore = scoreMatch(item, query);
    const flippedScore = flipped !== query ? scoreMatch(item, flipped) : 0;
    const score = Math.max(directScore, flippedScore);
    if (score > 0) {
      scored.push({
        item,
        score,
        direct: directScore >= flippedScore,
      });
    }
  }

  scored.sort((a, b) => {
    if (b.score !== a.score) return b.score - a.score;
    if (a.direct !== b.direct) return a.direct ? -1 : 1;
    return a.item.name.localeCompare(b.item.name, "ru");
  });

  return scored.map((entry) => entry.item);
}
